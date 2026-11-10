import { describe, it, expect, beforeAll, afterAll } from "vitest";
import { WebSocket } from "ws";
import { buildServer, ServerInstance } from "../../src/server.js";
import { defaultTicketValidator } from "../../src/websocket/ticket-validator.js";
import { config } from "../../src/config/index.js";
import { ErrorCode } from "../../src/protocol/errors.js";

describe("Realtime Server Foundation Integration Tests", () => {
  let server: ServerInstance;
  let serverAddress: string;
  let wsUrl: string;

  beforeAll(async () => {
    // Override port to 0 for random free port in tests
    config.port = 0;
    server = buildServer();
    serverAddress = await server.start();
    // Fastify returns http://127.0.0.1:<port>
    const port = server.app.server.address();
    const portNum = typeof port === "object" && port ? port.port : 3001;
    wsUrl = `ws://127.0.0.1:${portNum}/ws`;
  });

  afterAll(async () => {
    await server.stop();
  });

  // -------------------------------------------------------------------------
  // HTTP Endpoints
  // -------------------------------------------------------------------------

  it("GET /health returns 200 and ok status", async () => {
    const res = await server.app.inject({
      method: "GET",
      url: "/health",
    });
    expect(res.statusCode).toBe(200);
    const body = JSON.parse(res.body);
    expect(body.status).toBe("ok");
    expect(body.service).toBe("realtime");
  });

  it("GET /ready returns 200 when active", async () => {
    const res = await server.app.inject({
      method: "GET",
      url: "/ready",
    });
    expect(res.statusCode).toBe(200);
    const body = JSON.parse(res.body);
    expect(body.ready).toBe(true);
    expect(body.status).toBe("ready");
  });

  it("GET /ready returns 503 when draining", async () => {
    server.connectionManager.setDraining(true);
    const res = await server.app.inject({
      method: "GET",
      url: "/ready",
    });
    expect(res.statusCode).toBe(503);
    const body = JSON.parse(res.body);
    expect(body.ready).toBe(false);
    expect(body.status).toBe("draining");
    server.connectionManager.setDraining(false); // Reset
  });

  it("GET /version returns current version and protocol", async () => {
    const res = await server.app.inject({
      method: "GET",
      url: "/version",
    });
    expect(res.statusCode).toBe(200);
    const body = JSON.parse(res.body);
    expect(body.version).toBe(config.version);
    expect(body.protocolVersion).toBe("v1");
  });

  it("GET /metrics rejects request without admin key", async () => {
    const res = await server.app.inject({
      method: "GET",
      url: "/metrics",
    });
    expect(res.statusCode).toBe(401);
  });

  it("GET /metrics succeeds with valid admin key", async () => {
    const res = await server.app.inject({
      method: "GET",
      url: "/metrics",
      headers: {
        "x-admin-key": config.adminApiKey,
      },
    });
    expect(res.statusCode).toBe(200);
    const body = JSON.parse(res.body);
    expect(typeof body.uptimeSeconds).toBe("number");
    expect(typeof body.memory.heapUsedMb).toBe("number");
  });

  // -------------------------------------------------------------------------
  // WebSocket Lifecycle & Protocol
  // -------------------------------------------------------------------------

  function waitForMessage(ws: WebSocket): Promise<any> {
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error("Timeout waiting for WS message")), 3000);
      ws.once("message", (data) => {
        clearTimeout(timer);
        resolve(JSON.parse(data.toString()));
      });
    });
  }

  it("receives CONNECTION_ACCEPTED upon connection handshake", async () => {
    const ws = new WebSocket(wsUrl);

    const greeting = await waitForMessage(ws);
    expect(greeting.type).toBe("CONNECTION_ACCEPTED");
    expect(greeting.data.protocol).toBe("v1");
    expect(greeting.data.connectionId).toBeDefined();

    ws.close();
  });

  it("handles PING and responds with PONG", async () => {
    const ws = new WebSocket(wsUrl);
    await waitForMessage(ws); // consume CONNECTION_ACCEPTED

    ws.send(JSON.stringify({ protocol: "v1", type: "PING", timestamp: 998877 }));

    const pong = await waitForMessage(ws);
    expect(pong.type).toBe("PONG");
    expect(pong.data.clientTimestamp).toBe(998877);

    ws.close();
  });

  it("authenticates and joins room using a valid ticket", async () => {
    const ws = new WebSocket(wsUrl);
    await waitForMessage(ws); // consume greeting

    const validTicket = defaultTicketValidator.generateTicket({
      ticketId: "t_integration_1",
      playerId: "player_alpha",
      roomId: "room_boss_omega",
      expiresAt: Date.now() + 60000,
    });

    ws.send(
      JSON.stringify({
        protocol: "v1",
        type: "ROOM_JOIN",
        ticket: validTicket,
        roomId: "room_boss_omega",
      })
    );

    const response = await waitForMessage(ws);
    expect(response.type).toBe("ROOM_JOINED");
    expect(response.data.roomId).toBe("room_boss_omega");
    expect(response.data.playerId).toBe("player_alpha");

    ws.close();
  });

  it("rejects invalid ticket with ERROR message", async () => {
    const ws = new WebSocket(wsUrl);
    await waitForMessage(ws); // consume greeting

    ws.send(
      JSON.stringify({
        protocol: "v1",
        type: "ROOM_JOIN",
        ticket: "fake.invalid.signature",
        roomId: "room_test",
      })
    );

    const error = await waitForMessage(ws);
    expect(error.type).toBe("ERROR");
    expect(error.data.code).toBe(ErrorCode.TICKET_INVALID);

    ws.close();
  });

  it("rejects malformed non-JSON payload with INVALID_MESSAGE_FORMAT", async () => {
    const ws = new WebSocket(wsUrl);
    await waitForMessage(ws); // consume greeting

    ws.send("NOT_JSON_AT_ALL");

    const error = await waitForMessage(ws);
    expect(error.type).toBe("ERROR");
    expect(error.data.code).toBe(ErrorCode.INVALID_MESSAGE_FORMAT);

    ws.close();
  });

  it("blocks unauthenticated commands until ROOM_JOIN is completed", async () => {
    const ws = new WebSocket(wsUrl);
    await waitForMessage(ws); // consume greeting

    ws.send(
      JSON.stringify({
        protocol: "v1",
        type: "REQUEST_SNAPSHOT",
        roomId: "room_boss_omega",
      })
    );

    const error = await waitForMessage(ws);
    expect(error.type).toBe("ERROR");
    expect(error.data.code).toBe(ErrorCode.UNAUTHORIZED);

    ws.close();
  });
});
