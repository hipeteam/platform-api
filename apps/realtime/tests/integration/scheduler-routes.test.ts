import { describe, it, expect, beforeAll, afterAll } from "vitest";
import { buildServer, ServerInstance } from "../../src/server.js";
import { config } from "../../src/config/index.js";

describe("Scheduler & Wake Routes Integration Tests", () => {
  let server: ServerInstance;

  beforeAll(async () => {
    config.port = 0;
    server = buildServer();
    await server.start();
  });

  afterAll(async () => {
    await server.stop();
  });

  // -------------------------------------------------------------------------
  // POST /api/scheduler/event-wake
  // -------------------------------------------------------------------------

  it("POST /api/scheduler/event-wake rejects request without scheduler secret (401)", async () => {
    const res = await server.app.inject({
      method: "POST",
      url: "/api/scheduler/event-wake",
    });
    expect(res.statusCode).toBe(401);
  });

  it("POST /api/scheduler/event-wake succeeds with valid Bearer secret (200)", async () => {
    const res = await server.app.inject({
      method: "POST",
      url: "/api/scheduler/event-wake",
      headers: {
        authorization: `Bearer ${config.schedulerSecret}`,
      },
    });
    expect(res.statusCode).toBe(200);
    const body = JSON.parse(res.body);
    expect(body.success).toBe(true);
    expect(body.result.runId).toBeDefined();
  });

  // -------------------------------------------------------------------------
  // POST /api/admin/wake
  // -------------------------------------------------------------------------

  it("POST /api/admin/wake rejects request without admin key (401)", async () => {
    const res = await server.app.inject({
      method: "POST",
      url: "/api/admin/wake",
    });
    expect(res.statusCode).toBe(401);
  });

  it("POST /api/admin/wake triggers manual wake with valid admin key (200)", async () => {
    const res = await server.app.inject({
      method: "POST",
      url: "/api/admin/wake",
      headers: {
        "x-admin-key": config.adminApiKey,
      },
    });
    expect(res.statusCode).toBe(200);
    const body = JSON.parse(res.body);
    expect(body.status).toBeDefined();
    expect(typeof body.coldStartDurationMs).toBe("number");
  });

  // -------------------------------------------------------------------------
  // POST /api/realtime/wake
  // -------------------------------------------------------------------------

  it("POST /api/realtime/wake responds to client wake request", async () => {
    const res = await server.app.inject({
      method: "POST",
      url: "/api/realtime/wake",
      headers: {
        "x-player-id": "player_integration_test",
      },
    });
    expect([200, 202]).toContain(res.statusCode);
    const body = JSON.parse(res.body);
    expect(["READY", "WAKING_UP"]).toContain(body.status);
  });

  // -------------------------------------------------------------------------
  // GET /api/scheduler/status
  // -------------------------------------------------------------------------

  it("GET /api/scheduler/status returns active mode, timezone, and event list", async () => {
    const res = await server.app.inject({
      method: "GET",
      url: "/api/scheduler/status",
    });
    expect(res.statusCode).toBe(200);
    const body = JSON.parse(res.body);
    expect(body.mode).toBe("AUTO");
    expect(body.timezone).toBe("Asia/Ho_Chi_Minh");
    expect(Array.isArray(body.schedules)).toBe(true);
    expect(Array.isArray(body.recentRuns)).toBe(true);
  });
});
