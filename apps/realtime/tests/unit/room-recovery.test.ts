import { describe, it, expect } from "vitest";
import { RoomManager } from "../../src/rooms/room-manager.js";
import { InMemoryRoomPersistenceStore } from "../../src/rooms/persistence.js";

describe("Room Recovery Unit Tests", () => {
  it("reconstructs active rooms from persistent snapshots on startup recovery", async () => {
    const store = new InMemoryRoomPersistenceStore();
    const manager1 = new RoomManager(store);

    // 1. Create a room and emit events
    const originalRoom = manager1.createWorldBossRoom({ roomId: "room_recover_1" });
    originalRoom.addParticipant("player_survivor");
    originalRoom.emitRoomEvent("PHASE_1_STARTED", { bossHp: 100000 });
    originalRoom.saveCheckpoint();

    const lastSeq = originalRoom.getSequenceNumber();

    // 2. Simulate server restart: new manager with same persistence store
    const manager2 = new RoomManager(store);
    const recoveryResult = await manager2.performStartupRecovery();

    expect(recoveryResult.recoveredCount).toBe(1);

    const recoveredRoom = manager2.getRoom("room_recover_1");
    expect(recoveredRoom).toBeDefined();
    expect(recoveredRoom?.getStatus()).toBe("WAITING");
    expect(recoveredRoom?.getSequenceNumber()).toBe(lastSeq);

    const p = recoveredRoom?.getParticipant("player_survivor");
    expect(p).toBeDefined();
    expect(p?.connectionStatus).toBe("DISCONNECTED"); // Disconnected until client reconnects
  });

  it("marks expired rooms as EXPIRED/CANCELLED during recovery if max duration passed while offline", async () => {
    const store = new InMemoryRoomPersistenceStore();

    // Create an expired snapshot
    await store.saveRoomSnapshot({
      roomId: "room_stale_1",
      roomType: "WORLD_BOSS",
      status: "ACTIVE",
      participants: [],
      currentTurn: 1,
      sequenceNumber: 10,
      createdAt: "2026-01-01T00:00:00.000Z",
      expiresAt: "2026-01-01T00:30:00.000Z", // Expired months ago
      updatedAt: "2026-01-01T00:10:00.000Z",
    });

    const manager = new RoomManager(store);
    const recoveryResult = await manager.performStartupRecovery();

    expect(recoveryResult.cancelledCount).toBe(1);
    expect(manager.getRoom("room_stale_1")).toBeUndefined();
  });
});
