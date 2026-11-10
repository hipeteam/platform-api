import { describe, it, expect, beforeAll, afterAll } from "vitest";
import { WebSocket } from "ws";
import { buildServer, ServerInstance } from "../../src/server.js";
import { defaultTicketValidator } from "../../src/websocket/ticket-validator.js";
import { config } from "../../src/config/index.js";

describe("Room Lifecycle & Multiplayer WebSocket Integration Tests", () => {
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

  it("handles multi-client join, ready states, action resolution, and snapshot synchronization", async () => {
    const roomId = "room_pvp_omega_1";

    // 1. Client A connects
    const wsA = new WebSocket(wsUrl);
    await waitForMessage(wsA, (m) => m.type === "CONNECTION_ACCEPTED");

    const ticketA = defaultTicketValidator.generateTicket({
      ticketId: "t_a_1",
      playerId: "player_alice",
      roomId,
      expiresAt: Date.now() + 60000,
    });

    wsA.send(
      JSON.stringify({
        protocol: "v1",
        type: "ROOM_JOIN",
        ticket: ticketA,
        roomId,
      })
    );

    const joinA = await waitForMessage(wsA, (m) => m.type === "ROOM_JOINED");
    expect(joinA.data.playerId).toBe("player_alice");

    // 2. Client B connects
    const wsB = new WebSocket(wsUrl);
    await waitForMessage(wsB, (m) => m.type === "CONNECTION_ACCEPTED");

    const ticketB = defaultTicketValidator.generateTicket({
      ticketId: "t_b_1",
      playerId: "player_bob",
      roomId,
      expiresAt: Date.now() + 60000,
    });

    wsB.send(
      JSON.stringify({
        protocol: "v1",
        type: "ROOM_JOIN",
        ticket: ticketB,
        roomId,
      })
    );

    const joinB = await waitForMessage(wsB, (m) => m.type === "ROOM_JOINED");
    expect(joinB.data.playerId).toBe("player_bob");

    // 3. Both players set READY
    wsA.send(JSON.stringify({ protocol: "v1", type: "ROOM_READY", roomId, ready: true }));
    wsB.send(JSON.stringify({ protocol: "v1", type: "ROOM_READY", roomId, ready: true }));

    // Both should receive ROOM_MEMBER_READY with roomStatus: ACTIVE
    const readyBroadcast = await waitForMessage(
      wsA,
      (m) => m.type === "ROOM_MEMBER_READY" && m.data.status === "ACTIVE"
    );
    expect(readyBroadcast.data.status).toBe("ACTIVE");

    // 4. Client A executes BATTLE_ACTION
    wsA.send(
      JSON.stringify({
        protocol: "v1",
        type: "BATTLE_ACTION",
        roomId,
        turnId: 1,
        actionId: "c8d19762-b7e1-4fc3-a554-1b94d1f5e27a",
        petInstanceId: "pet_alice_1",
        skillId: "skill_fire_strike",
        targetId: "pet_bob_1",
      })
    );

    // Client B receives BATTLE_EVENT with sequence number
    const battleEvent = await waitForMessage(wsB, (m) => m.type === "BATTLE_EVENT");
    expect(battleEvent.type).toBe("BATTLE_EVENT");
    expect(battleEvent.sequenceNumber).toBeDefined();
    expect(battleEvent.data.actionId).toBe("c8d19762-b7e1-4fc3-a554-1b94d1f5e27a");

    // 5. Client B requests full SNAPSHOT
    wsB.send(JSON.stringify({ protocol: "v1", type: "REQUEST_SNAPSHOT", roomId }));

    const snapshotMsg = await waitForMessage(wsB, (m) => m.type === "ROOM_STATE");
    expect(snapshotMsg.type).toBe("ROOM_STATE");
    expect(snapshotMsg.data.roomId).toBe(roomId);
    expect(snapshotMsg.data.status).toBe("ACTIVE");
    expect(snapshotMsg.data.participants.length).toBe(2);

    wsA.close();
    wsB.close();
  });
});
