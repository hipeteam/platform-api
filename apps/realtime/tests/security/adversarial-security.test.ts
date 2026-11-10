import { describe, it, expect, beforeAll, afterAll } from "vitest";
import { WebSocket } from "ws";
import crypto from "crypto";
import { buildServer, ServerInstance } from "../../src/server.js";
import { defaultTicketValidator } from "../../src/websocket/ticket-validator.js";
import { config } from "../../src/config/index.js";
import { ErrorCode } from "../../src/protocol/errors.js";

describe("Adversarial Security & Resilience Test Suite", () => {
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
          // ignore
        }
      };
      ws.on("message", listener);
    });
  }

  // ---------------------------------------------------------------------------
  // 1. TICKET SECURITY & TAMPER RESISTANCE
  // ---------------------------------------------------------------------------

  it("rejects ticket with forged HMAC signature", async () => {
    const ws = new WebSocket(wsUrl);
    await waitForMessage(ws, (m) => m.type === "CONNECTION_ACCEPTED");

    // Forge ticket by tampering with payload
    const legitTicket = defaultTicketValidator.generateTicket({
      ticketId: "t_legit",
      playerId: "p_attacker",
      roomId: "room_secure",
      expiresAt: Date.now() + 60000,
    });

    const [payloadBase64] = legitTicket.split(".");
    const forgedTicket = `${payloadBase64}.forged_fake_signature_hex`;

    ws.send(
      JSON.stringify({
        protocol: "v1",
        type: "ROOM_JOIN",
        ticket: forgedTicket,
        roomId: "room_secure",
      })
    );

    const errorMsg = await waitForMessage(ws, (m) => m.type === "ERROR");
    expect(errorMsg.data.code).toBe(ErrorCode.TICKET_INVALID);
    ws.close();
  });

  it("rejects replayed ticket when nonce has already been consumed", async () => {
    const ws = new WebSocket(wsUrl);
    await waitForMessage(ws, (m) => m.type === "CONNECTION_ACCEPTED");

    const singleUseTicket = defaultTicketValidator.generateTicket({
      ticketId: "t_single_use",
      playerId: "p_user_1",
      roomId: "room_replay_test",
      expiresAt: Date.now() + 60000,
    });

    // 1st consumption: succeeds
    ws.send(
      JSON.stringify({
        protocol: "v1",
        type: "ROOM_JOIN",
        ticket: singleUseTicket,
        roomId: "room_replay_test",
      })
    );
    const joined = await waitForMessage(ws, (m) => m.type === "ROOM_JOINED");
    expect(joined.data.playerId).toBe("p_user_1");

    // 2nd consumption attempt with same ticket (Replay Attack): rejected!
    const ws2 = new WebSocket(wsUrl);
    await waitForMessage(ws2, (m) => m.type === "CONNECTION_ACCEPTED");

    ws2.send(
      JSON.stringify({
        protocol: "v1",
        type: "ROOM_JOIN",
        ticket: singleUseTicket,
        roomId: "room_replay_test",
      })
    );

    const replayError = await waitForMessage(ws2, (m) => m.type === "ERROR");
    expect(replayError.data.code).toBe(ErrorCode.TICKET_ALREADY_USED);

    ws.close();
    ws2.close();
  });

  it("rejects expired connection tickets", async () => {
    const ws = new WebSocket(wsUrl);
    await waitForMessage(ws, (m) => m.type === "CONNECTION_ACCEPTED");

    const expiredTicket = defaultTicketValidator.generateTicket({
      ticketId: "t_expired",
      playerId: "p_late",
      roomId: "room_expired_test",
      expiresAt: Date.now() - 5000, // Expired 5 seconds ago
    });

    ws.send(
      JSON.stringify({
        protocol: "v1",
        type: "ROOM_JOIN",
        ticket: expiredTicket,
        roomId: "room_expired_test",
      })
    );

    const errorMsg = await waitForMessage(ws, (m) => m.type === "ERROR");
    expect(errorMsg.data.code).toBe(ErrorCode.TICKET_EXPIRED);
    ws.close();
  });

  it("rejects cross-room ticket scope bypass attempts", async () => {
    const ws = new WebSocket(wsUrl);
    await waitForMessage(ws, (m) => m.type === "CONNECTION_ACCEPTED");

    // Ticket generated for room_alpha
    const ticketAlpha = defaultTicketValidator.generateTicket({
      ticketId: "t_alpha",
      playerId: "p_infiltrator",
      roomId: "room_alpha",
      expiresAt: Date.now() + 60000,
    });

    // Attempting to join room_beta with ticket for room_alpha
    ws.send(
      JSON.stringify({
        protocol: "v1",
        type: "ROOM_JOIN",
        ticket: ticketAlpha,
        roomId: "room_beta",
      })
    );

    const errorMsg = await waitForMessage(ws, (m) => m.type === "ERROR");
    expect(errorMsg.data.code).toBe(ErrorCode.TICKET_INVALID);
    ws.close();
  });

  // ---------------------------------------------------------------------------
  // 2. AUTHORIZATION BOUNDARY & UNEXPECTED ACTIONS
  // ---------------------------------------------------------------------------

  it("rejects battle actions sent before authenticating via ROOM_JOIN", async () => {
    const ws = new WebSocket(wsUrl);
    await waitForMessage(ws, (m) => m.type === "CONNECTION_ACCEPTED");

    // Client attempts to send action without ROOM_JOIN
    ws.send(
      JSON.stringify({
        protocol: "v1",
        type: "BATTLE_ACTION",
        roomId: "room_unauth",
        turnId: 1,
        actionId: crypto.randomUUID(),
        petInstanceId: "pet_rogue",
        skillId: "basic_strike",
        targetId: "pet_victim",
      })
    );

    const errorMsg = await waitForMessage(ws, (m) => m.type === "ERROR");
    expect(errorMsg.data.code).toBe(ErrorCode.UNAUTHORIZED);
    ws.close();
  });

  // ---------------------------------------------------------------------------
  // 3. TRANSPORT ATTACK SURFACE: OVERSIZED PAYLOADS & FLOOD RATE LIMITING
  // ---------------------------------------------------------------------------

  it("closes connection and rejects payloads exceeding maxPayloadBytes (64KB)", async () => {
    const ws = new WebSocket(wsUrl);
    await waitForMessage(ws, (m) => m.type === "CONNECTION_ACCEPTED");

    // Generate 70KB oversized payload (> 64KB config limit)
    const largeGarbage = "A".repeat(70 * 1024);
    const oversizedPayload = JSON.stringify({
      protocol: "v1",
      type: "PING",
      garbage: largeGarbage,
    });

    let closed = false;
    ws.on("close", (code) => {
      closed = true;
      expect([1009, 1006]).toContain(code);
    });

    ws.send(oversizedPayload);

    // Wait briefly for server close enforcement
    await new Promise((r) => setTimeout(r, 300));
    expect(closed || ws.readyState !== WebSocket.OPEN).toBe(true);
  });

  it("enforces rate limits against message flooding", async () => {
    const ws = new WebSocket(wsUrl);
    await waitForMessage(ws, (m) => m.type === "CONNECTION_ACCEPTED");

    let rateLimitHit = false;
    ws.on("message", (data) => {
      try {
        const msg = JSON.parse(data.toString());
        if (msg.type === "ERROR" && msg.data.code === ErrorCode.RATE_LIMIT_EXCEEDED) {
          rateLimitHit = true;
        }
      } catch {
        // ignore
      }
    });

    // Send 130 messages in burst (> 120 per minute limit)
    for (let i = 0; i < 130; i++) {
      ws.send(JSON.stringify({ protocol: "v1", type: "PING" }));
    }

    await new Promise((r) => setTimeout(r, 400));
    expect(rateLimitHit).toBe(true);
    ws.close();
  });

  // ---------------------------------------------------------------------------
  // 4. COMBAT INTEGRITY: IDEMPOTENT DEDUPLICATION & ZERO DOUBLE DAMAGE
  // ---------------------------------------------------------------------------

  it("guarantees action idempotency: duplicate action IDs return cached result without double execution", async () => {
    const ws = new WebSocket(wsUrl);
    await waitForMessage(ws, (m) => m.type === "CONNECTION_ACCEPTED");

    const roomId = "room_boss_idempotent_test";
    const ticket = defaultTicketValidator.generateTicket({
      ticketId: "t_idempotent",
      playerId: "p_idempotent",
      roomId,
      expiresAt: Date.now() + 60000,
    });

    ws.send(JSON.stringify({ protocol: "v1", type: "ROOM_JOIN", ticket, roomId }));
    await waitForMessage(ws, (m) => m.type === "ROOM_JOINED");

    ws.send(JSON.stringify({ protocol: "v1", type: "ROOM_READY", roomId, ready: true }));
    await waitForMessage(ws, (m) => m.type === "ROOM_MEMBER_READY");

    const fixedActionId = "77777777-7777-4777-8777-777777777777";

    // 1st submission
    ws.send(
      JSON.stringify({
        protocol: "v1",
        type: "BATTLE_ACTION",
        roomId,
        turnId: 1,
        actionId: fixedActionId,
        petInstanceId: "pet_1",
        skillId: "skill_fire_strike",
        targetId: "boss_target",
      })
    );
    const event1 = await waitForMessage(ws, (m) => m.type === "BATTLE_EVENT");
    expect(event1.data.actionId).toBe(fixedActionId);

    // 2nd identical submission (Network retry / double click)
    ws.send(
      JSON.stringify({
        protocol: "v1",
        type: "BATTLE_ACTION",
        roomId,
        turnId: 1,
        actionId: fixedActionId,
        petInstanceId: "pet_1",
        skillId: "skill_fire_strike",
        targetId: "boss_target",
      })
    );
    const event2 = await waitForMessage(ws, (m) => m.type === "BATTLE_EVENT");

    // Sequence number and cached result match exactly; no double damage!
    expect(event2.data.actionId).toBe(fixedActionId);
    expect(event2.data.sequenceNumber).toBe(event1.data.sequenceNumber);

    ws.close();
  });

  // ---------------------------------------------------------------------------
  // 5. OPERATIONAL DRAINING
  // ---------------------------------------------------------------------------

  it("rejects new room joins when server is in draining state", async () => {
    server.connectionManager.setDraining(true);

    const ws = new WebSocket(wsUrl);
    await waitForMessage(ws, (m) => m.type === "CONNECTION_ACCEPTED");

    const ticket = defaultTicketValidator.generateTicket({
      ticketId: "t_drain",
      playerId: "p_drain_tester",
      roomId: "room_drain",
      expiresAt: Date.now() + 60000,
    });

    ws.send(JSON.stringify({ protocol: "v1", type: "ROOM_JOIN", ticket, roomId: "room_drain" }));

    const errorMsg = await waitForMessage(ws, (m) => m.type === "ERROR");
    expect(errorMsg.data.code).toBe(ErrorCode.SERVER_DRAINING);

    // Reset draining state
    server.connectionManager.setDraining(false);
    ws.close();
  });
});
