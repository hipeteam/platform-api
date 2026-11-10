/**
 * Faction Survival Warfare — Authoritative Realtime Room Engine.
 *
 * Coordinates lobby balancing, tick simulation (30Hz), movement validation,
 * combat & infection resolution, match resources, and objective state machine.
 */

import {
  type FsActionAcknowledgement,
  type FsActionIntent,
  type FsInputIntent,
  type FsMatchEvent,
  type FsPlayerSnapshot,
  type FsStateSnapshot,
  FS_PROTOCOL_VERSION,
} from "../../protocol/faction-survival-schemas.js";
import {
  addInfection,
  applyCure,
  canPerformAction,
  canTargetOrAttack,
  checkTransformationExpiry,
  CLASS_COMBAT_MODIFIERS,
  consumeBiomass,
  createInfectionState,
  getMovementSpeedMultiplier,
  calculateDamage,
  BASE_DEF_HUMAN,
  BASE_DEF_ZOMBIE,
  getSkillDefinition,
  type AttackType,
  type ActiveSkillId,
} from "./combat-rules.js";
import type { PlayerInfectionState } from "./combat-types.js";
import {
  calculateTeamCapacities,
  FactionSurvivalLobby,
  MAX_PLAYERS,
  MIN_PLAYERS,
} from "./lobby-balancer.js";
import { MatchInventoryManager } from "./match-inventory.js";
import {
  FactionSurvivalObjectiveStateMachine,
  type MatchOutcome,
} from "./objective-state-machine.js";
import type {
  CharacterClassId,
  FactionId,
  HumanClassId,
  LobbyPlayer,
  PreferredFactionChoice,
} from "./types.js";

export const MAP_WIDTH = 1600;
export const MAP_HEIGHT = 900;
export const BASE_WALK_SPEED = 180; // px / sec
export const BASE_RUN_SPEED = 260; // px / sec
export const MELEE_ATTACK_RANGE = 75; // px
export const RANGED_ATTACK_RANGE = 520; // px
export const STRUCTURE_INTERACT_RANGE = 120; // px
const MELEE_HALF_ANGLE = (100 * Math.PI) / 360;
const RANGED_HALF_ANGLE = (12 * Math.PI) / 360;
const ACTION_ACK_CACHE_TTL_MS = 2 * 60 * 1000;
const MAX_ACTION_ACK_CACHE_ENTRIES = 4096;

export interface SimulationPlayer {
  playerId: string;
  faction: FactionId;
  characterClass: CharacterClassId;
  x: number;
  y: number;
  vx: number;
  vy: number;
  facing: "LEFT" | "RIGHT";
  aimAngle: number;
  hp: number;
  maxHp: number;
  def: number;
  skillCooldowns: Partial<Record<string, number>>; // skillId -> nextAllowedAtMs
  infectionState: PlayerInfectionState;
  isCarryingFlag: boolean;
  isEliminated: boolean;
  shieldedUntilMs: number;
  fortifiedUntilMs: number;
  lastInputDx: number;
  lastInputDy: number;
  isRunning: boolean;
  lastActionTimestamp: number;
}

export class FactionSurvivalEngine {
  public readonly lobby: FactionSurvivalLobby;
  public readonly objectiveStateMachine: FactionSurvivalObjectiveStateMachine;
  public readonly inventoryManager: MatchInventoryManager;

  public isMatchActive = false;
  private sequenceNumber = 0;
  private serverTickCount = 0;
  private players: Map<string, SimulationPlayer> = new Map();
  private matchStartMs?: number;
  private recentEvents: FsMatchEvent[] = [];
  private readonly actionAcknowledgements = new Map<
    string,
    { acknowledgement: FsActionAcknowledgement; cachedAtMs: number }
  >();

  constructor(public readonly roomId: string) {
    this.lobby = new FactionSurvivalLobby(roomId);
    this.objectiveStateMachine = new FactionSurvivalObjectiveStateMachine(
      roomId,
      Date.now(),
      20 * 60 * 1000, // 20m
      75 * 1000, // 75s overtime
      {
        blueBase: { x: 105, y: 520 },
        redBase: { x: 1495, y: 520 },
        captureRadius: 80,
      }
    );
    this.inventoryManager = new MatchInventoryManager();
  }

  public get nextSequenceNumber(): number {
    return ++this.sequenceNumber;
  }

  // ---------------------------------------------------------------------------
  // Lobby & Match Startup
  // ---------------------------------------------------------------------------

  public addPlayer(
    playerId: string,
    preferences?: { preferredFaction?: PreferredFactionChoice; preferredClass?: HumanClassId }
  ): void {
    const player: LobbyPlayer = {
      playerId,
      preferredFaction: preferences?.preferredFaction ?? "RANDOM",
      preferredClass: preferences?.preferredClass ?? "WARRIOR",
      isReady: true,
      joinedAt: Date.now(),
    };
    this.lobby.addPlayer(player);
  }

  public setPlayerReady(playerId: string, isReady: boolean): void {
    this.lobby.setPlayerReady(playerId, isReady);
  }

  public getLobbyPlayers(): LobbyPlayer[] {
    return this.lobby.getPlayers();
  }

  public drainEvents(): FsMatchEvent[] {
    const events = this.recentEvents;
    this.recentEvents = [];
    return events;
  }

  public startMatch(options: { rng?: () => number; nowMs?: number } = {}): MatchOutcome | undefined {
    const nowMs = options.nowMs ?? Date.now();
    const assignment = this.lobby.lockAndAssign({ rng: options.rng });

    this.matchStartMs = nowMs;
    this.objectiveStateMachine.startMatch(nowMs);
    this.isMatchActive = true;

    // Initialize simulation entities for each assigned player
    for (const role of Object.values(assignment.assignedRoles)) {
      let spawnX = 800;
      let spawnY = 590;

      if (role.faction === "BLUE") {
        spawnX = 118;
        spawnY = 510;
      } else if (role.faction === "RED") {
        spawnX = 1482;
        spawnY = 510;
      } else {
        // Zombies enter from the central graveyard in the top-down arena.
        spawnX = 800;
        spawnY = 450;
      }

      const maxHp =
        role.characterClass !== "ZOMBIE_DEFAULT"
          ? Math.round(1000 * CLASS_COMBAT_MODIFIERS[role.characterClass as HumanClassId].maxHpMultiplier)
          : 1200;

      const def =
        role.characterClass !== "ZOMBIE_DEFAULT"
          ? Math.round(BASE_DEF_HUMAN)
          : BASE_DEF_ZOMBIE;

      const simPlayer: SimulationPlayer = {
        playerId: role.playerId,
        faction: role.faction,
        characterClass: role.characterClass,
        x: spawnX,
        y: spawnY,
        vx: 0,
        vy: 0,
        facing: role.faction === "BLUE" ? "RIGHT" : "LEFT",
        aimAngle: role.faction === "BLUE" ? 0 : Math.PI,
        hp: maxHp,
        maxHp,
        def,
        skillCooldowns: {},
        infectionState: createInfectionState(role.playerId, role.faction),
        isCarryingFlag: false,
        isEliminated: false,
        shieldedUntilMs: 0,
        fortifiedUntilMs: 0,
        lastInputDx: 0,
        lastInputDy: 0,
        isRunning: false,
        lastActionTimestamp: 0,
      };

      this.players.set(role.playerId, simPlayer);
      this.inventoryManager.registerPlayer(role.playerId, role.faction);
    }

    this.emitEvent({
      protocol: FS_PROTOCOL_VERSION,
      type: "FS_MATCH_EVENT",
      roomId: this.roomId,
      sequenceNumber: this.nextSequenceNumber,
      timestamp: new Date(nowMs).toISOString(),
      eventType: "MATCH_START",
      payload: {
        playerCount: this.players.size,
        assignmentEvidence: assignment.evidence,
      },
    });

    return undefined;
  }

  // ---------------------------------------------------------------------------
  // Client Inputs & Actions
  // ---------------------------------------------------------------------------

  public handleInput(playerId: string, input: FsInputIntent): void {
    if (!this.isMatchActive) return;
    const player = this.players.get(playerId);
    if (!player) return;

    // Reject inputs if downed
    if (player.infectionState.isDowned || player.isEliminated) {
      player.lastInputDx = 0;
      player.lastInputDy = 0;
      return;
    }

    const dx = Math.max(-1, Math.min(1, input.dx));
    const dy = Math.max(-1, Math.min(1, input.dy));
    const magnitude = Math.hypot(dx, dy);
    const normalization = Math.max(1, magnitude);
    player.lastInputDx = dx / normalization;
    player.lastInputDy = dy / normalization;
    player.facing = input.facing;
    if (input.aimAngle !== undefined) player.aimAngle = input.aimAngle;
    player.isRunning = Boolean(input.isRunning);
  }

  public handleAction(
    playerId: string,
    action: FsActionIntent,
    nowMs: number = Date.now()
  ): FsActionAcknowledgement {
    const cacheKey = `${playerId}\0${action.actionId}`;
    const cacheTimeMs = Date.now();
    this.pruneActionAcknowledgements(cacheTimeMs);
    const cached = this.actionAcknowledgements.get(cacheKey);
    if (cached) return cached.acknowledgement;

    const acknowledgement = this.executeAction(playerId, action, nowMs);
    this.actionAcknowledgements.set(cacheKey, { acknowledgement, cachedAtMs: cacheTimeMs });
    while (this.actionAcknowledgements.size > MAX_ACTION_ACK_CACHE_ENTRIES) {
      const oldestKey = this.actionAcknowledgements.keys().next().value;
      if (oldestKey === undefined) break;
      this.actionAcknowledgements.delete(oldestKey);
    }
    return acknowledgement;
  }

  private pruneActionAcknowledgements(nowMs: number): void {
    for (const [cacheKey, cached] of this.actionAcknowledgements) {
      if (nowMs - cached.cachedAtMs <= ACTION_ACK_CACHE_TTL_MS) break;
      this.actionAcknowledgements.delete(cacheKey);
    }
  }

  private executeAction(
    playerId: string,
    action: FsActionIntent,
    nowMs: number
  ): FsActionAcknowledgement {
    if (!this.isMatchActive) {
      return {
        protocol: FS_PROTOCOL_VERSION,
        type: "FS_ACTION_ACK",
        roomId: this.roomId,
        actionId: action.actionId,
        success: false,
        reason: "Match is not active",
      };
    }

    const actor = this.players.get(playerId);
    if (!actor) {
      return {
        protocol: FS_PROTOCOL_VERSION,
        type: "FS_ACTION_ACK",
        roomId: this.roomId,
        actionId: action.actionId,
        success: false,
        reason: "Player not found in active match",
      };
    }

    if (actor.infectionState.isDowned || actor.isEliminated) {
      return {
        protocol: FS_PROTOCOL_VERSION,
        type: "FS_ACTION_ACK",
        roomId: this.roomId,
        actionId: action.actionId,
        success: false,
        reason: "Cannot perform action while downed",
      };
    }

    switch (action.actionType) {
      case "LIGHT_ATTACK":
      case "HEAVY_STRIKE":
        return this.resolveAttack(actor, action, nowMs);

      case "INTERACT_FLAG":
        return this.resolveFlagInteraction(actor, action, nowMs);

      case "USE_POTION":
        return this.resolveUsePotion(actor, action, nowMs);

      case "USE_ANTIDOTE":
        return this.resolveUseAntidote(actor, action, nowMs);

      case "CONSUME_BIOMASS":
        return this.resolveUseBiomass(actor, action, nowMs);

      case "REPAIR_STRUCTURE":
        return this.resolveRepairStructure(actor, action, nowMs);

      case "USE_SKILL":
        return this.resolveUseSkill(actor, action, nowMs);

      default:
        return {
          protocol: FS_PROTOCOL_VERSION,
          type: "FS_ACTION_ACK",
          roomId: this.roomId,
          actionId: action.actionId,
          success: false,
          reason: `Unsupported action type: ${action.actionType}`,
        };
    }
  }

  // ---------------------------------------------------------------------------
  // Continuous 30 Hz Simulation Loop
  // ---------------------------------------------------------------------------

  public update(deltaTimeMs: number, nowMs: number = Date.now()): {
    isFinished: boolean;
    outcome?: MatchOutcome;
    events: FsMatchEvent[];
  } {
    if (!this.isMatchActive) {
      return { isFinished: false, events: [] };
    }

    this.serverTickCount++;
    this.recentEvents = [];

    // 1. Process movement and positions
    const dtSeconds = deltaTimeMs / 1000;

    for (const player of this.players.values()) {
      if (
        player.infectionState.isDowned ||
        player.isEliminated
      ) {
        // Downed player cannot move
        player.vx = 0;
        player.vy = 0;
      } else {
        const inGraveyard = this.isInsideGraveyard(player.x, player.y);
        const speedMult = getMovementSpeedMultiplier(player.faction, inGraveyard);
        const baseSpeed = player.isRunning ? BASE_RUN_SPEED : BASE_WALK_SPEED;
        const finalSpeed = baseSpeed * speedMult;

        player.vx = player.lastInputDx * finalSpeed;
        player.vy = player.lastInputDy * finalSpeed;

        player.x = Math.max(0, Math.min(MAP_WIDTH, player.x + player.vx * dtSeconds));
        player.y = Math.max(0, Math.min(MAP_HEIGHT, player.y + player.vy * dtSeconds));

        // If carrying flag, update flag coordinates
        if (player.isCarryingFlag) {
          this.objectiveStateMachine.updateCarrierPosition(player.playerId, player.x, player.y);

          // Check if carrier entered home capture zone
          if (player.faction === "BLUE" || player.faction === "RED") {
            const captureRes = this.objectiveStateMachine.checkCaptureZone(
              { id: player.playerId, faction: player.faction, x: player.x, y: player.y },
              nowMs
            );
            if (captureRes.captured) {
              player.isCarryingFlag = false;
              this.isMatchActive = false;
              if (captureRes.event) {
                this.emitEvent({
                  protocol: FS_PROTOCOL_VERSION,
                  type: "FS_MATCH_EVENT",
                  roomId: this.roomId,
                  sequenceNumber: this.nextSequenceNumber,
                  timestamp: new Date(nowMs).toISOString(),
                  eventType: "FLAG_CAPTURED",
                  actorPlayerId: player.playerId,
                  payload: captureRes.event.payload,
                });
              }
              if (captureRes.outcome) this.emitMatchConclusion(captureRes.outcome, nowMs);
              return { isFinished: true, outcome: captureRes.outcome, events: this.recentEvents };
            }
          }
        }
      }

      // 2. Check transformation expiry for downed players (§5)
      if (player.infectionState.isDowned) {
        const transformCheck = checkTransformationExpiry(player.infectionState, nowMs);
        if (transformCheck.converted) {
          const previousFaction = player.faction;
          player.infectionState = transformCheck.state;
          player.faction = "ZOMBIE";
          player.characterClass = "ZOMBIE_DEFAULT";
          player.hp = Math.round(player.maxHp * 0.5); // Revive with 50% HP

          // If was carrying flag, drop it immediately
          if (player.isCarryingFlag) {
            player.isCarryingFlag = false;
            const enemyFlag = previousFaction === "BLUE" ? "RED" : "BLUE";
            this.objectiveStateMachine.dropFlag(enemyFlag, { x: player.x, y: player.y }, nowMs, player.playerId);
          }

          this.inventoryManager.onPlayerConvertedToZombie(player.playerId);

          this.emitEvent({
            protocol: FS_PROTOCOL_VERSION,
            type: "FS_MATCH_EVENT",
            roomId: this.roomId,
            sequenceNumber: this.nextSequenceNumber,
            timestamp: new Date(nowMs).toISOString(),
            eventType: "PLAYER_CONVERTED",
            actorPlayerId: player.playerId,
            payload: {
              newFaction: "ZOMBIE",
            },
          });
        }
      }
    }

    // 3. Check Zombie victory (all humans converted) (§2)
    let humanCount = 0;
    let zombieCount = 0;
    let eliminatedHumanCount = 0;
    for (const player of this.players.values()) {
      if (player.faction === "ZOMBIE") {
        if (!player.isEliminated) zombieCount++;
      } else if (player.isEliminated) {
        eliminatedHumanCount++;
      } else {
        humanCount++;
      }
    }

    const zombieVicCheck = this.objectiveStateMachine.checkZombieConversionVictory(
      humanCount,
      zombieCount,
      nowMs,
      eliminatedHumanCount > 0 ? "ALL_HUMANS_ELIMINATED" : "ALL_HUMANS_CONVERTED"
    );
    if (zombieVicCheck.zombieWon) {
      this.isMatchActive = false;
      if (zombieVicCheck.outcome) this.emitMatchConclusion(zombieVicCheck.outcome, nowMs);
      return { isFinished: true, outcome: zombieVicCheck.outcome, events: this.recentEvents };
    }

    // 4. Check match timeout & overtime
    const timeoutCheck = this.objectiveStateMachine.checkMatchTimeout(nowMs);
    if (timeoutCheck.timedOut) {
      this.isMatchActive = false;
      if (timeoutCheck.outcome) this.emitMatchConclusion(timeoutCheck.outcome, nowMs);
      return { isFinished: true, outcome: timeoutCheck.outcome, events: this.recentEvents };
    }

    if (timeoutCheck.overtimeTriggered) {
      this.emitEvent({
        protocol: FS_PROTOCOL_VERSION,
        type: "FS_MATCH_EVENT",
        roomId: this.roomId,
        sequenceNumber: this.nextSequenceNumber,
        timestamp: new Date(nowMs).toISOString(),
        eventType: "OVERTIME_TRIGGERED",
        payload: {
          durationMs: this.objectiveStateMachine.overtimeDurationMs,
        },
      });
    }

    return {
      isFinished: false,
      outcome: this.objectiveStateMachine.outcome,
      events: this.recentEvents,
    };
  }

  // ---------------------------------------------------------------------------
  // Snapshot Generation
  // ---------------------------------------------------------------------------

  public generateSnapshot(nowMs: number = Date.now()): FsStateSnapshot {
    const playerSnapshots: FsPlayerSnapshot[] = Array.from(this.players.values()).map((p) => {
      const isDowned = p.infectionState.isDowned;
      const downedRemSec =
        isDowned && p.infectionState.transformationWindowExpiresAt
          ? Math.max(0, Math.min(8, Math.ceil((p.infectionState.transformationWindowExpiresAt - nowMs) / 1000)))
          : undefined;

      const carriedFlag: "BLUE" | "RED" | null = p.isCarryingFlag
        ? (p.faction === "BLUE" ? "RED" : "BLUE")
        : null;

      return {
        playerId: p.playerId,
        faction: p.faction,
        characterClass: p.characterClass,
        x: Math.round(p.x * 10) / 10,
        y: Math.round(p.y * 10) / 10,
        vx: Math.round(p.vx * 10) / 10,
        vy: Math.round(p.vy * 10) / 10,
        facing: (p.facing === "LEFT" ? "left" : "right") as "left" | "right",
        aimAngle: p.aimAngle,
        hp: p.hp,
        maxHp: p.maxHp,
        infectionMeter: p.infectionState.infectionMeter,
        isDowned,
        downedTimeRemainingSec: downedRemSec,
        carriedFlag,
        isAlive: p.hp > 0 && !isDowned && !p.isEliminated,
        inGraveyardHabitat: this.isInsideGraveyard(p.x, p.y),
      };
    });

    const structureSnapshots = Array.from(this.objectiveStateMachine.structures.values()).map((s) => ({
      structureId: s.id,
      structureType: s.type,
      ownerFaction: s.faction,
      currentHp: s.currentHp,
      maxHp: s.maxHp,
      isBreached: s.status === "BREACHED",
    }));

    const elapsedMs = this.matchStartMs === undefined
      ? 0
      : Math.max(0, nowMs - this.matchStartMs);
    const remainingSeconds = Math.max(0, Math.ceil((this.objectiveStateMachine.matchDurationMs - elapsedMs) / 1000));

    const status: "WAITING" | "STARTING" | "ACTIVE" | "COMPLETED" | "CANCELLED" = this.isMatchActive
      ? "ACTIVE"
      : this.objectiveStateMachine.isFinished
      ? "COMPLETED"
      : "WAITING";

    const zombieConversions = Array.from(this.players.values()).filter(
      (p) => p.infectionState.isConvertedToZombie
    ).length;

    return {
      protocol: FS_PROTOCOL_VERSION,
      type: "FS_STATE_SNAPSHOT",
      roomId: this.roomId,
      serverTick: this.serverTickCount,
      sequenceNumber: this.nextSequenceNumber,
      timestamp: new Date(nowMs).toISOString(),
      matchTimeRemainingSec: remainingSeconds,
      isOvertime: this.objectiveStateMachine.isOvertime,
      status,
      scores: {
        blue: this.objectiveStateMachine.killScores.BLUE,
        red: this.objectiveStateMachine.killScores.RED,
        zombieConversions,
      },
      players: playerSnapshots,
      structures: structureSnapshots,
      flags: {
        blue: {
          faction: "BLUE",
          state: this.objectiveStateMachine.flags.BLUE.state,
          carrierPlayerId: this.objectiveStateMachine.flags.BLUE.carrierPlayerId,
          x: this.objectiveStateMachine.flags.BLUE.x,
          y: this.objectiveStateMachine.flags.BLUE.y,
          baseX: this.objectiveStateMachine.flags.BLUE.baseX,
          baseY: this.objectiveStateMachine.flags.BLUE.baseY,
        },
        red: {
          faction: "RED",
          state: this.objectiveStateMachine.flags.RED.state,
          carrierPlayerId: this.objectiveStateMachine.flags.RED.carrierPlayerId,
          x: this.objectiveStateMachine.flags.RED.x,
          y: this.objectiveStateMachine.flags.RED.y,
          baseX: this.objectiveStateMachine.flags.RED.baseX,
          baseY: this.objectiveStateMachine.flags.RED.baseY,
        },
      },
    };
  }

  public getPlayer(playerId: string): SimulationPlayer | undefined {
    return this.players.get(playerId);
  }

  public recordPlayerConnection(
    playerId: string,
    eventType: "PLAYER_DISCONNECTED" | "PLAYER_RECONNECTED",
    nowMs: number = Date.now()
  ): FsMatchEvent[] {
    const player = this.players.get(playerId);
    if (!player) return [];

    this.emitEvent({
      protocol: FS_PROTOCOL_VERSION,
      type: "FS_MATCH_EVENT",
      roomId: this.roomId,
      sequenceNumber: this.nextSequenceNumber,
      timestamp: new Date(nowMs).toISOString(),
      eventType,
      actorPlayerId: playerId,
      payload: { faction: player.faction },
    });
    return this.drainEvents();
  }

  public removeDisconnectedPlayer(
    playerId: string,
    nowMs: number = Date.now(),
    removalReason = "DISCONNECT_GRACE_EXPIRED"
  ): { removed: boolean; isFinished: boolean; outcome?: MatchOutcome; events: FsMatchEvent[] } {
    const player = this.players.get(playerId);
    if (!player || !this.isMatchActive) {
      return { removed: false, isFinished: !this.isMatchActive, events: [] };
    }

    if (player.isCarryingFlag && player.faction !== "ZOMBIE") {
      const enemyFlag = player.faction === "BLUE" ? "RED" : "BLUE";
      const dropResult = this.objectiveStateMachine.dropFlag(
        enemyFlag,
        { x: player.x, y: player.y },
        nowMs,
        playerId
      );
      player.isCarryingFlag = false;
      if (dropResult.event) {
        this.emitEvent({
          protocol: FS_PROTOCOL_VERSION,
          type: "FS_MATCH_EVENT",
          roomId: this.roomId,
          sequenceNumber: this.nextSequenceNumber,
          timestamp: new Date(nowMs).toISOString(),
          eventType: "FLAG_DROPPED",
          actorPlayerId: playerId,
          payload: dropResult.event.payload,
        });
      }
    }

    this.players.delete(playerId);
    this.inventoryManager.removePlayer(playerId);
    this.emitEvent({
      protocol: FS_PROTOCOL_VERSION,
      type: "FS_MATCH_EVENT",
      roomId: this.roomId,
      sequenceNumber: this.nextSequenceNumber,
      timestamp: new Date(nowMs).toISOString(),
      eventType: "PLAYER_REMOVED",
      actorPlayerId: playerId,
      payload: { faction: player.faction, reason: removalReason },
    });

    const activePlayers = Array.from(this.players.values()).filter((activePlayer) => !activePlayer.isEliminated);
    const hasHumanPlayers = activePlayers.some((activePlayer) => activePlayer.faction !== "ZOMBIE");
    let outcome: MatchOutcome | undefined;
    if (!hasHumanPlayers) {
      const conclusion = this.objectiveStateMachine.concludeZombieVictory(
        removalReason === "PLAYER_LEFT" ? "ALL_HUMANS_ELIMINATED" : "ALL_HUMANS_DISCONNECTED",
        nowMs
      );
      outcome = conclusion.outcome;
      this.isMatchActive = false;
      if (outcome) this.emitMatchConclusion(outcome, nowMs);
    }

    return {
      removed: true,
      isFinished: !this.isMatchActive,
      outcome,
      events: this.drainEvents(),
    };
  }

  public removePlayerImmediately(
    playerId: string,
    nowMs: number = Date.now()
  ): { removed: boolean; isFinished: boolean; outcome?: MatchOutcome; events: FsMatchEvent[] } {
    return this.removeDisconnectedPlayer(playerId, nowMs, "PLAYER_LEFT");
  }

  // ---------------------------------------------------------------------------
  // Action Resolvers
  // ---------------------------------------------------------------------------

  private resolveAttack(
    actor: SimulationPlayer,
    action: FsActionIntent,
    nowMs: number
  ): FsActionAcknowledgement {
    let targetEntityId = action.targetEntityId;
    const hasAimPoint = action.targetX !== undefined && action.targetY !== undefined;
    if (hasAimPoint) {
      actor.aimAngle = Math.atan2(action.targetY! - actor.y, action.targetX! - actor.x);
      const isRanger = actor.characterClass === "RANGER" && action.actionType !== "HEAVY_STRIKE";
      const attackRange = isRanger ? RANGED_ATTACK_RANGE : MELEE_ATTACK_RANGE;
      const halfAngle = isRanger ? RANGED_HALF_ANGLE : MELEE_HALF_ANGLE;
      let nearestDistance = Number.POSITIVE_INFINITY;
      targetEntityId = undefined;

      for (const candidate of this.players.values()) {
        if (
          candidate.playerId === actor.playerId ||
          candidate.isEliminated ||
          candidate.hp <= 0 ||
          candidate.infectionState.isDowned ||
          !canTargetOrAttack(
            { id: actor.playerId, kind: actor.faction === "ZOMBIE" ? "ZOMBIE_PLAYER" : "HUMAN_PLAYER", faction: actor.faction },
            { id: candidate.playerId, kind: candidate.faction === "ZOMBIE" ? "ZOMBIE_PLAYER" : "HUMAN_PLAYER", faction: candidate.faction }
          )
        ) continue;

        const distance = Math.hypot(candidate.x - actor.x, candidate.y - actor.y);
        const angle = Math.atan2(candidate.y - actor.y, candidate.x - actor.x);
        const angleDifference = Math.abs(Math.atan2(
          Math.sin(angle - actor.aimAngle),
          Math.cos(angle - actor.aimAngle)
        ));
        if (distance <= attackRange && angleDifference <= halfAngle && distance < nearestDistance) {
          targetEntityId = candidate.playerId;
          nearestDistance = distance;
        }
      }

      if (!targetEntityId) {
        for (const structure of this.objectiveStateMachine.structures.values()) {
          if (structure.faction === actor.faction) continue;
          const x = structure.faction === "BLUE" ? 205 : 1395;
          const y = 555;
          if (Math.hypot(action.targetX! - x, action.targetY! - y) > STRUCTURE_INTERACT_RANGE) continue;
          const distance = Math.hypot(x - actor.x, y - actor.y);
          const angle = Math.atan2(y - actor.y, x - actor.x);
          const angleDifference = Math.abs(Math.atan2(
            Math.sin(angle - actor.aimAngle),
            Math.cos(angle - actor.aimAngle)
          ));
          if (distance <= STRUCTURE_INTERACT_RANGE && angleDifference <= halfAngle && distance < nearestDistance) {
            targetEntityId = structure.id;
            nearestDistance = distance;
          }
        }
      }
    }

    if (!targetEntityId) {
      return {
        protocol: FS_PROTOCOL_VERSION,
        type: "FS_ACTION_ACK",
        roomId: this.roomId,
        actionId: action.actionId,
        success: false,
        reason: hasAimPoint ? "No target in aim range" : "No target specified for attack",
      };
    }

    // Check if target is a player
    const targetPlayer = this.players.get(targetEntityId);
    if (targetPlayer) {
      const allowed = canTargetOrAttack(
        { id: actor.playerId, kind: actor.faction === "ZOMBIE" ? "ZOMBIE_PLAYER" : "HUMAN_PLAYER", faction: actor.faction },
        { id: targetPlayer.playerId, kind: targetPlayer.faction === "ZOMBIE" ? "ZOMBIE_PLAYER" : "HUMAN_PLAYER", faction: targetPlayer.faction }
      );

      if (!allowed) {
        return {
          protocol: FS_PROTOCOL_VERSION,
          type: "FS_ACTION_ACK",
          roomId: this.roomId,
          actionId: action.actionId,
          success: false,
          reason: "Friendly fire or invalid target",
        };
      }

      const isRanger = actor.characterClass === "RANGER" && action.actionType !== "HEAVY_STRIKE";
      const attackRange = isRanger ? RANGED_ATTACK_RANGE : MELEE_ATTACK_RANGE;
      const dist = Math.hypot(actor.x - targetPlayer.x, actor.y - targetPlayer.y);
      if (dist > attackRange) {
        return {
          protocol: FS_PROTOCOL_VERSION,
          type: "FS_ACTION_ACK",
          roomId: this.roomId,
          actionId: action.actionId,
          success: false,
          reason: "Target out of attack range",
        };
      }

      const attackType: AttackType = action.actionType === "HEAVY_STRIKE"
        ? "MELEE_HEAVY"
        : actor.characterClass === "RANGER"
        ? "RANGED"
        : "MELEE_LIGHT";
      const actorClassId = actor.characterClass !== "ZOMBIE_DEFAULT"
        ? actor.characterClass as HumanClassId
        : undefined;
      const dmgResult = calculateDamage({
        attackType,
        attackerClassId: actorClassId,
        attackerFaction: actor.faction,
        targetDef: targetPlayer.def,
      });
      const rawDamage = dmgResult.finalDamage;
      const appliedDamage = this.applyPlayerDamage(targetPlayer, rawDamage, nowMs);
      if (targetPlayer.hp === 0 && !targetPlayer.isEliminated) {
        this.eliminatePlayer(targetPlayer, actor, nowMs);
      }

      // Zombie attack adds infection to humans (§5)
      if (!targetPlayer.isEliminated && actor.faction === "ZOMBIE" && targetPlayer.faction !== "ZOMBIE") {
        const infRes = addInfection(
          targetPlayer.infectionState,
          35,
          nowMs,
          targetPlayer.characterClass !== "ZOMBIE_DEFAULT" ? targetPlayer.characterClass : undefined
        );
        targetPlayer.infectionState = infRes.state;

        // If infection downed player, reward actor with 1 Biomass (§4)
        if (infRes.triggeredDowned) {
          this.inventoryManager.addResource(actor.playerId, "BIOMASS", 1);
          if (targetPlayer.isCarryingFlag) {
            targetPlayer.isCarryingFlag = false;
            const carriedFlag = targetPlayer.faction === "BLUE" ? "RED" : "BLUE";
            const drop = this.objectiveStateMachine.dropFlag(
              carriedFlag,
              { x: targetPlayer.x, y: targetPlayer.y },
              nowMs,
              targetPlayer.playerId
            );
            if (drop.event) {
              this.emitEvent({
                protocol: FS_PROTOCOL_VERSION,
                type: "FS_MATCH_EVENT",
                roomId: this.roomId,
                sequenceNumber: this.nextSequenceNumber,
                timestamp: new Date(nowMs).toISOString(),
                eventType: "FLAG_DROPPED",
                actorPlayerId: targetPlayer.playerId,
                payload: drop.event.payload,
              });
            }
          }
        }
      }

      this.emitEvent({
        protocol: FS_PROTOCOL_VERSION,
        type: "FS_MATCH_EVENT",
        roomId: this.roomId,
        sequenceNumber: this.nextSequenceNumber,
        timestamp: new Date(nowMs).toISOString(),
        eventType: "PLAYER_DAMAGE",
        actorPlayerId: actor.playerId,
        payload: {
          targetPlayerId: targetPlayer.playerId,
          damage: appliedDamage,
          targetRemainingHp: targetPlayer.hp,
          targetInfection: targetPlayer.infectionState.infectionMeter,
        },
      });

      return {
        protocol: FS_PROTOCOL_VERSION,
        type: "FS_ACTION_ACK",
        roomId: this.roomId,
        actionId: action.actionId,
        success: true,
      };
    }

    // Check if target is a castle structure
    const structure = this.objectiveStateMachine.structures.get(targetEntityId);
    if (structure) {
      const allowed = canTargetOrAttack(
        { id: actor.playerId, kind: actor.faction === "ZOMBIE" ? "ZOMBIE_PLAYER" : "HUMAN_PLAYER", faction: actor.faction },
        { id: structure.id, kind: "CASTLE_STRUCTURE", faction: structure.faction }
      );

      if (!allowed) {
        return {
          protocol: FS_PROTOCOL_VERSION,
          type: "FS_ACTION_ACK",
          roomId: this.roomId,
          actionId: action.actionId,
          success: false,
          reason: "Cannot attack own castle structure",
        };
      }

      const structX = structure.faction === "BLUE" ? 205 : 1395;
      const structY = 555;
      const dist = Math.hypot(actor.x - structX, actor.y - structY);
      if (dist > STRUCTURE_INTERACT_RANGE) {
        return {
          protocol: FS_PROTOCOL_VERSION,
          type: "FS_ACTION_ACK",
          roomId: this.roomId,
          actionId: action.actionId,
          success: false,
          reason: "Structure out of range",
        };
      }

      const siegeDmgResult = calculateDamage({
        attackType: "SIEGE",
        attackerClassId: actor.characterClass !== "ZOMBIE_DEFAULT" ? actor.characterClass as HumanClassId : undefined,
        attackerFaction: actor.faction,
        targetDef: 0, // Structures have no DEF reduction; damage goes through raw
      });
      const dmg = siegeDmgResult.finalDamage;
      const res = this.objectiveStateMachine.damageStructure(structure.id, dmg, nowMs, actor.playerId);

      if (res.event) {
        this.emitEvent({
          protocol: FS_PROTOCOL_VERSION,
          type: "FS_MATCH_EVENT",
          roomId: this.roomId,
          sequenceNumber: this.nextSequenceNumber,
          timestamp: new Date(nowMs).toISOString(),
          eventType: res.event.eventType,
          actorPlayerId: actor.playerId,
          payload: res.event.payload,
        });
      }

      return {
        protocol: FS_PROTOCOL_VERSION,
        type: "FS_ACTION_ACK",
        roomId: this.roomId,
        actionId: action.actionId,
        success: true,
      };
    }

    return {
      protocol: FS_PROTOCOL_VERSION,
      type: "FS_ACTION_ACK",
      roomId: this.roomId,
      actionId: action.actionId,
      success: false,
      reason: `Target entity not found: ${action.targetEntityId}`,
    };
  }

  private eliminatePlayer(target: SimulationPlayer, killer: SimulationPlayer, nowMs: number): void {
    target.isEliminated = true;
    target.hp = 0;
    target.lastInputDx = 0;
    target.lastInputDy = 0;
    target.isRunning = false;

    if (target.isCarryingFlag && target.faction !== "ZOMBIE") {
      target.isCarryingFlag = false;
      const flagFaction = target.faction === "BLUE" ? "RED" : "BLUE";
      const drop = this.objectiveStateMachine.dropFlag(
        flagFaction,
        { x: target.x, y: target.y },
        nowMs,
        target.playerId
      );
      if (drop.event) {
        this.emitEvent({
          protocol: FS_PROTOCOL_VERSION,
          type: "FS_MATCH_EVENT",
          roomId: this.roomId,
          sequenceNumber: this.nextSequenceNumber,
          timestamp: new Date(nowMs).toISOString(),
          eventType: "FLAG_DROPPED",
          actorPlayerId: target.playerId,
          payload: drop.event.payload,
        });
      }
    }

    if (killer.faction === "BLUE" || killer.faction === "RED") {
      this.objectiveStateMachine.recordKill(killer.faction);
    }
    this.emitEvent({
      protocol: FS_PROTOCOL_VERSION,
      type: "FS_MATCH_EVENT",
      roomId: this.roomId,
      sequenceNumber: this.nextSequenceNumber,
      timestamp: new Date(nowMs).toISOString(),
      eventType: "PLAYER_ELIMINATED",
      actorPlayerId: killer.playerId,
      payload: { targetPlayerId: target.playerId, faction: target.faction },
    });
  }

  private resolveFlagInteraction(
    actor: SimulationPlayer,
    action: FsActionIntent,
    nowMs: number
  ): FsActionAcknowledgement {
    if (!canPerformAction(actor.faction, "CARRY_ENEMY_FLAG")) {
      return {
        protocol: FS_PROTOCOL_VERSION,
        type: "FS_ACTION_ACK",
        roomId: this.roomId,
        actionId: action.actionId,
        success: false,
        reason: "Zombie faction cannot carry flags",
      };
    }

    const enemyFaction = actor.faction === "BLUE" ? "RED" : "BLUE";
    const enemyFlag = this.objectiveStateMachine.flags[enemyFaction];
    const ownFlag = this.objectiveStateMachine.flags[actor.faction as "BLUE" | "RED"];

    // Check if own flag is dropped nearby to return it
    const distOwn = Math.hypot(actor.x - ownFlag.x, actor.y - ownFlag.y);
    if (ownFlag.state === "DROPPED" && distOwn <= STRUCTURE_INTERACT_RANGE) {
      const res = this.objectiveStateMachine.pickupFlag(
        { id: actor.playerId, faction: actor.faction, x: actor.x, y: actor.y },
        actor.faction as "BLUE" | "RED",
        nowMs
      );
      if (res.success && res.event) {
        this.emitEvent({
          protocol: FS_PROTOCOL_VERSION,
          type: "FS_MATCH_EVENT",
          roomId: this.roomId,
          sequenceNumber: this.nextSequenceNumber,
          timestamp: new Date(nowMs).toISOString(),
          eventType: "FLAG_RETURNED",
          actorPlayerId: actor.playerId,
          payload: res.event.payload,
        });
      }
      return {
        protocol: FS_PROTOCOL_VERSION,
        type: "FS_ACTION_ACK",
        roomId: this.roomId,
        actionId: action.actionId,
        success: res.success,
        reason: res.error,
      };
    }

    // Try stealing enemy flag
    const distEnemy = Math.hypot(actor.x - enemyFlag.x, actor.y - enemyFlag.y);
    if (distEnemy <= STRUCTURE_INTERACT_RANGE) {
      const res = this.objectiveStateMachine.pickupFlag(
        { id: actor.playerId, faction: actor.faction, x: actor.x, y: actor.y },
        enemyFaction,
        nowMs
      );
      if (res.success) {
        actor.isCarryingFlag = true;
        if (res.event) {
          this.emitEvent({
            protocol: FS_PROTOCOL_VERSION,
            type: "FS_MATCH_EVENT",
            roomId: this.roomId,
            sequenceNumber: this.nextSequenceNumber,
            timestamp: new Date(nowMs).toISOString(),
            eventType: "FLAG_STOLEN",
            actorPlayerId: actor.playerId,
            payload: res.event.payload,
          });
        }
      }
      return {
        protocol: FS_PROTOCOL_VERSION,
        type: "FS_ACTION_ACK",
        roomId: this.roomId,
        actionId: action.actionId,
        success: res.success,
        reason: res.error,
      };
    }

    return {
      protocol: FS_PROTOCOL_VERSION,
      type: "FS_ACTION_ACK",
      roomId: this.roomId,
      actionId: action.actionId,
      success: false,
      reason: "No flag in interaction range",
    };
  }

  private resolveUsePotion(
    actor: SimulationPlayer,
    action: FsActionIntent,
    nowMs: number
  ): FsActionAcknowledgement {
    if (!canPerformAction(actor.faction, "USE_HEALING_POTION")) {
      return {
        protocol: FS_PROTOCOL_VERSION,
        type: "FS_ACTION_ACK",
        roomId: this.roomId,
        actionId: action.actionId,
        success: false,
        reason: "Zombies cannot use healing potions",
      };
    }

    const healMult =
      actor.characterClass !== "ZOMBIE_DEFAULT"
        ? CLASS_COMBAT_MODIFIERS[actor.characterClass as HumanClassId].healingMultiplier
        : 1.0;
    const healAmount = Math.round(250 * healMult);
    actor.hp = Math.min(actor.maxHp, actor.hp + healAmount);

    return {
      protocol: FS_PROTOCOL_VERSION,
      type: "FS_ACTION_ACK",
      roomId: this.roomId,
      actionId: action.actionId,
      success: true,
    };
  }

  private resolveUseAntidote(
    actor: SimulationPlayer,
    action: FsActionIntent,
    _nowMs: number
  ): FsActionAcknowledgement {
    if (!canPerformAction(actor.faction, "USE_ANTIDOTE")) {
      return {
        protocol: FS_PROTOCOL_VERSION,
        type: "FS_ACTION_ACK",
        roomId: this.roomId,
        actionId: action.actionId,
        success: false,
        reason: "Zombies cannot use antidote",
      };
    }

    const cureRes = applyCure(
      actor.infectionState,
      40,
      actor.characterClass !== "ZOMBIE_DEFAULT" ? (actor.characterClass as HumanClassId) : undefined
    );
    actor.infectionState = cureRes.state;

    return {
      protocol: FS_PROTOCOL_VERSION,
      type: "FS_ACTION_ACK",
      roomId: this.roomId,
      actionId: action.actionId,
      success: true,
    };
  }

  private resolveUseBiomass(
    actor: SimulationPlayer,
    action: FsActionIntent,
    nowMs: number
  ): FsActionAcknowledgement {
    const inv = this.inventoryManager.getPlayerState(actor.playerId);
    const stock = inv?.resources.biomass ?? 0;

    const res = consumeBiomass(actor.hp, actor.maxHp, stock, actor.lastActionTimestamp, nowMs, actor.faction);
    if (!res.success) {
      return {
        protocol: FS_PROTOCOL_VERSION,
        type: "FS_ACTION_ACK",
        roomId: this.roomId,
        actionId: action.actionId,
        success: false,
        reason: res.error,
      };
    }

    actor.hp = res.newHp;
    actor.lastActionTimestamp = nowMs;
    if (inv) {
      inv.resources.biomass = res.newBiomassStock;
    }

    return {
      protocol: FS_PROTOCOL_VERSION,
      type: "FS_ACTION_ACK",
      roomId: this.roomId,
      actionId: action.actionId,
      success: true,
    };
  }

  private resolveRepairStructure(
    actor: SimulationPlayer,
    action: FsActionIntent,
    nowMs: number
  ): FsActionAcknowledgement {
    if (!canPerformAction(actor.faction, "REPAIR_CASTLE")) {
      return {
        protocol: FS_PROTOCOL_VERSION,
        type: "FS_ACTION_ACK",
        roomId: this.roomId,
        actionId: action.actionId,
        success: false,
        reason: "Only Humans can repair castle structures",
      };
    }

    const structureId = actor.faction === "BLUE" ? "blue_castle_gate" : "red_castle_gate";
    const repairMult =
      actor.characterClass !== "ZOMBIE_DEFAULT"
        ? CLASS_COMBAT_MODIFIERS[actor.characterClass as HumanClassId].repairMultiplier
        : 1.0;
    const fortifyMultiplier = actor.fortifiedUntilMs > nowMs ? 1.4 : 1;
    const res = this.objectiveStateMachine.repairStructure(
      structureId,
      200,
      repairMult * fortifyMultiplier
    );

    return {
      protocol: FS_PROTOCOL_VERSION,
      type: "FS_ACTION_ACK",
      roomId: this.roomId,
      actionId: action.actionId,
      success: res.healedAmount > 0,
      reason: res.healedAmount === 0 ? "Structure is already at max HP" : undefined,
    };
  }

  private resolveUseSkill(
    actor: SimulationPlayer,
    action: FsActionIntent,
    nowMs: number
  ): FsActionAcknowledgement {
    const skillId = action.skillId as ActiveSkillId | undefined;
    if (!skillId) {
      return { protocol: FS_PROTOCOL_VERSION, type: "FS_ACTION_ACK", roomId: this.roomId, actionId: action.actionId, success: false, reason: "No skillId provided" };
    }

    if (actor.characterClass === "ZOMBIE_DEFAULT") {
      return { protocol: FS_PROTOCOL_VERSION, type: "FS_ACTION_ACK", roomId: this.roomId, actionId: action.actionId, success: false, reason: "Zombies do not have Human class skills" };
    }

    const skillDef = getSkillDefinition(skillId);
    if (!skillDef) {
      return { protocol: FS_PROTOCOL_VERSION, type: "FS_ACTION_ACK", roomId: this.roomId, actionId: action.actionId, success: false, reason: `Unknown skill: ${skillId}` };
    }

    if (skillDef.classId !== actor.characterClass) {
      return { protocol: FS_PROTOCOL_VERSION, type: "FS_ACTION_ACK", roomId: this.roomId, actionId: action.actionId, success: false, reason: `Skill ${skillId} not available for class ${actor.characterClass}` };
    }

    const nextAllowed = actor.skillCooldowns[skillId] ?? 0;
    if (nowMs < nextAllowed) {
      const remainingSec = Math.ceil((nextAllowed - nowMs) / 1000);
      return { protocol: FS_PROTOCOL_VERSION, type: "FS_ACTION_ACK", roomId: this.roomId, actionId: action.actionId, success: false, reason: `Skill on cooldown for ${remainingSec}s` };
    }

    const unsupportedSkillReasons: Partial<Record<ActiveSkillId, string>> = {
      CHARGE: "Charge requires authoritative dash and collision resolution",
      EXPLOSIVE_ARROW: "Explosive arrow area radius is not configured",
      SNARE_TRAP: "Snare trap requires an authoritative trap lifecycle",
      TAUNT: "Taunt requires server-controlled AI targets",
    };
    const unsupportedSkillReason = unsupportedSkillReasons[skillId];
    if (unsupportedSkillReason) {
      return {
        protocol: FS_PROTOCOL_VERSION,
        type: "FS_ACTION_ACK",
        roomId: this.roomId,
        actionId: action.actionId,
        success: false,
        reason: unsupportedSkillReason,
      };
    }

    let targets: SimulationPlayer[] = [];
    if (skillId === "SHIELD_WALL") {
      targets = Array.from(this.players.values()).filter((candidate) =>
        candidate.faction === actor.faction &&
        !candidate.isEliminated &&
        !candidate.infectionState.isDowned &&
        Math.hypot(candidate.x - actor.x, candidate.y - actor.y) <= STRUCTURE_INTERACT_RANGE
      );
    } else if (skillDef.damageMult > 0) {
      const skillRange = skillDef.rangeOverridePx ??
        (skillDef.attackType === "RANGED" ? RANGED_ATTACK_RANGE : MELEE_ATTACK_RANGE);
      if (action.targetEntityId) {
        const requestedTarget = this.players.get(action.targetEntityId);
        if (
          requestedTarget &&
          !requestedTarget.isEliminated &&
          !requestedTarget.infectionState.isDowned &&
          canTargetOrAttack(
            { id: actor.playerId, kind: actor.faction === "ZOMBIE" ? "ZOMBIE_PLAYER" : "HUMAN_PLAYER", faction: actor.faction },
            { id: requestedTarget.playerId, kind: requestedTarget.faction === "ZOMBIE" ? "ZOMBIE_PLAYER" : "HUMAN_PLAYER", faction: requestedTarget.faction }
          ) &&
          Math.hypot(requestedTarget.x - actor.x, requestedTarget.y - actor.y) > skillRange
        ) {
          return {
            protocol: FS_PROTOCOL_VERSION,
            type: "FS_ACTION_ACK",
            roomId: this.roomId,
            actionId: action.actionId,
            success: false,
            reason: "Target out of attack range",
          };
        }
      }
      const candidates = Array.from(this.players.values()).filter((candidate) => {
        if (
          candidate.playerId === actor.playerId ||
          candidate.isEliminated ||
          candidate.hp <= 0 ||
          candidate.infectionState.isDowned ||
          !canTargetOrAttack(
            { id: actor.playerId, kind: actor.faction === "ZOMBIE" ? "ZOMBIE_PLAYER" : "HUMAN_PLAYER", faction: actor.faction },
            { id: candidate.playerId, kind: candidate.faction === "ZOMBIE" ? "ZOMBIE_PLAYER" : "HUMAN_PLAYER", faction: candidate.faction }
          )
        ) return false;

        const distance = Math.hypot(candidate.x - actor.x, candidate.y - actor.y);
        if (distance > skillRange) return false;
        if (skillId !== "MULTI_SHOT") return true;

        const angle = Math.atan2(candidate.y - actor.y, candidate.x - actor.x);
        const angleDifference = Math.abs(Math.atan2(
          Math.sin(angle - actor.aimAngle),
          Math.cos(angle - actor.aimAngle)
        ));
        return angleDifference <= RANGED_HALF_ANGLE;
      });

      if (skillId === "WHIRLWIND") {
        targets = candidates;
      } else {
        const selectedTarget = action.targetEntityId
          ? candidates.find((candidate) => candidate.playerId === action.targetEntityId)
          : undefined;
        if (action.targetEntityId && !selectedTarget) {
          return {
            protocol: FS_PROTOCOL_VERSION,
            type: "FS_ACTION_ACK",
            roomId: this.roomId,
            actionId: action.actionId,
            success: false,
            reason: "Invalid, friendly, or out-of-range skill target",
          };
        }
        targets = selectedTarget ? [selectedTarget] : [];
        if (skillId === "MULTI_SHOT") {
          const spreadTargets = candidates
            .filter((candidate) => candidate !== selectedTarget)
            .sort((left, right) =>
              Math.hypot(left.x - actor.x, left.y - actor.y) -
              Math.hypot(right.x - actor.x, right.y - actor.y)
            );
          targets.push(...spreadTargets.slice(0, Math.max(0, skillDef.hitCount - targets.length)));
        }
      }

      if (targets.length === 0) {
        return {
          protocol: FS_PROTOCOL_VERSION,
          type: "FS_ACTION_ACK",
          roomId: this.roomId,
          actionId: action.actionId,
          success: false,
          reason: "No valid enemy target in skill range",
        };
      }
    } else if (skillId !== "FORTIFY") {
      return {
        protocol: FS_PROTOCOL_VERSION,
        type: "FS_ACTION_ACK",
        roomId: this.roomId,
        actionId: action.actionId,
        success: false,
        reason: `Skill effect is not implemented: ${skillId}`,
      };
    }

    // Set cooldown only after the skill's targets and effect are supported.
    actor.skillCooldowns[skillId] = nowMs + skillDef.cooldownMs;

    if (skillId === "SHIELD_WALL") {
      for (const target of targets) {
        target.shieldedUntilMs = Math.max(
          target.shieldedUntilMs,
          nowMs + skillDef.effectDurationMs
        );
      }
    } else if (skillId === "FORTIFY") {
      actor.fortifiedUntilMs = Math.max(
        actor.fortifiedUntilMs,
        nowMs + skillDef.effectDurationMs
      );
    }

    for (const targetPlayer of targets) {
      if (skillDef.damageMult <= 0) continue;

      const dmgResult = calculateDamage({
        attackType: skillDef.attackType,
        attackerClassId: actor.characterClass as HumanClassId,
        attackerFaction: actor.faction,
        targetDef: targetPlayer.def,
        skillMultiplier: skillDef.damageMult,
      });
      const appliedDamage = this.applyPlayerDamage(targetPlayer, dmgResult.finalDamage, nowMs);
      if (targetPlayer.hp === 0 && !targetPlayer.isEliminated) {
        this.eliminatePlayer(targetPlayer, actor, nowMs);
      }

      this.emitEvent({
        protocol: FS_PROTOCOL_VERSION,
        type: "FS_MATCH_EVENT",
        roomId: this.roomId,
        sequenceNumber: this.nextSequenceNumber,
        timestamp: new Date(nowMs).toISOString(),
        eventType: "PLAYER_DAMAGE",
        actorPlayerId: actor.playerId,
        payload: {
          targetPlayerId: targetPlayer.playerId,
          damage: appliedDamage,
          targetRemainingHp: targetPlayer.hp,
          targetInfection: targetPlayer.infectionState.infectionMeter,
          skillId,
        },
      });
    }

    this.emitEvent({
      protocol: FS_PROTOCOL_VERSION,
      type: "FS_MATCH_EVENT",
      roomId: this.roomId,
      sequenceNumber: this.nextSequenceNumber,
      timestamp: new Date(nowMs).toISOString(),
      eventType: "SKILL_USED",
      actorPlayerId: actor.playerId,
      payload: {
        skillId,
        effectDurationMs: skillDef.effectDurationMs,
        affectedPlayerIds: targets.map((target) => target.playerId),
      },
    });

    return { protocol: FS_PROTOCOL_VERSION, type: "FS_ACTION_ACK", roomId: this.roomId, actionId: action.actionId, success: true };
  }

  private applyPlayerDamage(target: SimulationPlayer, rawDamage: number, nowMs: number): number {
    const damage = target.shieldedUntilMs > nowMs
      ? Math.max(1, Math.floor(rawDamage * 0.5))
      : rawDamage;
    const hpBeforeDamage = target.hp;
    target.hp = Math.max(0, target.hp - damage);
    return hpBeforeDamage - target.hp;
  }

  private isInsideGraveyard(x: number, y: number): boolean {
    const distWest = Math.hypot(x - 380, y - 315);
    const distEast = Math.hypot(x - 1220, y - 315);
    return distWest <= 120 || distEast <= 120;
  }

  private emitEvent(event: FsMatchEvent): void {
    this.recentEvents.push(event);
  }

  private emitMatchConclusion(outcome: MatchOutcome, nowMs: number): void {
    this.emitEvent({
      protocol: FS_PROTOCOL_VERSION,
      type: "FS_MATCH_EVENT",
      roomId: this.roomId,
      sequenceNumber: this.nextSequenceNumber,
      timestamp: new Date(nowMs).toISOString(),
      eventType: "MATCH_CONCLUDED",
      payload: {
        winner: outcome.winner,
        reason: outcome.reason,
        statistics: outcome.statistics,
      },
    });
  }
}
