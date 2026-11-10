import { logger } from "../logger.js";
import { config } from "../config/index.js";
import type { WakeManagerConfig, WakeResponse, WakeStatus } from "./types.js";

interface ClientWakeSession {
  firstAttemptAt: number;
  lastAttemptAt: number;
  attemptsCount: number;
}

export class WakeManager {
  private config: WakeManagerConfig;
  private clientSessions = new Map<string, ClientWakeSession>();
  private clientRateLimits = new Map<string, number[]>();

  constructor(customConfig?: Partial<WakeManagerConfig>) {
    this.config = {
      mode: config.realtimeMode,
      targetServiceUrl: config.targetServiceUrl,
      timezone: config.appTimezone,
      wakeLeadSeconds: config.worldBossWakeLeadSeconds,
      keepaliveIntervalSeconds: config.worldBossKeepaliveIntervalSeconds,
      gracePeriodSeconds: config.worldBossGracePeriodSeconds,
      readinessTimeoutMs: config.wakeReadinessTimeoutMs,
      maxRetrySeconds: config.wakeMaxRetrySeconds,
      maxWakeRequestsPerMinute: config.maxWakeRequestsPerMinute,
      ...customConfig,
    };

    // Clean up expired client sessions every 5 minutes
    setInterval(() => {
      const now = Date.now();
      const expiry = this.config.maxRetrySeconds * 1000 * 2;
      for (const [id, session] of this.clientSessions.entries()) {
        if (now - session.lastAttemptAt > expiry) {
          this.clientSessions.delete(id);
        }
      }
      for (const [id, timestamps] of this.clientRateLimits.entries()) {
        const fresh = timestamps.filter((t) => now - t < 60000);
        if (fresh.length === 0) {
          this.clientRateLimits.delete(id);
        } else {
          this.clientRateLimits.set(id, fresh);
        }
      }
    }, 5 * 60 * 1000).unref();
  }

  /**
   * Probes the health endpoint of the realtime target service.
   * Can be injected or stubbed for unit/integration tests.
   */
  public async probeHealth(url = this.config.targetServiceUrl): Promise<boolean> {
    try {
      const controller = new AbortController();
      const timeout = setTimeout(() => controller.abort(), this.config.readinessTimeoutMs);

      const targetUrl = url.endsWith("/health") ? url : `${url.replace(/\/+$/, "")}/health`;
      try {
        const response = await fetch(targetUrl, {
          method: "GET",
          signal: controller.signal,
        });
        return response.ok;
      } finally {
        clearTimeout(timeout);
      }
    } catch (err) {
      logger.debug({ err, url }, "Health probe failed or timed out (service likely sleeping)");
      return false;
    }
  }

  /**
   * Check rate limit for a client identifier (e.g. IP or playerId).
   */
  private checkRateLimit(clientId: string): boolean {
    const now = Date.now();
    const timestamps = this.clientRateLimits.get(clientId) || [];
    const oneMinuteAgo = now - 60000;
    const recent = timestamps.filter((t) => t > oneMinuteAgo);

    if (recent.length >= this.config.maxWakeRequestsPerMinute) {
      return false;
    }

    recent.push(now);
    this.clientRateLimits.set(clientId, recent);
    return true;
  }

  /**
   * Compute bounded exponential backoff with jitter in seconds.
   */
  public calculateRetryDelay(attemptsCount: number): number {
    // 2s, 3s, 5s, 8s, capped at 10s
    const baseDelays = [2, 3, 5, 8];
    const delay = attemptsCount < baseDelays.length ? baseDelays[attemptsCount] : 10;
    // Add small random jitter (0 to 1 second)
    const jitter = Math.random() * 0.5;
    return Math.round((delay + jitter) * 10) / 10;
  }

  /**
   * Main wake-up request handler invoked by client or control plane.
   */
  public async handleWakeRequest(clientId = "anonymous"): Promise<WakeResponse> {
    const now = Date.now();

    // 1. Check rate limit
    if (!this.checkRateLimit(clientId)) {
      logger.warn({ clientId }, "Wake request rate limit exceeded");
      return {
        status: "RATE_LIMITED",
        retryAfterSeconds: 15,
        message: "Too many wake requests. Please wait before retrying.",
        timestamp: new Date().toISOString(),
      };
    }

    // 2. Track client retry session
    let session = this.clientSessions.get(clientId);
    if (!session || now - session.lastAttemptAt > this.config.maxRetrySeconds * 1000) {
      session = {
        firstAttemptAt: now,
        lastAttemptAt: now,
        attemptsCount: 0,
      };
      this.clientSessions.set(clientId, session);
    } else {
      session.lastAttemptAt = now;
      session.attemptsCount += 1;
    }

    // 3. Check if max retry timeout exceeded (e.g. 120s)
    const totalElapsedSeconds = Math.floor((now - session.firstAttemptAt) / 1000);
    if (totalElapsedSeconds > this.config.maxRetrySeconds) {
      logger.error({ clientId, totalElapsedSeconds }, "Wake-up timeout exceeded: service unavailable");
      return {
        status: "UNAVAILABLE",
        retryAfterSeconds: 30,
        message: "Realtime service is currently unreachable. Please try again later.",
        timestamp: new Date().toISOString(),
      };
    }

    // 4. Probe target service
    const isReady = await this.probeHealth();
    if (isReady) {
      // Clear session upon success
      this.clientSessions.delete(clientId);
      logger.info({ clientId, totalElapsedSeconds }, "Realtime service is READY");
      return {
        status: "READY",
        serviceUrl: this.config.targetServiceUrl,
        timestamp: new Date().toISOString(),
      };
    }

    // 5. If not ready, return WAKING_UP with bounded backoff advice
    const retryAfter = this.calculateRetryDelay(session.attemptsCount);
    logger.info(
      { clientId, attempts: session.attemptsCount, elapsedSec: totalElapsedSeconds, retryAfter },
      "Realtime service is WAKING_UP"
    );

    return {
      status: "WAKING_UP",
      retryAfterSeconds: retryAfter,
      message: "Realtime server is spinning up. Retrying automatically...",
      timestamp: new Date().toISOString(),
    };
  }

  /**
   * Manual admin wake trigger.
   */
  public async adminWake(): Promise<{ success: boolean; status: WakeStatus; coldStartDurationMs?: number }> {
    const startTime = Date.now();
    logger.info("Admin manual wake trigger initiated");

    const isReady = await this.probeHealth();
    const duration = Date.now() - startTime;

    return {
      success: isReady,
      status: isReady ? "READY" : "WAKING_UP",
      coldStartDurationMs: duration,
    };
  }

  public getConfig(): WakeManagerConfig {
    return { ...this.config };
  }
}

export const defaultWakeManager = new WakeManager();
