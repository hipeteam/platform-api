import { describe, it, expect, vi } from "vitest";
import { GameRoom } from "../../src/rooms/room.js";

describe("Room Reconnection & Catch-Up Unit Tests", () => {
  it("provides DELTA events when client gap is within event buffer", () => {
    const room = new GameRoom({ roomType: "WORLD_BOSS" });
    room.addParticipant("player_alpha");

    // Emit 5 events
    room.emitRoomEvent("EVENT_A", { v: 1 });
    room.emitRoomEvent("EVENT_B", { v: 2 });
    room.emitRoomEvent("EVENT_C", { v: 3 });
    const lastEvent = room.emitRoomEvent("EVENT_D", { v: 4 });

    // Client last saw sequence 2
    const catchUp = room.getCatchUpPayload(2);
    expect(catchUp.mode).toBe("DELTA");
    expect(catchUp.events).toBeDefined();
    expect(catchUp.events?.length).toBe(lastEvent.sequenceNumber - 2);
    expect(catchUp.events?.[0].sequenceNumber).toBe(3);
  });

  it("provides full SNAPSHOT when client gap exceeds circular buffer capacity", () => {
    const room = new GameRoom({ roomType: "WORLD_BOSS" });
    room.addParticipant("player_beta");

    // Emit 60 events (exceeding 50 buffer capacity)
    for (let i = 0; i < 60; i++) {
      room.emitRoomEvent(`BURST_EVENT_${i}`, { index: i });
    }

    // Client missed almost all events (last seen sequence 1)
    const catchUp = room.getCatchUpPayload(1);
    expect(catchUp.mode).toBe("SNAPSHOT");
    expect(catchUp.snapshot).toBeDefined();
    expect(catchUp.snapshot?.sequenceNumber).toBe(room.getSequenceNumber());
  });

  it("handles disconnect and cancels/annuls PvP match when 60s grace period expires", () => {
    vi.useFakeTimers();

    const room = new GameRoom({
      roomType: "PVP_DUEL",
      disconnectGraceSeconds: 60,
    });

    room.addParticipant("player_p1");
    room.addParticipant("player_p2");
    room.setParticipantReady("player_p1", true);
    room.setParticipantReady("player_p2", true);

    expect(room.getStatus()).toBe("ACTIVE");

    // Player 1 disconnects
    room.handleParticipantDisconnect("player_p1");
    const p1 = room.getParticipant("player_p1");
    expect(p1?.connectionStatus).toBe("DISCONNECTED");

    // Advance timer by 59 seconds (within grace period)
    vi.advanceTimersByTime(59000);
    expect(room.getStatus()).toBe("ACTIVE");

    // Advance 2 more seconds (61s total -> grace period expired)
    vi.advanceTimersByTime(2000);

    // Verified: Per confirmed Beta Option B, PvP match is ANNULLED (CANCELLED)
    expect(room.getStatus()).toBe("CANCELLED");

    vi.useRealTimers();
  });

  it("restores participant to CONNECTED if reconnect occurs before 60s expires", () => {
    vi.useFakeTimers();

    const room = new GameRoom({
      roomType: "PVP_DUEL",
      disconnectGraceSeconds: 60,
    });

    room.addParticipant("player_p1");
    room.handleParticipantDisconnect("player_p1");

    // 30 seconds pass
    vi.advanceTimersByTime(30000);

    // Player reconnects
    room.handleParticipantReconnect("player_p1", "conn_new_999");
    const p1 = room.getParticipant("player_p1");
    expect(p1?.connectionStatus).toBe("CONNECTED");
    expect(p1?.connectionId).toBe("conn_new_999");

    // Advance past original 60s
    vi.advanceTimersByTime(40000);
    // Verified: Room not cancelled because player reconnected in time
    expect(room.getStatus()).not.toBe("CANCELLED");

    vi.useRealTimers();
  });
});
