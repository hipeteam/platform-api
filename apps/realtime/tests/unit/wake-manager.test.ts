import { describe, it, expect, vi } from "vitest";
import { WakeManager } from "../../src/scheduler/wake-manager.js";

describe("WakeManager Unit Tests", () => {
  it("returns READY when target health probe succeeds", async () => {
    const manager = new WakeManager({
      maxRetrySeconds: 120,
      maxWakeRequestsPerMinute: 60,
    });

    // Mock probeHealth to succeed
    vi.spyOn(manager, "probeHealth").mockResolvedValue(true);

    const res = await manager.handleWakeRequest("test_client_1");
    expect(res.status).toBe("READY");
    expect(res.serviceUrl).toBeDefined();
  });

  it("returns WAKING_UP with bounded retry delay when health probe fails (sleeping service)", async () => {
    const manager = new WakeManager({
      maxRetrySeconds: 120,
      maxWakeRequestsPerMinute: 60,
    });

    vi.spyOn(manager, "probeHealth").mockResolvedValue(false);

    const res = await manager.handleWakeRequest("test_client_2");
    expect(res.status).toBe("WAKING_UP");
    expect(res.retryAfterSeconds).toBeGreaterThanOrEqual(2);
    expect(res.retryAfterSeconds).toBeLessThanOrEqual(4);
  });

  it("calculates exponential retry delay with cap at 10 seconds", () => {
    const manager = new WakeManager();

    const d0 = manager.calculateRetryDelay(0); // ~2s
    const d1 = manager.calculateRetryDelay(1); // ~3s
    const d2 = manager.calculateRetryDelay(2); // ~5s
    const d3 = manager.calculateRetryDelay(3); // ~8s
    const d10 = manager.calculateRetryDelay(10); // capped ~10s

    expect(d0).toBeGreaterThanOrEqual(2);
    expect(d1).toBeGreaterThanOrEqual(3);
    expect(d2).toBeGreaterThanOrEqual(5);
    expect(d10).toBeLessThanOrEqual(11);
  });

  it("returns UNAVAILABLE if client has retried beyond maxRetrySeconds", async () => {
    const manager = new WakeManager({
      maxRetrySeconds: 2, // 2 seconds max for quick test
    });

    vi.spyOn(manager, "probeHealth").mockResolvedValue(false);

    // First attempt
    await manager.handleWakeRequest("test_client_3");

    // Advance time beyond maxRetrySeconds
    const session = (manager as any).clientSessions.get("test_client_3");
    if (session) {
      session.firstAttemptAt = Date.now() - 5000; // 5s ago
    }

    const res = await manager.handleWakeRequest("test_client_3");
    expect(res.status).toBe("UNAVAILABLE");
  });

  it("returns RATE_LIMITED when client exceeds maximum wake requests per minute", async () => {
    const manager = new WakeManager({
      maxWakeRequestsPerMinute: 3,
    });

    vi.spyOn(manager, "probeHealth").mockResolvedValue(true);

    await manager.handleWakeRequest("test_client_4");
    await manager.handleWakeRequest("test_client_4");
    await manager.handleWakeRequest("test_client_4");

    const rateLimitedRes = await manager.handleWakeRequest("test_client_4");
    expect(rateLimitedRes.status).toBe("RATE_LIMITED");
    expect(rateLimitedRes.retryAfterSeconds).toBeDefined();
  });

  it("adminWake triggers probe and returns duration", async () => {
    const manager = new WakeManager();
    vi.spyOn(manager, "probeHealth").mockResolvedValue(true);

    const res = await manager.adminWake();
    expect(res.success).toBe(true);
    expect(res.status).toBe("READY");
    expect(typeof res.coldStartDurationMs).toBe("number");
  });
});
