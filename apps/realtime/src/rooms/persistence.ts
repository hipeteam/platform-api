import { logger } from "../logger.js";
import type { RoomEvent, RoomStateSnapshot } from "./types.js";

export interface RoomPersistenceStore {
  saveRoomSnapshot(snapshot: RoomStateSnapshot): Promise<void>;
  saveRoomEvent(event: RoomEvent): Promise<void>;
  loadActiveRooms(): Promise<RoomStateSnapshot[]>;
  loadLatestSnapshot(roomId: string): Promise<RoomStateSnapshot | null>;
  loadEventsSince(roomId: string, sequenceNumber: number): Promise<RoomEvent[]>;
  deleteRoomData(roomId: string): Promise<void>;
}

export class InMemoryRoomPersistenceStore implements RoomPersistenceStore {
  private snapshots = new Map<string, RoomStateSnapshot>();
  private events = new Map<string, RoomEvent[]>();

  public async saveRoomSnapshot(snapshot: RoomStateSnapshot): Promise<void> {
    this.snapshots.set(snapshot.roomId, { ...snapshot });
    logger.debug({ roomId: snapshot.roomId, status: snapshot.status, seq: snapshot.sequenceNumber }, "Saved room snapshot checkpoint");
  }

  public async saveRoomEvent(event: RoomEvent): Promise<void> {
    const list = this.events.get(event.roomId) || [];
    // Enforce unique (room_id, sequence_number)
    const exists = list.some((e) => e.sequenceNumber === event.sequenceNumber);
    if (!exists) {
      list.push({ ...event });
      this.events.set(event.roomId, list);
    }
  }

  public async loadActiveRooms(): Promise<RoomStateSnapshot[]> {
    const activeStatuses = ["WAITING", "STARTING", "ACTIVE", "RECOVERING", "PAUSED"];
    return Array.from(this.snapshots.values()).filter((s) => activeStatuses.includes(s.status));
  }

  public async loadLatestSnapshot(roomId: string): Promise<RoomStateSnapshot | null> {
    const snap = this.snapshots.get(roomId);
    return snap ? { ...snap } : null;
  }

  public async loadEventsSince(roomId: string, sequenceNumber: number): Promise<RoomEvent[]> {
    const list = this.events.get(roomId) || [];
    return list
      .filter((e) => e.sequenceNumber > sequenceNumber)
      .sort((a, b) => a.sequenceNumber - b.sequenceNumber)
      .map((e) => ({ ...e }));
  }

  public async deleteRoomData(roomId: string): Promise<void> {
    this.snapshots.delete(roomId);
    this.events.delete(roomId);
  }

  public clear(): void {
    this.snapshots.clear();
    this.events.clear();
  }
}

export const defaultPersistenceStore = new InMemoryRoomPersistenceStore();
