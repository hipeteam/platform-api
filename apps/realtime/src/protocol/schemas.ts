import { z } from "zod";
import { ErrorCode } from "./errors.js";

export const PROTOCOL_VERSION = "v1";

// ---------------------------------------------------------------------------
// Base Envelope Schemas
// ---------------------------------------------------------------------------

export const BaseInboundMessageSchema = z.object({
  protocol: z.literal(PROTOCOL_VERSION).default(PROTOCOL_VERSION),
  type: z.string(),
});

// ---------------------------------------------------------------------------
// Inbound Messages (Client -> Server)
// ---------------------------------------------------------------------------

export const PingMessageSchema = z.object({
  protocol: z.literal(PROTOCOL_VERSION).default(PROTOCOL_VERSION),
  type: z.literal("PING"),
  timestamp: z.number().int().positive().optional(),
});

export const RoomJoinMessageSchema = z.object({
  protocol: z.literal(PROTOCOL_VERSION).default(PROTOCOL_VERSION),
  type: z.literal("ROOM_JOIN"),
  ticket: z.string().min(1, "Connection ticket is required"),
  roomId: z.string().min(1, "Room ID is required"),
  lastSeenSequenceNumber: z.number().int().nonnegative().optional(),
});

export const RoomLeaveMessageSchema = z.object({
  protocol: z.literal(PROTOCOL_VERSION).default(PROTOCOL_VERSION),
  type: z.literal("ROOM_LEAVE"),
  roomId: z.string().min(1),
});

export const RoomReadyMessageSchema = z.object({
  protocol: z.literal(PROTOCOL_VERSION).default(PROTOCOL_VERSION),
  type: z.literal("ROOM_READY"),
  roomId: z.string().min(1),
  ready: z.boolean(),
});

export const BattleActionMessageSchema = z.object({
  protocol: z.literal(PROTOCOL_VERSION).default(PROTOCOL_VERSION),
  type: z.literal("BATTLE_ACTION"),
  roomId: z.string().min(1),
  turnId: z.number().int().positive(),
  actionId: z.string().uuid("actionId must be a valid UUID"),
  petInstanceId: z.string().min(1),
  skillId: z.string().min(1),
  targetId: z.string().min(1),
});

export const RequestSnapshotMessageSchema = z.object({
  protocol: z.literal(PROTOCOL_VERSION).default(PROTOCOL_VERSION),
  type: z.literal("REQUEST_SNAPSHOT"),
  roomId: z.string().min(1),
});

export const QueueJoinMessageSchema = z.object({
  protocol: z.literal(PROTOCOL_VERSION).default(PROTOCOL_VERSION),
  type: z.literal("QUEUE_JOIN"),
  playerId: z.string().min(1),
  guestId: z.string().min(1).max(80).optional(),
  rating: z.number().int().nonnegative().optional(),
  pet: z.any().optional(),
});

export const QueueLeaveMessageSchema = z.object({
  protocol: z.literal(PROTOCOL_VERSION).default(PROTOCOL_VERSION),
  type: z.literal("QUEUE_LEAVE"),
  playerId: z.string().min(1),
});

export const InboundMessageSchema = z.discriminatedUnion("type", [
  PingMessageSchema,
  RoomJoinMessageSchema,
  RoomLeaveMessageSchema,
  RoomReadyMessageSchema,
  BattleActionMessageSchema,
  RequestSnapshotMessageSchema,
  QueueJoinMessageSchema,
  QueueLeaveMessageSchema,
]);

export type InboundMessage = z.infer<typeof InboundMessageSchema>;
export type PingMessage = z.infer<typeof PingMessageSchema>;
export type RoomJoinMessage = z.infer<typeof RoomJoinMessageSchema>;
export type RoomLeaveMessage = z.infer<typeof RoomLeaveMessageSchema>;
export type RoomReadyMessage = z.infer<typeof RoomReadyMessageSchema>;
export type BattleActionMessage = z.infer<typeof BattleActionMessageSchema>;
export type RequestSnapshotMessage = z.infer<typeof RequestSnapshotMessageSchema>;
export type QueueJoinMessage = z.infer<typeof QueueJoinMessageSchema>;
export type QueueLeaveMessage = z.infer<typeof QueueLeaveMessageSchema>;

// ---------------------------------------------------------------------------
// Outbound Messages (Server -> Client)
// ---------------------------------------------------------------------------

export interface ServerEnvelope<T = unknown> {
  protocol: typeof PROTOCOL_VERSION;
  type: string;
  sequenceNumber?: number;
  timestamp: string;
  data: T;
}

export function createServerMessage<T>(
  type: string,
  data: T,
  sequenceNumber?: number
): ServerEnvelope<T> {
  return {
    protocol: PROTOCOL_VERSION,
    type,
    ...(sequenceNumber !== undefined ? { sequenceNumber } : {}),
    timestamp: new Date().toISOString(),
    data,
  };
}

export function createErrorMessage(
  code: ErrorCode,
  message: string,
  details?: Record<string, unknown>
): ServerEnvelope<{ code: ErrorCode; message: string; details?: Record<string, unknown> }> {
  return createServerMessage("ERROR", { code, message, details });
}

export function createPongMessage(timestamp?: number): ServerEnvelope<{ clientTimestamp?: number }> {
  return createServerMessage("PONG", { ...(timestamp ? { clientTimestamp: timestamp } : {}) });
}

export * from "./faction-survival-schemas.js";
