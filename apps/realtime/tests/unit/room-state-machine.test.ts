import { describe, it, expect } from "vitest";
import { GameRoom } from "../../src/rooms/room.js";

describe("Room State Machine Unit Tests", () => {
  it("initializes room in WAITING state", () => {
    const room = new GameRoom({ roomType: "WORLD_BOSS" });
    expect(room.getStatus()).toBe("WAITING");
    expect(room.getSequenceNumber()).toBeGreaterThan(0); // Emits ROOM_STATE_CHANGED
  });

  it("follows valid lifecycle transitions: WAITING -> STARTING -> ACTIVE -> FINISHING -> COMPLETED", () => {
    const room = new GameRoom({ roomType: "WORLD_BOSS" });
    expect(room.getStatus()).toBe("WAITING");

    room.transitionTo("STARTING");
    expect(room.getStatus()).toBe("STARTING");

    room.transitionTo("ACTIVE");
    expect(room.getStatus()).toBe("ACTIVE");

    room.transitionTo("FINISHING");
    expect(room.getStatus()).toBe("FINISHING");

    room.transitionTo("COMPLETED");
    expect(room.getStatus()).toBe("COMPLETED");
  });

  it("throws error on invalid state transition (e.g. WAITING -> COMPLETED)", () => {
    const room = new GameRoom({ roomType: "WORLD_BOSS" });
    expect(() => room.transitionTo("COMPLETED")).toThrowError(/Invalid state transition/);
  });

  it("increments sequence number strictly monotonically on every room event", () => {
    const room = new GameRoom({ roomType: "WORLD_BOSS" });
    const initialSeq = room.getSequenceNumber();

    const e1 = room.emitRoomEvent("TEST_EVENT_1", { foo: "bar" });
    expect(e1.sequenceNumber).toBe(initialSeq + 1);

    const e2 = room.emitRoomEvent("TEST_EVENT_2", { baz: 123 });
    expect(e2.sequenceNumber).toBe(initialSeq + 2);
  });

  it("deduplicates actions using actionId (idempotent duplicate submission)", () => {
    const room = new GameRoom({ roomType: "WORLD_BOSS" });
    room.transitionTo("STARTING");
    room.transitionTo("ACTIVE");

    let executionCount = 0;
    const resolver = () => {
      executionCount++;
      return { success: true, data: { damage: 150 } };
    };

    const actionId = "action-uuid-112233";

    // First execution
    const res1 = room.executeAction(actionId, 1, "player_1", resolver);
    expect(res1.success).toBe(true);
    expect(executionCount).toBe(1);

    // Duplicate execution with same actionId
    const res2 = room.executeAction(actionId, 1, "player_1", resolver);
    expect(res2.success).toBe(true);
    // Verified: Resolver was NOT called a second time
    expect(executionCount).toBe(1);
    expect(res2.sequenceNumber).toBe(res1.sequenceNumber);
  });
});
