import { describe, it, expect, beforeAll, afterAll } from "vitest";
import { WebSocket } from "ws";
import { buildServer, ServerInstance } from "../../src/server.js";
import { config } from "../../src/config/index.js";

describe("PvP Duel 1v1 Realtime WebSocket Integration Tests", () => {
  let server: ServerInstance;
  let wsUrl: string;

  beforeAll(async () => {
    config.port = 0;
    server = buildServer();
    await server.start();
    const port = server.app.server.address();
    const portNum = typeof port === "object" && port ? port.port : 3001;
    wsUrl = `ws://127.0.0.1:${portNum}/ws`;
  });

  afterAll(async () => {
    await server.stop();
  });

  function waitForMessage(ws: WebSocket, predicate?: (msg: any) => boolean): Promise<any> {
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error("Timeout waiting for message")), 4000);
      const listener = (data: any) => {
        try {
          const parsed = JSON.parse(data.toString());
          if (!predicate || predicate(parsed)) {
            clearTimeout(timer);
            ws.off("message", listener);
            resolve(parsed);
          }
        } catch {
          // ignore parsing error for non-matching payloads
        }
      };
      ws.on("message", listener);
    });
  }

  it("handles matchmaking, join, ready, turn resolution, and match completion", async () => {
    // 1. Player A and Player B connect to WebSocket
    const wsA = new WebSocket(wsUrl);
    const wsB = new WebSocket(wsUrl);

    await Promise.all([
      waitForMessage(wsA, (m) => m.type === "CONNECTION_ACCEPTED"),
      waitForMessage(wsB, (m) => m.type === "CONNECTION_ACCEPTED"),
    ]);

    // 2. Both players join the matchmaking queue
    wsA.send(
      JSON.stringify({
        protocol: "v1",
        type: "QUEUE_JOIN",
        playerId: "player_alice",
        rating: 1000,
      })
    );

    // Player A receives QUEUE_JOINED ack
    const ackA = await waitForMessage(wsA, (m) => m.type === "QUEUE_JOINED");
    expect(ackA.data.playerId).toBe("player_alice");

    // Player B joins queue -> match should be found!
    wsB.send(
      JSON.stringify({
        protocol: "v1",
        type: "QUEUE_JOIN",
        playerId: "player_bob",
        rating: 1050,
      })
    );

    // Both players should receive MATCH_FOUND
    const [matchA, matchB] = await Promise.all([
      waitForMessage(wsA, (m) => m.type === "MATCH_FOUND"),
      waitForMessage(wsB, (m) => m.type === "MATCH_FOUND"),
    ]);

    expect(matchA.data.roomId).toBe(matchB.data.roomId);
    expect(matchA.data.ticket).toBeDefined();
    expect(matchB.data.ticket).toBeDefined();
    expect(matchA.data.opponent.playerId).toBe("player_bob");
    expect(matchB.data.opponent.playerId).toBe("player_alice");

    const duelRoomId = matchA.data.roomId;

    // 3. Both players join the provisioned PvP room
    wsA.send(
      JSON.stringify({
        protocol: "v1",
        type: "ROOM_JOIN",
        ticket: matchA.data.ticket,
        roomId: duelRoomId,
      })
    );
    await waitForMessage(wsA, (m) => m.type === "ROOM_JOINED");

    wsB.send(
      JSON.stringify({
        protocol: "v1",
        type: "ROOM_JOIN",
        ticket: matchB.data.ticket,
        roomId: duelRoomId,
      })
    );
    await waitForMessage(wsB, (m) => m.type === "ROOM_JOINED");

    // 4. Both players declare READY
    wsA.send(JSON.stringify({ protocol: "v1", type: "ROOM_READY", roomId: duelRoomId, ready: true }));
    wsB.send(JSON.stringify({ protocol: "v1", type: "ROOM_READY", roomId: duelRoomId, ready: true }));

    // Both should receive PVP_MATCH_STARTED
    const [startedA, startedB] = await Promise.all([
      waitForMessage(wsA, (m) => m.type === "PVP_MATCH_STARTED"),
      waitForMessage(wsB, (m) => m.type === "PVP_MATCH_STARTED"),
    ]);

    expect(startedA.data.roomId).toBe(duelRoomId);
    expect(startedA.data.currentTurn).toBe(1);
    expect(startedB.data.player1.id).toBe("player_alice");

    // 5. Submit BATTLE_ACTION from both players for Turn 1
    wsA.send(
      JSON.stringify({
        protocol: "v1",
        type: "BATTLE_ACTION",
        roomId: duelRoomId,
        turnId: 1,
        actionId: "11111111-1111-4111-8111-111111111111",
        petInstanceId: startedA.data.player1.pet.petId,
        skillId: "basic_strike",
        targetId: startedA.data.player2.pet.petId,
      })
    );

    // Player A gets ACTION_ACCEPTED waiting for opponent
    const acceptedA = await waitForMessage(wsA, (m) => m.type === "ACTION_ACCEPTED");
    expect(acceptedA.data.waitingForOpponent).toBe(true);

    // Player B submits their action
    wsB.send(
      JSON.stringify({
        protocol: "v1",
        type: "BATTLE_ACTION",
        roomId: duelRoomId,
        turnId: 1,
        actionId: "22222222-2222-4222-8222-222222222222",
        petInstanceId: startedB.data.player2.pet.petId,
        skillId: "fire_burst",
        targetId: startedB.data.player1.pet.petId,
      })
    );

    // Both receive PVP_TURN_RESOLVED!
    const [turnA, turnB] = await Promise.all([
      waitForMessage(wsA, (m) => m.type === "PVP_TURN_RESOLVED"),
      waitForMessage(wsB, (m) => m.type === "PVP_TURN_RESOLVED"),
    ]);

    expect(turnA.data.turn).toBe(1);
    expect(turnA.data.events).toHaveLength(2);
    expect(turnB.data.events[0].damageDealt).toBeGreaterThan(0);

    // Clean up connections
    wsA.close();
    wsB.close();
  });

  it("annuls PvP match with 0 rating adjustment when a player disconnects (Confirmed Beta Option B)", async () => {
    const wsA = new WebSocket(wsUrl);
    const wsB = new WebSocket(wsUrl);

    await Promise.all([
      waitForMessage(wsA, (m) => m.type === "CONNECTION_ACCEPTED"),
      waitForMessage(wsB, (m) => m.type === "CONNECTION_ACCEPTED"),
    ]);

    // Fast-track match
    wsA.send(JSON.stringify({ protocol: "v1", type: "QUEUE_JOIN", playerId: "p_annul_1", rating: 1200 }));
    await waitForMessage(wsA, (m) => m.type === "QUEUE_JOINED");

    wsB.send(JSON.stringify({ protocol: "v1", type: "QUEUE_JOIN", playerId: "p_annul_2", rating: 1210 }));
    const [matchA, matchB] = await Promise.all([
      waitForMessage(wsA, (m) => m.type === "MATCH_FOUND"),
      waitForMessage(wsB, (m) => m.type === "MATCH_FOUND"),
    ]);

    const roomId = matchA.data.roomId;
    wsA.send(JSON.stringify({ protocol: "v1", type: "ROOM_JOIN", ticket: matchA.data.ticket, roomId }));
    wsB.send(JSON.stringify({ protocol: "v1", type: "ROOM_JOIN", ticket: matchB.data.ticket, roomId }));
    await Promise.all([
      waitForMessage(wsA, (m) => m.type === "ROOM_JOINED"),
      waitForMessage(wsB, (m) => m.type === "ROOM_JOINED"),
    ]);

    wsA.send(JSON.stringify({ protocol: "v1", type: "ROOM_READY", roomId, ready: true }));
    wsB.send(JSON.stringify({ protocol: "v1", type: "ROOM_READY", roomId, ready: true }));
    await waitForMessage(wsA, (m) => m.type === "PVP_MATCH_STARTED");

    // Player B disconnects abruptly
    wsB.close();

    // Player A receives PLAYER_DISCONNECTED notice with 60s grace period info
    const disconnectNotice = await waitForMessage(wsA, (m) => m.type === "PLAYER_DISCONNECTED");
    expect(disconnectNotice.data.playerId).toBe("p_annul_2");
    expect(disconnectNotice.data.gracePeriodSeconds).toBe(60);

    // Fast-forward or trigger grace period expiration on room directly
    const room = server.roomManager.getRoom(roomId);
    expect(room).toBeDefined();

    // Emulate grace period expiration
    (room as any).handleGracePeriodExpired("p_annul_2");

    // Player A receives MATCH_ANNULLED with 0 rating adjustment (Option B)
    const annulEvent = await waitForMessage(wsA, (m) => m.type === "MATCH_ANNULLED");
    expect(annulEvent.data.reason).toBe("DISCONNECT_TIMEOUT");
    expect(annulEvent.data.ratingAdjustment).toBe(0);
    expect(annulEvent.data.result.ratingChanges[0].delta).toBe(0);
    expect(annulEvent.data.result.ratingChanges[1].delta).toBe(0);
    expect(room?.getStatus()).toBe("CANCELLED");

    wsA.close();
  });
});
