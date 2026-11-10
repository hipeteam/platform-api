export type RealtimeOperatingMode = "AUTO" | "ON_DEMAND" | "ALWAYS_ON" | "MANUAL";

export type WakeStatus = "READY" | "WAKING_UP" | "UNKNOWN" | "UNAVAILABLE" | "RATE_LIMITED";

export interface EventSchedule {
  id: string;
  name: string;
  eventType: "WORLD_BOSS" | "SPECIAL_EVENT";
  startsAt: string; // ISO 8601 string
  endsAt: string;   // ISO 8601 string
  timezone: string; // e.g. "Asia/Ho_Chi_Minh"
  enabled: boolean;
}

export interface SchedulerRunRecord {
  runId: string;
  scheduleId?: string;
  triggeredAt: string;
  status: "SUCCESS" | "FAILED" | "SKIPPED_DUPLICATE" | "OFF_SCHEDULE";
  details?: Record<string, unknown>;
}

export interface WakeResponse {
  status: WakeStatus;
  retryAfterSeconds?: number;
  message?: string;
  serviceUrl?: string;
  timestamp: string;
}

export interface WakeManagerConfig {
  mode: RealtimeOperatingMode;
  targetServiceUrl: string;
  timezone: string;
  wakeLeadSeconds: number;      // default: 300s (5 mins)
  keepaliveIntervalSeconds: number; // default: 600s (10 mins)
  gracePeriodSeconds: number;   // default: 300s (5 mins after event ends)
  readinessTimeoutMs: number;   // default: 5000ms
  maxRetrySeconds: number;      // default: 120s
  maxWakeRequestsPerMinute: number; // rate limit per IP/client
}
