import { z } from "zod";

export const FS_PROTOCOL_VERSION = "v1";

// ---------------------------------------------------------------------------
// Enums and Basic Domain Types
// ---------------------------------------------------------------------------

export const FactionSchema = z.enum(["BLUE", "RED", "ZOMBIE"]);
export type Faction = z.infer<typeof FactionSchema>;

export const HumanClassSchema = z.enum(["WARRIOR", "RANGER", "TANK"]);
export type HumanClass = z.infer<typeof HumanClassSchema>;

export const CharacterClassSchema = z.enum(["WARRIOR", "RANGER", "TANK", "ZOMBIE"]);
export type CharacterClass = z.infer<typeof CharacterClassSchema>;

export const PreferredRoleSchema = z.enum(["BLUE", "RED", "VOLUNTEER_ZOMBIE", "AUTO"]);
export type PreferredRole = z.infer<typeof PreferredRoleSchema>;

export const FlagStateSchema = z.enum(["AT_BASE", "CARRIED", "DROPPED"]);
export type FlagState = z.infer<typeof FlagStateSchema>;

export const StructureTypeSchema = z.enum(["GATE", "WALL", "DEFENSIVE_TURRET"]);
export type StructureType = z.infer<typeof StructureTypeSchema>;

export const ActionTypeSchema = z.enum([
  // Melee & Class Skills
  "LIGHT_ATTACK",
  "HEAVY_STRIKE",
  "WHIRLWIND",
  "CHARGE",
  "RANGED_SHOT",
  "MULTI_SHOT",
  "SHIELD_BLOCK",
  "USE_SKILL",
  // Zombie Abilities
  "ZOMBIE_CLAW",
  "ZOMBIE_POUNCE",
  "SCENT_PULSE",
  "CONSUME_BIOMASS",
  // Human Utility & Siege
  "REPAIR_STRUCTURE",
  "PLACE_TRAP",
  "USE_POTION",
  "USE_ANTIDOTE",
  "INTERACT_FLAG",
]);
export type ActionType = z.infer<typeof ActionTypeSchema>;

export const MatchEventTypeSchema = z.enum([
  "PLAYER_JOINED",
  "PLAYER_DISCONNECTED",
  "PLAYER_RECONNECTED",
  "PLAYER_REMOVED",
  "ROLE_ASSIGNED",
  "MATCH_START",
  "PLAYER_DAMAGE",
  "PLAYER_DOWNED",
  "PLAYER_ELIMINATED",
  "PLAYER_RESCUED",
  "PLAYER_CONVERTED",
  "FACTION_CONVERSION",
  "SKILL_USED",
  "STRUCTURE_DAMAGED",
  "STRUCTURE_BREACHED",
  "FLAG_STOLEN",
  "FLAG_DROPPED",
  "FLAG_RETURNED",
  "FLAG_CAPTURED",
  "OVERTIME_TRIGGERED",
  "MATCH_CONCLUDED",
]);
export type MatchEventType = z.infer<typeof MatchEventTypeSchema>;

// ---------------------------------------------------------------------------
// Client -> Server Inbound Message Schemas
// ---------------------------------------------------------------------------

export const FsJoinMessageSchema = z.object({
  protocol: z.literal(FS_PROTOCOL_VERSION).default(FS_PROTOCOL_VERSION),
  type: z.literal("FS_JOIN"),
  ticket: z.string().min(1, "Connection ticket is required"),
  roomId: z.string().min(1, "Room ID is required").max(128),
  preferredRole: PreferredRoleSchema.default("AUTO"),
  selectedClass: HumanClassSchema.default("WARRIOR"),
  lastSeenSequenceNumber: z.number().int().nonnegative().optional(),
});
export type FsJoinMessage = z.infer<typeof FsJoinMessageSchema>;

export const FsInputIntentSchema = z.object({
  protocol: z.literal(FS_PROTOCOL_VERSION).default(FS_PROTOCOL_VERSION),
  type: z.literal("FS_INPUT_INTENT"),
  roomId: z.string().min(1).max(128),
  actionId: z.string().uuid("actionId must be a valid UUID"),
  timestamp: z.string().optional(),
  dx: z.number().min(-1).max(1),
  dy: z.number().min(-1).max(1),
  facing: z.enum(["LEFT", "RIGHT"]),
  aimAngle: z.number().min(-Math.PI).max(Math.PI).optional(),
  isRunning: z.boolean(),
});
export type FsInputIntent = z.infer<typeof FsInputIntentSchema>;

export const FsActionIntentSchema = z.object({
  protocol: z.literal(FS_PROTOCOL_VERSION).default(FS_PROTOCOL_VERSION),
  type: z.literal("FS_ACTION_INTENT"),
  roomId: z.string().min(1).max(128),
  actionId: z.string().uuid("actionId must be a valid UUID"),
  timestamp: z.string().optional(),
  actionType: ActionTypeSchema,
  targetX: z.number().optional(),
  targetY: z.number().optional(),
  targetEntityId: z.string().optional(),
  skillId: z.string().optional(),
});
export type FsActionIntent = z.infer<typeof FsActionIntentSchema>;

export const FsRequestSnapshotSchema = z.object({
  protocol: z.literal(FS_PROTOCOL_VERSION).default(FS_PROTOCOL_VERSION),
  type: z.literal("FS_REQUEST_SNAPSHOT"),
  roomId: z.string().min(1).max(128),
  timestamp: z.string().optional(),
  fromSequenceNumber: z.number().int().nonnegative().optional(),
});
export type FsRequestSnapshot = z.infer<typeof FsRequestSnapshotSchema>;

export const FsSetReadySchema = z.object({
  protocol: z.literal(FS_PROTOCOL_VERSION).default(FS_PROTOCOL_VERSION),
  type: z.literal("FS_SET_READY"),
  roomId: z.string().min(1).max(128),
  ready: z.boolean(),
});
export type FsSetReady = z.infer<typeof FsSetReadySchema>;

export const FsStartMatchSchema = z.object({
  protocol: z.literal(FS_PROTOCOL_VERSION).default(FS_PROTOCOL_VERSION),
  type: z.literal("FS_START_MATCH"),
  roomId: z.string().min(1).max(128),
});
export type FsStartMatch = z.infer<typeof FsStartMatchSchema>;

export const FsLeaveMatchSchema = z.object({
  protocol: z.literal(FS_PROTOCOL_VERSION).default(FS_PROTOCOL_VERSION),
  type: z.literal("FS_LEAVE_MATCH"),
  roomId: z.string().min(1).max(128),
});
export type FsLeaveMatch = z.infer<typeof FsLeaveMatchSchema>;

export const FsPingSchema = z.object({
  protocol: z.literal(FS_PROTOCOL_VERSION).default(FS_PROTOCOL_VERSION),
  type: z.literal("FS_PING"),
  timestamp: z.number().optional(),
});
export type FsPing = z.infer<typeof FsPingSchema>;

export const FsInboundMessageSchema = z.discriminatedUnion("type", [
  FsJoinMessageSchema,
  FsInputIntentSchema,
  FsActionIntentSchema,
  FsRequestSnapshotSchema,
  FsSetReadySchema,
  FsStartMatchSchema,
  FsLeaveMatchSchema,
  FsPingSchema,
]);
export type FsInboundMessage = z.infer<typeof FsInboundMessageSchema>;

// ---------------------------------------------------------------------------
// Server -> Client Outbound Snapshot & Event Schemas
// ---------------------------------------------------------------------------

export const FsPlayerSnapshotSchema = z.object({
  playerId: z.string().min(1),
  faction: FactionSchema,
  characterClass: z.enum(["WARRIOR", "RANGER", "TANK", "ZOMBIE_DEFAULT"]),
  x: z.number(),
  y: z.number(),
  vx: z.number(),
  vy: z.number(),
  facing: z.enum(["left", "right"]),
  aimAngle: z.number().min(-Math.PI).max(Math.PI).default(0),
  hp: z.number().nonnegative(),
  maxHp: z.number().positive(),
  infectionMeter: z.number().min(0).max(100),
  isDowned: z.boolean(),
  downedTimeRemainingSec: z.number().min(0).max(8).optional(),
  carriedFlag: z.enum(["BLUE", "RED"]).nullable(),
  isAlive: z.boolean(),
  inGraveyardHabitat: z.boolean().default(false),
});
export type FsPlayerSnapshot = z.infer<typeof FsPlayerSnapshotSchema>;

export const FsStructureSnapshotSchema = z.object({
  structureId: z.string().min(1),
  structureType: StructureTypeSchema,
  ownerFaction: z.enum(["BLUE", "RED"]),
  currentHp: z.number().nonnegative(),
  maxHp: z.number().positive(),
  isBreached: z.boolean(),
});
export type FsStructureSnapshot = z.infer<typeof FsStructureSnapshotSchema>;

export const FsFlagSnapshotSchema = z.object({
  faction: z.enum(["BLUE", "RED"]),
  state: FlagStateSchema,
  carrierPlayerId: z.string().nullable(),
  x: z.number(),
  y: z.number(),
  baseX: z.number(),
  baseY: z.number(),
});
export type FsFlagSnapshot = z.infer<typeof FsFlagSnapshotSchema>;

export const FsStateSnapshotSchema = z.object({
  protocol: z.literal(FS_PROTOCOL_VERSION).default(FS_PROTOCOL_VERSION),
  type: z.literal("FS_STATE_SNAPSHOT"),
  roomId: z.string().min(1),
  serverTick: z.number().int().nonnegative(),
  sequenceNumber: z.number().int().nonnegative(),
  timestamp: z.string(),
  matchTimeRemainingSec: z.number().nonnegative(),
  isOvertime: z.boolean(),
  status: z.enum(["WAITING", "STARTING", "ACTIVE", "COMPLETED", "CANCELLED"]),
  scores: z.object({
    blue: z.number().int().nonnegative(),
    red: z.number().int().nonnegative(),
    zombieConversions: z.number().int().nonnegative(),
  }),
  players: z.array(FsPlayerSnapshotSchema),
  structures: z.array(FsStructureSnapshotSchema),
  flags: z.object({
    blue: FsFlagSnapshotSchema,
    red: FsFlagSnapshotSchema,
  }),
});
export type FsStateSnapshot = z.infer<typeof FsStateSnapshotSchema>;

export const FsMatchEventSchema = z.object({
  protocol: z.literal(FS_PROTOCOL_VERSION).default(FS_PROTOCOL_VERSION),
  type: z.literal("FS_MATCH_EVENT"),
  roomId: z.string().min(1),
  sequenceNumber: z.number().int().nonnegative(),
  timestamp: z.string(),
  eventType: MatchEventTypeSchema,
  actorPlayerId: z.string().optional(),
  payload: z.record(z.unknown()),
});
export type FsMatchEvent = z.infer<typeof FsMatchEventSchema>;

export const FsActionAcknowledgementSchema = z.object({
  protocol: z.literal(FS_PROTOCOL_VERSION).default(FS_PROTOCOL_VERSION),
  type: z.literal("FS_ACTION_ACK"),
  roomId: z.string().min(1),
  actionId: z.string().uuid("actionId must be a valid UUID"),
  success: z.boolean(),
  reason: z.string().optional(),
});
export type FsActionAcknowledgement = z.infer<typeof FsActionAcknowledgementSchema>;

export const FsRoomJoinedSchema = z.object({
  protocol: z.literal(FS_PROTOCOL_VERSION),
  type: z.literal("FS_ROOM_JOINED"),
  roomId: z.string(),
  playerId: z.string(),
  hostPlayerId: z.string(),
  isHost: z.boolean(),
});
export type FsRoomJoined = z.infer<typeof FsRoomJoinedSchema>;

export const FsLobbyStateSchema = z.object({
  protocol: z.literal(FS_PROTOCOL_VERSION),
  type: z.literal("FS_LOBBY_STATE"),
  roomId: z.string(),
  hostPlayerId: z.string(),
  players: z.array(z.object({
    playerId: z.string(),
    isReady: z.boolean(),
  })),
  canStart: z.boolean(),
});
export type FsLobbyState = z.infer<typeof FsLobbyStateSchema>;

export const FsErrorSchema = z.object({
  protocol: z.literal(FS_PROTOCOL_VERSION),
  type: z.literal("FS_ERROR"),
  code: z.string(),
  message: z.string(),
});
export type FsError = z.infer<typeof FsErrorSchema>;

export const FsPongSchema = z.object({
  protocol: z.literal(FS_PROTOCOL_VERSION),
  type: z.literal("FS_PONG"),
  timestamp: z.number().optional(),
});
export type FsPong = z.infer<typeof FsPongSchema>;
