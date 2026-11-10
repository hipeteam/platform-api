import { describe, it, expect, beforeEach } from "vitest";
import { Matchmaker, createDefaultCombatPet } from "../../src/matchmaking/matchmaker.js";
import { RoomManager } from "../../src/rooms/room-manager.js";
import { TicketValidator } from "../../src/websocket/ticket-validator.js";

describe("Matchmaker Unit Tests", () => {
  let matchmaker: Matchmaker;
  let roomManager: RoomManager;
  let ticketValidator: TicketValidator;

  beforeEach(() => {
    roomManager = new RoomManager();
    ticketValidator = new TicketValidator("test_secret_for_matching");
    matchmaker = new Matchmaker(roomManager, ticketValidator);
  });

  it("returns null when only 1 player is in queue", () => {
    const match = matchmaker.enqueue({
      playerId: "p1",
      rating: 1000,
      pet: createDefaultCombatPet("p1"),
      connectionId: "conn_1",
      queuedAt: Date.now(),
    });

    expect(match).toBeNull();
    expect(matchmaker.getQueueSize()).toBe(1);
  });

  it("matches two players within acceptable rating window and creates PvP room", () => {
    matchmaker.enqueue({
      playerId: "p1",
      rating: 1000,
      pet: createDefaultCombatPet("p1"),
      connectionId: "conn_1",
      queuedAt: Date.now(),
    });

    const match = matchmaker.enqueue({
      playerId: "p2",
      rating: 1050, // Diff is 50, within 150 window
      pet: createDefaultCombatPet("p2"),
      connectionId: "conn_2",
      queuedAt: Date.now(),
    });

    expect(match).not.toBeNull();
    expect(match?.roomId).toMatch(/^pvp_/);
    expect(match?.player1.playerId).toBe("p1");
    expect(match?.player2.playerId).toBe("p2");
    expect(match?.ticket1).toBeDefined();
    expect(match?.ticket2).toBeDefined();

    // Verify room was provisioned in room manager
    const room = roomManager.getRoom(match!.roomId);
    expect(room).toBeDefined();
    expect(room?.roomType).toBe("PVP_DUEL");
    expect(room?.pvpEngine).toBeDefined();

    // Queue should now be empty
    expect(matchmaker.getQueueSize()).toBe(0);
  });

  it("does not match players with large rating difference when queue time is fresh", () => {
    matchmaker.enqueue({
      playerId: "p1",
      rating: 1000,
      pet: createDefaultCombatPet("p1"),
      connectionId: "conn_1",
      queuedAt: Date.now(),
    });

    // Rating difference 500 > base 150 window
    const match = matchmaker.enqueue({
      playerId: "p_pro",
      rating: 1500,
      pet: createDefaultCombatPet("p_pro"),
      connectionId: "conn_pro",
      queuedAt: Date.now(),
    });

    expect(match).toBeNull();
    expect(matchmaker.getQueueSize()).toBe(2);
  });

  it("expands rating window over time to pair waiting players", () => {
    // p1 has been waiting for 40 seconds -> window expands by 8 * 50 = 400 (total 550)
    matchmaker.enqueue({
      playerId: "p1",
      rating: 1000,
      pet: createDefaultCombatPet("p1"),
      connectionId: "conn_1",
      queuedAt: Date.now() - 40000,
    });

    // p2 arrives with 1400 rating (diff 400 <= 550)
    const match = matchmaker.enqueue({
      playerId: "p2",
      rating: 1400,
      pet: createDefaultCombatPet("p2"),
      connectionId: "conn_2",
      queuedAt: Date.now(),
    });

    expect(match).not.toBeNull();
    expect(matchmaker.getQueueSize()).toBe(0);
  });

  it("dequeues players upon request or disconnect", () => {
    matchmaker.enqueue({
      playerId: "p1",
      rating: 1000,
      pet: createDefaultCombatPet("p1"),
      connectionId: "conn_1",
      queuedAt: Date.now(),
    });

    expect(matchmaker.dequeue("p1")).toBe(true);
    expect(matchmaker.getQueueSize()).toBe(0);

    matchmaker.enqueue({
      playerId: "p2",
      rating: 1100,
      pet: createDefaultCombatPet("p2"),
      connectionId: "conn_2",
      queuedAt: Date.now(),
    });

    expect(matchmaker.removeByConnectionId("conn_2")).toBe("p2");
    expect(matchmaker.getQueueSize()).toBe(0);
  });
});
