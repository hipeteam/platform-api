import { logger } from "../logger.js";
import { GameRoom, type GameRoomOptions } from "./room.js";
import {
  defaultPersistenceStore,
  type RoomPersistenceStore,
} from "./persistence.js";
import type { RoomStateSnapshot, RoomType } from "./types.js";

export class RoomManager {
  private rooms = new Map<string, GameRoom>();
  private persistenceStore: RoomPersistenceStore;
  private sweepTimer?: NodeJS.Timeout;

  constructor(persistenceStore = defaultPersistenceStore) {
    this.persistenceStore = persistenceStore;
    this.startSweepTimer();
  }

  public getRoom(roomId: string): GameRoom | undefined {
    return this.rooms.get(roomId);
  }

  public getActiveRoomCount(): number {
    return this.rooms.size;
  }

  public getAllRooms(): GameRoom[] {
    return Array.from(this.rooms.values());
  }

  public createRoom(options: GameRoomOptions): GameRoom {
    const room = new GameRoom({
      ...options,
      persistenceStore: this.persistenceStore,
    });

    this.rooms.set(room.roomId, room);
    logger.info({ roomId: room.roomId, roomType: room.roomType }, "Created new game room");
    return room;
  }

  public createWorldBossRoom(customOptions?: Partial<GameRoomOptions>): GameRoom {
    return this.createRoom({
      roomType: "WORLD_BOSS",
      maxParticipants: 10,
      maxDurationSeconds: 1800, // 30 mins
      ...customOptions,
    });
  }

  public createPvPRoom(customOptions?: Partial<GameRoomOptions>): GameRoom {
    return this.createRoom({
      roomType: "PVP_DUEL",
      maxParticipants: 2,
      maxDurationSeconds: 600, // 10 mins
      disconnectGraceSeconds: 60, // 60s per confirmed Beta decision
      ...customOptions,
    });
  }

  public findRoomByPlayer(playerId: string): GameRoom | undefined {
    for (const room of this.rooms.values()) {
      if (room.getParticipant(playerId)) {
        return room;
      }
    }
    return undefined;
  }

  public removeRoom(roomId: string): void {
    const room = this.rooms.get(roomId);
    if (room) {
      room.teardown();
      this.rooms.delete(roomId);
      logger.info({ roomId }, "Removed room from active registry");
    }
  }

  // ---------------------------------------------------------------------------
  // Startup Recovery Routine (Interrupted Process / Render Sleep)
  // ---------------------------------------------------------------------------

  public async performStartupRecovery(): Promise<{
    recoveredCount: number;
    cancelledCount: number;
  }> {
    logger.info("Starting room recovery routine from persistence store...");
    const activeSnapshots = await this.persistenceStore.loadActiveRooms();

    let recoveredCount = 0;
    let cancelledCount = 0;

    for (const snapshot of activeSnapshots) {
      try {
        // Check if snapshot is expired past max room duration
        const isExpired = new Date(snapshot.expiresAt).getTime() < Date.now();
        if (isExpired) {
          logger.warn({ roomId: snapshot.roomId }, "Interrupted room expired while server was offline; cancelling");
          snapshot.status = "EXPIRED";
          await this.persistenceStore.saveRoomSnapshot(snapshot);
          cancelledCount++;
          continue;
        }

        // Reconstruct room
        const room = new GameRoom({
          roomId: snapshot.roomId,
          roomType: snapshot.roomType,
          persistenceStore: this.persistenceStore,
        });

        room.restoreFromSnapshot(snapshot);

        // Load and apply any events after snapshot sequence
        const pendingEvents = await this.persistenceStore.loadEventsSince(
          snapshot.roomId,
          snapshot.sequenceNumber
        );

        for (const event of pendingEvents) {
          // Fast-forward sequence
          (room as any).sequenceNumber = event.sequenceNumber;
        }

        this.rooms.set(room.roomId, room);
        recoveredCount++;

        logger.info(
          { roomId: room.roomId, status: room.getStatus(), seq: room.getSequenceNumber() },
          "Successfully recovered active room into memory"
        );
      } catch (err) {
        logger.error({ err, roomId: snapshot.roomId }, "Failed to recover room");
        cancelledCount++;
      }
    }

    logger.info({ recoveredCount, cancelledCount }, "Room startup recovery routine completed");
    return { recoveredCount, cancelledCount };
  }

  // ---------------------------------------------------------------------------
  // Periodic Sweep Timer for Idle / Expired Rooms
  // ---------------------------------------------------------------------------

  private startSweepTimer(): void {
    this.sweepTimer = setInterval(() => {
      for (const [roomId, room] of this.rooms.entries()) {
        const check = room.checkExpiry();
        if (check !== "ACTIVE") {
          logger.info({ roomId, outcome: check }, "Room expired or idle timed out");
          // Retain finished room briefly, then remove
          setTimeout(() => {
            this.removeRoom(roomId);
          }, 30000).unref();
        }
      }
    }, 30000); // Sweep every 30s
    this.sweepTimer.unref();
  }

  public shutdown(): void {
    if (this.sweepTimer) {
      clearInterval(this.sweepTimer);
    }
    for (const room of this.rooms.values()) {
      room.saveCheckpoint();
      room.teardown();
    }
    this.rooms.clear();
  }
}

export const defaultRoomManager = new RoomManager();
