import { describe, it, expect, beforeAll, afterAll } from "vitest";
import { WebSocket } from "ws";
import { buildServer, ServerInstance } from "../../src/server.js";
import { defaultTicketValidator } from "../../src/websocket/ticket-validator.js";
import { config } from "../../src/config/index.js";

describe("World Boss Multi-Client Simulation Integration Tests", () => {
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
          // ignore parsing error
        }
      };
      ws.on("message", listener);
    });
  }

  it("simulates 5 concurrent players in a World Boss raid room", async () => {
    const roomId = "room_boss_multi_raid_1";
    const playerCount = 5;
    const sockets: WebSocket[] = [];

    // 1. Connect and join all 5 players
    for (let i = 1; i <= playerCount; i++) {
      const playerId = `player_boss_hero_${i}`;
      const ws = new WebSocket(wsUrl);
      sockets.push(ws);

      await waitForMessage(ws, (m) => m.type === "CONNECTION_ACCEPTED");

      const ticket = defaultTicketValidator.generateTicket({
        ticketId: `t_boss_${i}`,
        playerId,
        roomId,
        expiresAt: Date.now() + 60000,
      });

      ws.send(
        JSON.stringify({
          protocol: "v1",
          type: "ROOM_JOIN",
          ticket,
          roomId,
        })
      );

      const joinRes = await waitForMessage(ws, (m) => m.type === "ROOM_JOINED");
      expect(joinRes.data.playerId).toBe(playerId);
      expect(joinRes.data.roomId).toBe(roomId);
    }

    // 2. All 5 players ready up
    for (let i = 0; i < playerCount; i++) {
      sockets[i].send(
        JSON.stringify({
          protocol: "v1",
          type: "ROOM_READY",
          roomId,
          ready: true,
        })
      );
    }

    // Verify room transitioned to ACTIVE
    const readyBroadcast = await waitForMessage(
      sockets[0],
      (m) => m.type === "ROOM_MEMBER_READY" && m.data.status === "ACTIVE"
    );
    expect(readyBroadcast.data.status).toBe("ACTIVE");

    // 3. Player 1 executes attack action
    sockets[0].send(
      JSON.stringify({
        protocol: "v1",
        type: "BATTLE_ACTION",
        roomId,
        turnId: 1,
        actionId: "11111111-1111-4111-8111-111111111111",
        petInstanceId: "pet_hero_1",
        skillId: "skill_fire_strike",
        targetId: "boss",
      })
    );

    // Assert Player 5 receives synchronized BATTLE_EVENT with sequence number
    const battleEventP5 = await waitForMessage(sockets[4], (m) => m.type === "BATTLE_EVENT");
    expect(battleEventP5.type).toBe("BATTLE_EVENT");
    expect(battleEventP5.sequenceNumber).toBeDefined();
    expect(battleEventP5.data.success).toBe(true);

    // 4. Player 2 executes healing action
    sockets[1].send(
      JSON.stringify({
        protocol: "v1",
        type: "BATTLE_ACTION",
        roomId,
        turnId: 1,
        actionId: "22222222-2222-4222-8222-222222222222",
        petInstanceId: "pet_hero_2",
        skillId: "skill_sacred_heal",
        targetId: "boss",
      })
    );

    const healEventP1 = await waitForMessage(sockets[0], (m) => m.type === "BATTLE_EVENT" && m.data.actionId === "22222222-2222-4222-8222-222222222222");
    expect(healEventP1.data.success).toBe(true);

    // Close all sockets
    for (const ws of sockets) {
      ws.close();
    }
  });
});
