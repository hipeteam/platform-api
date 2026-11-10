export type RoomType = "WORLD_BOSS" | "PVP_DUEL" | "FACTION_SURVIVAL";

export type RoomStatus =
  | "CREATED"
  | "WAITING"
  | "STARTING"
  | "ACTIVE"
  | "FINISHING"
  | "COMPLETED"
  | "PAUSED"
  | "RECOVERING"
  | "CANCELLED"
  | "EXPIRED";

export interface RoomParticipant {
  playerId: string;
  connectionId?: string;
  connectionStatus: "CONNECTED" | "DISCONNECTED";
  ready: boolean;
  joinedAt: string;
  lastSeenAt: string;
  disconnectedAt?: string;
  metadata?: Record<string, unknown>;
}

export interface RoomEvent<T = unknown> {
  eventId: string;
  roomId: string;
  sequenceNumber: number;
  type: string;
  data: T;
  timestamp: string;
}

export interface RoomStateSnapshot {
  roomId: string;
  roomType: RoomType;
  status: RoomStatus;
  participants: RoomParticipant[];
  currentTurn: number;
  sequenceNumber: number;
  createdAt: string;
  startedAt?: string;
  updatedAt: string;
  expiresAt: string;
  gameData?: Record<string, unknown>;
}

export interface ActionResult<T = unknown> {
  actionId: string;
  turnId: number;
  playerId: string;
  success: boolean;
  sequenceNumber: number;
  data?: T;
  error?: string;
}
