import dotenv from "dotenv";
dotenv.config();

export interface ServerConfig {
  port: number;
  host: string;
  nodeEnv: string;
  logLevel: string;
  protocolVersion: string;
  maxPayloadBytes: number;
  maxMessagesPerMinute: number;
  heartbeatIntervalMs: number;
  heartbeatTimeoutMs: number;
  ticketSecret: string;
  factionSurvivalTicketSecret: string;
  schedulerSecret: string;
  adminApiKey: string;
  version: string;

  // Wake & Scheduler Configuration
  realtimeMode: "AUTO" | "ON_DEMAND" | "ALWAYS_ON" | "MANUAL";
  appTimezone: string;
  targetServiceUrl: string;
  worldBossWakeLeadSeconds: number;
  worldBossKeepaliveIntervalSeconds: number;
  worldBossGracePeriodSeconds: number;
  wakeReadinessTimeoutMs: number;
  wakeMaxRetrySeconds: number;
  maxWakeRequestsPerMinute: number;
}

const nodeEnv = process.env.NODE_ENV || "development";
const realtimeModeValue = process.env.REALTIME_MODE || "AUTO";

function readSecret(name: string, developmentValue: string): string {
  const value = process.env[name];
  if (
    nodeEnv === "production" &&
    (!value || value.length < 32 || value.toLowerCase().includes("placeholder"))
  ) {
    throw new Error(`${name} must be a non-placeholder value of at least 32 characters in production`);
  }
  return value || developmentValue;
}

if (!["AUTO", "ON_DEMAND", "ALWAYS_ON", "MANUAL"].includes(realtimeModeValue)) {
  throw new Error("REALTIME_MODE must be AUTO, ON_DEMAND, ALWAYS_ON, or MANUAL");
}

export const config: ServerConfig = {
  port: parseInt(process.env.PORT || "3001", 10),
  host: process.env.HOST || "0.0.0.0",
  nodeEnv,
  logLevel: process.env.LOG_LEVEL || "info",
  protocolVersion: process.env.PROTOCOL_VERSION || "v1",
  maxPayloadBytes: parseInt(process.env.MAX_PAYLOAD_BYTES || "65536", 10), // 64KB
  maxMessagesPerMinute: parseInt(process.env.MAX_MESSAGES_PER_MINUTE || "120", 10),
  heartbeatIntervalMs: parseInt(process.env.HEARTBEAT_INTERVAL_MS || "30000", 10), // 30s
  heartbeatTimeoutMs: parseInt(process.env.HEARTBEAT_TIMEOUT_MS || "60000", 10), // 60s
  ticketSecret: readSecret("TICKET_SECRET", "dev_local_ticket_secret_placeholder_32chars"),
  factionSurvivalTicketSecret: readSecret(
    "FACTION_SURVIVAL_TICKET_SECRET",
    "dev_fs_placeholder_32chars_secret!"
  ),
  schedulerSecret: readSecret("SCHEDULER_SECRET", "dev_local_scheduler_secret_placeholder"),
  adminApiKey: readSecret("ADMIN_API_KEY", "dev_local_admin_key_placeholder"),
  version: "0.1.0",

  // Wake & Scheduler Configuration
  realtimeMode: realtimeModeValue as ServerConfig["realtimeMode"],
  appTimezone: process.env.APP_TIMEZONE || "Asia/Ho_Chi_Minh",
  targetServiceUrl: process.env.RENDER_REALTIME_URL || "http://127.0.0.1:3001",
  worldBossWakeLeadSeconds: parseInt(process.env.WORLD_BOSS_WAKE_LEAD_SECONDS || "300", 10), // 5 min lead
  worldBossKeepaliveIntervalSeconds: parseInt(process.env.WORLD_BOSS_KEEPALIVE_INTERVAL_SECONDS || "600", 10), // 10 min
  worldBossGracePeriodSeconds: parseInt(process.env.WORLD_BOSS_GRACE_PERIOD_SECONDS || "300", 10), // 5 min grace
  wakeReadinessTimeoutMs: parseInt(process.env.WAKE_READINESS_TIMEOUT_MS || "5000", 10), // 5s probe timeout
  wakeMaxRetrySeconds: parseInt(process.env.WAKE_MAX_RETRY_SECONDS || "120", 10), // 120s max retry
  maxWakeRequestsPerMinute: parseInt(process.env.MAX_WAKE_REQUESTS_PER_MINUTE || "30", 10),
};
