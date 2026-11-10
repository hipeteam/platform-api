import crypto from "crypto";
import { logger } from "../logger.js";
import { ErrorCode } from "../protocol/errors.js";
import { WorldBossEngine } from "../combat/world-boss-engine.js";
import { PvPEngine } from "../combat/pvp-engine.js";
import type { CombatPetState } from "../combat/types.js";
import type { RoomPersistenceStore } from "./persistence.js";
import type {
  ActionResult,
  RoomEvent,
  RoomParticipant,
  RoomStateSnapshot,
  RoomStatus,
  RoomType,
} from "./types.js";

export interface GameRoomOptions {
  roomId?: string;
  roomType: RoomType;
  maxParticipants?: number;
  idleTimeoutSeconds?: number;
  maxDurationSeconds?: number;
  disconnectGraceSeconds?: number;
  persistenceStore?: RoomPersistenceStore;
}

export class GameRoom {
  public readonly roomId: string;
  public readonly roomType: RoomType;
  public readonly maxParticipants: number;
  public readonly idleTimeoutSeconds: number;
  public readonly maxDurationSeconds: number;
  public readonly disconnectGraceSeconds: number;

  private status: RoomStatus = "CREATED";
  private participants = new Map<string, RoomParticipant>();
  private currentTurn = 0;
  private sequenceNumber = 0;
  private createdAt: Date;
  private startedAt?: Date;
  private lastActivityAt: Date;
  private expiresAt: Date;

  // In-memory circular buffer for fast delta replay (last 50 events)
  private readonly bufferCapacity = 50;
  private eventBuffer: RoomEvent[] = [];

  // Action deduplication cache (actionId -> ActionResult)
  private actionCache = new Map<string, ActionResult>();

  // Disconnect grace timers (playerId -> NodeJS.Timeout)
  private disconnectTimers = new Map<string, NodeJS.Timeout>();

  private persistenceStore?: RoomPersistenceStore;

  // Custom game state hook (used in Phase 4 & 5 for Boss / PvP state)
  public gameData: Record<string, unknown> = {};
  public bossEngine?: WorldBossEngine;
  public pvpEngine?: PvPEngine;
  private pvpTurnTimer?: NodeJS.Timeout;
  public onPvPTurnTimeout?: (resolution: ReturnType<PvPEngine["resolveTurn"]>) => void;
  public onMatchAnnulled?: (data: any) => void;

  constructor(options: GameRoomOptions) {
    this.roomId = options.roomId || crypto.randomUUID();
    this.roomType = options.roomType;
    this.maxParticipants = options.maxParticipants || (options.roomType === "WORLD_BOSS" ? 10 : 2);
    this.idleTimeoutSeconds = options.idleTimeoutSeconds || 300; // 5 mins
    this.maxDurationSeconds = options.maxDurationSeconds || (options.roomType === "WORLD_BOSS" ? 1800 : 600); // 30m or 10m
    this.disconnectGraceSeconds = options.disconnectGraceSeconds || 60; // 60s per confirmed decision
    this.persistenceStore = options.persistenceStore;

    if (this.roomType === "WORLD_BOSS") {
      this.bossEngine = new WorldBossEngine();
    }

    this.createdAt = new Date();
    this.lastActivityAt = new Date();
    this.expiresAt = new Date(Date.now() + this.maxDurationSeconds * 1000);

    this.transitionTo("WAITING");
  }

  public getStatus(): RoomStatus {
    return this.status;
  }

  public getSequenceNumber(): number {
    return this.sequenceNumber;
  }

  public getCurrentTurn(): number {
    return this.currentTurn;
  }

  public getParticipants(): RoomParticipant[] {
    return Array.from(this.participants.values());
  }

  public getParticipant(playerId: string): RoomParticipant | undefined {
    return this.participants.get(playerId);
  }

  // ---------------------------------------------------------------------------
  // State Machine Transitions
  // ---------------------------------------------------------------------------

  public transitionTo(newStatus: RoomStatus): void {
    const validTransitions: Record<RoomStatus, RoomStatus[]> = {
      CREATED: ["WAITING", "CANCELLED"],
      WAITING: ["STARTING", "CANCELLED", "EXPIRED"],
      STARTING: ["ACTIVE", "CANCELLED"],
      ACTIVE: ["PAUSED", "FINISHING", "CANCELLED"],
      PAUSED: ["ACTIVE", "CANCELLED"],
      RECOVERING: ["ACTIVE", "CANCELLED"],
      FINISHING: ["COMPLETED", "CANCELLED"],
      COMPLETED: [],
      CANCELLED: [],
      EXPIRED: [],
    };

    const allowed = validTransitions[this.status];
    if (!allowed || !allowed.includes(newStatus)) {
      throw new Error(
        `Invalid state transition: Cannot transition room from ${this.status} to ${newStatus}`
      );
    }

    const previousStatus = this.status;
    this.status = newStatus;
    this.lastActivityAt = new Date();

    if (newStatus === "ACTIVE" && !this.startedAt) {
      this.startedAt = new Date();
    }

    logger.info({ roomId: this.roomId, from: previousStatus, to: newStatus }, "Room state transition");

    // Emit event and save checkpoint
    this.emitRoomEvent("ROOM_STATE_CHANGED", { previousStatus, currentStatus: newStatus });
    this.saveCheckpoint();
  }

  // ---------------------------------------------------------------------------
  // Participant Management
  // ---------------------------------------------------------------------------

  public addParticipant(playerId: string, connectionId?: string): RoomParticipant {
    if (this.participants.has(playerId)) {
      // Re-connecting existing participant
      const existing = this.participants.get(playerId)!;
      existing.connectionId = connectionId;
      existing.connectionStatus = "CONNECTED";
      existing.lastSeenAt = new Date().toISOString();
      this.clearDisconnectTimer(playerId);
      this.emitRoomEvent("PLAYER_RECONNECTED", { playerId });
      return existing;
    }

    if (this.participants.size >= this.maxParticipants) {
      throw new Error(`Room ${this.roomId} is full (max ${this.maxParticipants})`);
    }

    if (this.status !== "WAITING" && this.status !== "CREATED") {
      throw new Error(`Cannot join room in state ${this.status}`);
    }

    const participant: RoomParticipant = {
      playerId,
      connectionId,
      connectionStatus: "CONNECTED",
      ready: false,
      joinedAt: new Date().toISOString(),
      lastSeenAt: new Date().toISOString(),
    };

    this.participants.set(playerId, participant);
    this.lastActivityAt = new Date();

    this.emitRoomEvent("ROOM_MEMBER_JOINED", { playerId });
    this.saveCheckpoint();

    return participant;
  }

  public setParticipantReady(playerId: string, ready: boolean): void {
    const participant = this.participants.get(playerId);
    if (!participant) {
      throw new Error(`Player ${playerId} is not in room ${this.roomId}`);
    }

    participant.ready = ready;
    participant.lastSeenAt = new Date().toISOString();
    this.lastActivityAt = new Date();

    this.emitRoomEvent("ROOM_MEMBER_READY", { playerId, ready });

    // Auto-start check: If all participants ready and min count met
    const minRequired = this.roomType === "PVP_DUEL" ? 2 : 1;
    const allReady =
      this.participants.size >= minRequired &&
      Array.from(this.participants.values()).every((p) => p.ready);

    if (allReady && this.status === "WAITING") {
      this.transitionTo("STARTING");
      // Advance to active after brief countdown
      this.transitionTo("ACTIVE");

      if (this.roomType === "PVP_DUEL" && this.pvpEngine) {
        this.emitRoomEvent("PVP_MATCH_STARTED", {
          roomId: this.roomId,
          currentTurn: this.pvpEngine.matchState.currentTurn,
          turnDeadline: this.pvpEngine.matchState.turnDeadline,
          player1: {
            id: this.pvpEngine.matchState.player1Id,
            pet: this.pvpEngine.matchState.player1Pet,
          },
          player2: {
            id: this.pvpEngine.matchState.player2Id,
            pet: this.pvpEngine.matchState.player2Pet,
          },
        });
        this.startPvPTurnTimer();
      }
    }
  }

  // ---------------------------------------------------------------------------
  // PvP Duel Management
  // ---------------------------------------------------------------------------

  public setupPvPDuel(
    player1: { playerId: string; rating?: number; pet: CombatPetState },
    player2: { playerId: string; rating?: number; pet: CombatPetState },
    turnDurationSeconds = 15
  ): PvPEngine {
    this.pvpEngine = new PvPEngine({
      roomId: this.roomId,
      player1Id: player1.playerId,
      player2Id: player2.playerId,
      player1Pet: player1.pet,
      player2Pet: player2.pet,
      player1Rating: player1.rating,
      player2Rating: player2.rating,
      turnDurationSeconds,
    });
    return this.pvpEngine;
  }

  public startPvPTurnTimer(): void {
    this.clearPvPTurnTimer();
    if (!this.pvpEngine || this.pvpEngine.matchState.isFinished) return;

    this.pvpTurnTimer = setTimeout(() => {
      this.handlePvPTurnTimeout();
    }, this.pvpEngine.turnDurationSeconds * 1000);
  }

  public clearPvPTurnTimer(): void {
    if (this.pvpTurnTimer) {
      clearTimeout(this.pvpTurnTimer);
      this.pvpTurnTimer = undefined;
    }
  }

  public handlePvPTurnTimeout(): ReturnType<PvPEngine["resolveTurn"]> | undefined {
    if (!this.pvpEngine || this.pvpEngine.matchState.isFinished) return undefined;

    logger.info({ roomId: this.roomId, turn: this.pvpEngine.matchState.currentTurn }, "PvP turn timer expired; resolving turn");
    const resolution = this.pvpEngine.resolveTurn();
    this.emitRoomEvent("PVP_TURN_RESOLVED", resolution);

    if (resolution.isFinished) {
      this.clearPvPTurnTimer();
      this.emitRoomEvent("PVP_MATCH_FINISHED", resolution.result);
      if (this.status === "ACTIVE") {
        this.transitionTo("FINISHING");
        this.transitionTo("COMPLETED");
      }
    } else {
      this.startPvPTurnTimer();
    }

    if (this.onPvPTurnTimeout) {
      this.onPvPTurnTimeout(resolution);
    }

    return resolution;
  }

  public submitPvPAction(
    playerId: string,
    action: {
      actionId: string;
      petInstanceId: string;
      skillId: string;
      targetId: string;
    }
  ): {
    success: boolean;
    error?: string;
    bothSubmitted: boolean;
    turnResolution?: ReturnType<PvPEngine["resolveTurn"]>;
  } {
    if (!this.pvpEngine) {
      return { success: false, error: "PvP engine is not initialized", bothSubmitted: false };
    }

    const subResult = this.pvpEngine.submitAction(playerId, action);
    if (!subResult.success) {
      return { success: false, error: subResult.error, bothSubmitted: false };
    }

    if (subResult.bothSubmitted) {
      this.clearPvPTurnTimer();
      const resolution = this.pvpEngine.resolveTurn();
      this.emitRoomEvent("PVP_TURN_RESOLVED", resolution);

      if (resolution.isFinished) {
        this.emitRoomEvent("PVP_MATCH_FINISHED", resolution.result);
        if (this.status === "ACTIVE") {
          this.transitionTo("FINISHING");
          this.transitionTo("COMPLETED");
        }
      } else {
        this.startPvPTurnTimer();
      }

      return {
        success: true,
        bothSubmitted: true,
        turnResolution: resolution,
      };
    }

    return {
      success: true,
      bothSubmitted: false,
    };
  }

  public handleParticipantDisconnect(playerId: string): void {
    const participant = this.participants.get(playerId);
    if (!participant) return;

    participant.connectionStatus = "DISCONNECTED";
    participant.disconnectedAt = new Date().toISOString();
    this.lastActivityAt = new Date();

    this.emitRoomEvent("PLAYER_DISCONNECTED", {
      playerId,
      gracePeriodSeconds: this.disconnectGraceSeconds,
    });

    // Start 60-second grace timer (per confirmed Beta decision)
    this.clearDisconnectTimer(playerId);

    const timer = setTimeout(() => {
      this.handleGracePeriodExpired(playerId);
    }, this.disconnectGraceSeconds * 1000);

    this.disconnectTimers.set(playerId, timer);
  }

  public handleParticipantReconnect(playerId: string, connectionId: string): void {
    const participant = this.participants.get(playerId);
    if (!participant) return;

    this.clearDisconnectTimer(playerId);
    participant.connectionId = connectionId;
    participant.connectionStatus = "CONNECTED";
    participant.lastSeenAt = new Date().toISOString();
    participant.disconnectedAt = undefined;

    this.emitRoomEvent("PLAYER_RECONNECTED", { playerId });
    this.saveCheckpoint();
  }

  private clearDisconnectTimer(playerId: string): void {
    const timer = this.disconnectTimers.get(playerId);
    if (timer) {
      clearTimeout(timer);
      this.disconnectTimers.delete(playerId);
    }
  }

  private handleGracePeriodExpired(playerId: string): void {
    logger.warn({ roomId: this.roomId, playerId }, "Player disconnect grace period expired");

    // In PvP: Annul match with 0 rating adjustment (confirmed Option B)
    if (this.roomType === "PVP_DUEL" && this.status === "ACTIVE") {
      logger.info({ roomId: this.roomId, playerId }, "Annulling PvP match due to player disconnect timeout");
      this.clearPvPTurnTimer();
      let annulResult;
      if (this.pvpEngine && !this.pvpEngine.isSettled) {
        annulResult = this.pvpEngine.annulMatch("DISCONNECT_TIMEOUT");
      }
      const annulData = {
        reason: "DISCONNECT_TIMEOUT",
        disconnectedPlayerId: playerId,
        ratingAdjustment: 0,
        result: annulResult,
      };
      this.emitRoomEvent("MATCH_ANNULLED", annulData);
      if (this.onMatchAnnulled) {
        this.onMatchAnnulled(annulData);
      }
      this.transitionTo("CANCELLED");
    } else {
      // In World Boss or waiting lobby: remove participant
      this.participants.delete(playerId);
      this.emitRoomEvent("ROOM_MEMBER_LEFT", { playerId, reason: "DISCONNECT_TIMEOUT" });
    }
  }

  // ---------------------------------------------------------------------------
  // Monotonic Sequence Event Emission & Reconnection Catch-Up
  // ---------------------------------------------------------------------------

  public emitRoomEvent<T>(type: string, data: T): RoomEvent<T> {
    this.sequenceNumber += 1;
    this.lastActivityAt = new Date();

    const event: RoomEvent<T> = {
      eventId: crypto.randomUUID(),
      roomId: this.roomId,
      sequenceNumber: this.sequenceNumber,
      type,
      data,
      timestamp: new Date().toISOString(),
    };

    // Add to circular buffer (evict oldest if full)
    if (this.eventBuffer.length >= this.bufferCapacity) {
      this.eventBuffer.shift();
    }
    this.eventBuffer.push(event as RoomEvent);

    // Persist event asynchronously
    if (this.persistenceStore) {
      this.persistenceStore.saveRoomEvent(event as RoomEvent).catch((err) => {
        logger.error({ err, roomId: this.roomId, seq: this.sequenceNumber }, "Failed to persist room event");
      });
    }

    return event;
  }

  /**
   * Determine catch-up payload for reconnecting client.
   * If lastSeenSequenceNumber is within buffer: return delta events.
   * If gap exceeds buffer or lastSeen is 0/undefined: return full snapshot.
   */
  public getCatchUpPayload(lastSeenSequenceNumber = 0): {
    mode: "DELTA" | "SNAPSHOT";
    events?: RoomEvent[];
    snapshot?: RoomStateSnapshot;
  } {
    if (lastSeenSequenceNumber === this.sequenceNumber) {
      return { mode: "DELTA", events: [] };
    }

    // Check if buffer contains all missing events
    const oldestBufferedSeq =
      this.eventBuffer.length > 0 ? this.eventBuffer[0].sequenceNumber : this.sequenceNumber;

    if (lastSeenSequenceNumber >= oldestBufferedSeq - 1) {
      const deltaEvents = this.eventBuffer.filter((e) => e.sequenceNumber > lastSeenSequenceNumber);
      return {
        mode: "DELTA",
        events: deltaEvents,
      };
    }

    // Gap too large: must send complete snapshot
    return {
      mode: "SNAPSHOT",
      snapshot: this.createSnapshot(),
    };
  }

  // ---------------------------------------------------------------------------
  // Action Deduplication Pipeline
  // ---------------------------------------------------------------------------

  public executeAction(
    actionId: string,
    turnId: number,
    playerId: string,
    resolver: () => { success: boolean; data?: unknown; error?: string }
  ): ActionResult {
    // 1. Idempotency check: Return cached result if already executed
    const cached = this.actionCache.get(actionId);
    if (cached) {
      logger.debug({ roomId: this.roomId, actionId }, "Returning cached action result (idempotent duplicate)");
      return cached;
    }

    // 2. Execute authoritative action
    const resolution = resolver();

    // 3. Emit authoritative event
    const event = this.emitRoomEvent("BATTLE_ACTION_RESOLVED", {
      actionId,
      turnId,
      playerId,
      success: resolution.success,
      data: resolution.data,
      error: resolution.error,
    });

    const result: ActionResult = {
      actionId,
      turnId,
      playerId,
      success: resolution.success,
      sequenceNumber: event.sequenceNumber,
      data: resolution.data,
      error: resolution.error,
    };

    // 4. Cache result for deduplication
    this.actionCache.set(actionId, result);

    return result;
  }

  // ---------------------------------------------------------------------------
  // Snapshot & Checkpointing
  // ---------------------------------------------------------------------------

  public createSnapshot(): RoomStateSnapshot {
    const serializedGameData: Record<string, unknown> = { ...this.gameData };
    if (this.bossEngine) {
      serializedGameData.bossState = this.bossEngine.bossState;
      serializedGameData.contributions = Array.from(this.bossEngine.contributions.values());
    }
    if (this.pvpEngine) {
      serializedGameData.pvpMatchState = {
        roomId: this.pvpEngine.matchState.roomId,
        player1Id: this.pvpEngine.matchState.player1Id,
        player2Id: this.pvpEngine.matchState.player2Id,
        player1Pet: this.pvpEngine.matchState.player1Pet,
        player2Pet: this.pvpEngine.matchState.player2Pet,
        currentTurn: this.pvpEngine.matchState.currentTurn,
        turnDeadline: this.pvpEngine.matchState.turnDeadline,
        isFinished: this.pvpEngine.matchState.isFinished,
        result: this.pvpEngine.matchState.result,
      };
    }

    return {
      roomId: this.roomId,
      roomType: this.roomType,
      status: this.status,
      participants: Array.from(this.participants.values()).map((p) => ({ ...p })),
      currentTurn: this.currentTurn,
      sequenceNumber: this.sequenceNumber,
      createdAt: this.createdAt.toISOString(),
      startedAt: this.startedAt?.toISOString(),
      updatedAt: this.lastActivityAt.toISOString(),
      expiresAt: this.expiresAt.toISOString(),
      gameData: serializedGameData,
    };
  }

  public saveCheckpoint(): void {
    if (!this.persistenceStore) return;
    const snapshot = this.createSnapshot();
    this.persistenceStore.saveRoomSnapshot(snapshot).catch((err) => {
      logger.error({ err, roomId: this.roomId }, "Failed to save room checkpoint");
    });
  }

  /**
   * Reconstruct room state from a persisted snapshot.
   */
  public restoreFromSnapshot(snapshot: RoomStateSnapshot): void {
    this.status = snapshot.status;
    this.currentTurn = snapshot.currentTurn;
    this.sequenceNumber = snapshot.sequenceNumber;
    this.createdAt = new Date(snapshot.createdAt);
    this.startedAt = snapshot.startedAt ? new Date(snapshot.startedAt) : undefined;
    this.expiresAt = new Date(snapshot.expiresAt);
    this.gameData = { ...snapshot.gameData };

    if (this.roomType === "WORLD_BOSS") {
      this.bossEngine = new WorldBossEngine();
      if (snapshot.gameData?.bossState) {
        this.bossEngine.bossState = snapshot.gameData.bossState as any;
      }
    }

    this.participants.clear();
    for (const p of snapshot.participants) {
      // Reconstructed participants start as disconnected until socket reconnects
      this.participants.set(p.playerId, {
        ...p,
        connectionStatus: "DISCONNECTED",
      });
    }

    logger.info(
      { roomId: this.roomId, status: this.status, seq: this.sequenceNumber, turn: this.currentTurn },
      "Restored room state from snapshot"
    );
  }

  // ---------------------------------------------------------------------------
  // Inactivity & Expiry Evaluation
  // ---------------------------------------------------------------------------

  public checkExpiry(currentDate = new Date()): "ACTIVE" | "IDLE_TIMEOUT" | "MAX_DURATION_EXCEEDED" {
    if (this.status === "COMPLETED" || this.status === "CANCELLED" || this.status === "EXPIRED") {
      return "ACTIVE";
    }

    const nowMs = currentDate.getTime();

    // Check maximum room duration
    if (nowMs > this.expiresAt.getTime()) {
      logger.warn({ roomId: this.roomId }, "Room exceeded maximum allowed duration");
      this.transitionTo("EXPIRED");
      return "MAX_DURATION_EXCEEDED";
    }

    // Check idle timeout
    const idleMs = this.idleTimeoutSeconds * 1000;
    if (nowMs - this.lastActivityAt.getTime() > idleMs) {
      logger.warn({ roomId: this.roomId }, "Room idle timeout exceeded");
      this.transitionTo("EXPIRED");
      return "IDLE_TIMEOUT";
    }

    return "ACTIVE";
  }

  public teardown(): void {
    this.clearPvPTurnTimer();
    for (const timer of this.disconnectTimers.values()) {
      clearTimeout(timer);
    }
    this.disconnectTimers.clear();
  }
}
