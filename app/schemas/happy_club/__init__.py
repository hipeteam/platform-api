"""Happy Club schemas and protocol constants (C1 foundation + v2 extensions)."""

from __future__ import annotations

from enum import Enum
from typing import Any, Literal

from pydantic import BaseModel, ConfigDict, Field, field_validator

# v1 constants (preserved for backward compatibility)
HC_PROTOCOL_VERSION = 1
HC_GAME_ID = "happy-club"
HC_GAME_TYPE_COLOR_RUSH = "color_rush"
HC_TICKET_TTL_SECONDS = 60
HC_MAX_PAYLOAD_BYTES = 16 * 1024
HC_HEARTBEAT_INTERVAL_S = 15
HC_DEAD_CONNECTION_TIMEOUT_S = 45
HC_RECONNECT_GRACE_S = 30
HC_MAX_PLAYERS = 10
HC_MIN_PLAYERS = 2
HC_NONCE_CLEANUP_HOURS = 24
HC_COUNTDOWN_DURATION_S = 3.0

# Color Rush approved defaults (for later engine; constants kept central)
HC_CR_ROUNDS = 6
HC_CR_COUNTDOWN_S = 3.0
HC_CR_ANNOUNCE_S = 1.5
HC_CR_SCRAMBLE_BASE_S = 5.0
HC_CR_SCRAMBLE_DECREMENT_S = 0.25
HC_CR_SCRAMBLE_MIN_S = 3.5
HC_CR_RESOLVE_S = 1.0
HC_CR_INTER_ROUND_S = 2.0
HC_CR_GRID_COLS = 24
HC_CR_GRID_ROWS = 14
HC_CR_WORLD_WIDTH = 1600.0
HC_CR_WORLD_HEIGHT = 900.0
HC_CR_BASE_SPEED = 220.0
HC_CR_SAFE_SCORE = 10
HC_CR_COLORS = 4

# v2 protocol extensions (Section 5: Two-tier Network Architecture)
HC_PROTOCOL_VERSION_V2 = 2
HC_WS_PROTOCOL_V2 = "happy-club.v2"
HC_WS_PATH_V2 = "/api/happy-club/ws/v2"

# New game modes for v2
HC_GAME_TYPE_PLUSHIE_KNOCKOUT = "plushie_knockout"
HC_GAME_TYPE_GUMMY_CANDY_RUSH = "gummy_candy_rush"
HC_GAME_TYPES_V2 = {
    HC_GAME_TYPE_COLOR_RUSH,
    HC_GAME_TYPE_PLUSHIE_KNOCKOUT,
    HC_GAME_TYPE_GUMMY_CANDY_RUSH,
}

# v2 extended action types (additive to v1's move/ping/sync)
HC_ACTION_TYPE_MOVE = "move"
HC_ACTION_TYPE_DASH = "dash"
HC_ACTION_TYPE_SLAP = "slap"
HC_ACTION_TYPE_GRAB = "grab"
HC_ACTION_TYPE_THROW = "throw"
HC_ACTION_TYPE_EMOTE = "emote"
HC_ACTION_TYPES_V2 = {
    HC_ACTION_TYPE_MOVE,
    HC_ACTION_TYPE_DASH,
    HC_ACTION_TYPE_SLAP,
    HC_ACTION_TYPE_GRAB,
    HC_ACTION_TYPE_THROW,
    HC_ACTION_TYPE_EMOTE,
}

# v2 snapshot/simulation rates
HC_SNAPSHOT_HZ_V2_MIN = 10.0
HC_SNAPSHOT_HZ_V2_MAX = 20.0
HC_SIM_TICK_HZ_V2 = 30.0

# Plushie Knockout constants
HC_PK_ROUNDS = 3
HC_PK_KNOCKBACK_BASE = 400.0
HC_PK_LEDGE_GRACE_S = 0.8
HC_PK_ARENA_SHRINK_INTERVAL_S = 30.0
HC_PK_ARENA_MIN_RADIUS = 200.0
HC_PK_ARENA_START_RADIUS = 800.0
HC_PK_STAMINA_COST_DASH = 25.0
HC_PK_STAMINA_COST_SLAP = 15.0
HC_PK_STAMINA_COST_GRAB = 10.0
HC_PK_STAMINA_REGEN_PER_S = 10.0
HC_PK_MAX_STAMINA = 100.0
HC_PK_DIZZY_DURATION_S = 1.5

# Gummy Candy Rush constants
HC_GCR_ROUNDS = 1
HC_GCR_ROUND_DURATION_S = 180.0
HC_GCR_CANDY_SPAWN_INTERVAL_S = 15.0
HC_GCR_CANDY_MAX_ACTIVE = 5
HC_GCR_CANDY_PICKUP_RADIUS = 50.0
HC_GCR_CANDY_THROW_SPEED = 300.0
HC_GCR_CANDY_STEAL_COOLDOWN_S = 2.0
HC_GCR_BASE_RADIUS = 150.0
HC_GCR_TEAM_BASE_SCORE = 50
HC_GCR_STAMINA_COST_DASH = 20.0
HC_GCR_STAMINA_COST_THROW = 15.0
HC_GCR_STAMINA_REGEN_PER_S = 12.0
HC_GCR_MAX_STAMINA = 100.0

# Party Cup constants
HC_PC_MODES = [
    HC_GAME_TYPE_COLOR_RUSH,
    HC_GAME_TYPE_PLUSHIE_KNOCKOUT,
    HC_GAME_TYPE_GUMMY_CANDY_RUSH,
]
HC_PC_POINTS_PER_PLACEMENT = {1: 10, 2: 6, 3: 4, 4: 3, 5: 2, 6: 1}


class HCRoomStatus(str, Enum):
    LOBBY = "lobby"
    STARTING = "starting"
    IN_MATCH = "in_match"
    RESULTS = "results"
    CLOSED = "closed"


class HCPhase(str, Enum):
    COUNTDOWN = "countdown"
    ANNOUNCE = "announce"
    SCRAMBLE = "scramble"
    RESOLVE = "resolve"
    INTER_ROUND = "inter_round"
    ENDED = "ended"


class HcEnvelope(BaseModel):
    model_config = ConfigDict(extra="forbid")
    v: Literal[1] = 1
    type: str
    roomId: str | None = Field(default=None, alias="roomId")
    seq: int | None = None
    ts: int | float | None = None
    payload: dict[str, Any] = Field(default_factory=dict)


class GuestBootstrapRequest(BaseModel):
    model_config = ConfigDict(extra="forbid")
    display_name: str | None = Field(default=None, min_length=2, max_length=32)

    @field_validator("display_name")
    @classmethod
    def _clean_name(cls, value: str | None) -> str | None:
        if value is None:
            return None
        cleaned = " ".join(value.split())
        return cleaned[:32] if cleaned else None


class GuestBootstrapResponse(BaseModel):
    access_token: str
    token_type: str = "bearer"
    expires_in: int
    subject_id: str
    display_name: str
    is_guest: bool = True


class CreateRoomResponse(BaseModel):
    room_code: str
    room_id: str
    host_player_id: str
    status: str
    player_count: int
    max_players: int = HC_MAX_PLAYERS


class JoinRoomRequest(BaseModel):
    model_config = ConfigDict(extra="forbid")
    room_code: str = Field(..., min_length=4, max_length=16)

    @field_validator("room_code")
    @classmethod
    def _normalize_code(cls, value: str) -> str:
        return value.strip().upper()


class RoomPlayer(BaseModel):
    player_id: str
    display_name: str
    is_host: bool
    ready: bool = False
    connected: bool = True


class RoomInfoResponse(BaseModel):
    room_code: str
    room_id: str
    host_player_id: str
    status: str
    player_count: int
    max_players: int = HC_MAX_PLAYERS
    players: list[RoomPlayer] = Field(default_factory=list)
    you_are_member: bool = False
    countdown_deadline_s: float | None = None
    countdown_duration_s: float = HC_COUNTDOWN_DURATION_S


class TicketRequest(BaseModel):
    model_config = ConfigDict(extra="forbid")
    room_code: str = Field(..., min_length=4, max_length=16)

    @field_validator("room_code")
    @classmethod
    def _normalize_code(cls, value: str) -> str:
        return value.strip().upper()


class TicketResponse(BaseModel):
    ticket: str
    ws_url: str
    player_id: str
    room_id: str
    room_code: str
    expires_at: int
    protocol_version: int = HC_PROTOCOL_VERSION


class ReadyRequest(BaseModel):
    model_config = ConfigDict(extra="forbid")
    ready: bool


class StartMatchRequest(BaseModel):
    model_config = ConfigDict(extra="forbid")
    skip_countdown: bool = False


class StartMatchResponse(BaseModel):
    room_code: str
    room_id: str
    match_id: str
    status: str
    state: str
    round_number: int = 0
    player_count: int
    countdown_deadline_s: float | None = None
    countdown_duration_s: float = HC_COUNTDOWN_DURATION_S


class MatchStatusResponse(BaseModel):
    room_code: str
    room_id: str
    status: str
    match_id: str | None = None
    match_status: str | None = None
    state: str | None = None
    round_number: int | None = None
    interrupted: bool = False
    interrupted_reason: str | None = None
    result: dict[str, Any] | None = None
    you_are_member: bool = False


# v2 Room creation with game type selection
class CreateRoomRequestV2(BaseModel):
    model_config = ConfigDict(extra="forbid")
    game_type: str = HC_GAME_TYPE_COLOR_RUSH
    max_players: int = HC_MAX_PLAYERS

    @field_validator("game_type")
    @classmethod
    def _validate_game_type(cls, value: str) -> str:
        if value not in HC_GAME_TYPES_V2:
            raise ValueError(f"Invalid game_type: {value}. Must be one of {HC_GAME_TYPES_V2}")
        return value

    @field_validator("max_players")
    @classmethod
    def _validate_max_players(cls, value: int) -> int:
        if value < HC_MIN_PLAYERS or value > HC_MAX_PLAYERS:
            raise ValueError(f"max_players must be between {HC_MIN_PLAYERS} and {HC_MAX_PLAYERS}")
        return value


class CreateRoomResponseV2(BaseModel):
    room_code: str
    room_id: str
    host_player_id: str
    status: str
    player_count: int
    max_players: int
    game_type: str


class StartMatchRequestV2(BaseModel):
    model_config = ConfigDict(extra="forbid")
    skip_countdown: bool = False
    # Game-type specific options
    # Color Rush
    cr_rounds: int | None = None
    # Plushie Knockout
    pk_rounds: int | None = None
    # Gummy Candy Rush
    gcr_round_duration_s: float | None = None
    # Party Cup
    party_cup: bool = False


class TicketResponseV2(BaseModel):
    ticket: str
    ws_url: str
    player_id: str
    room_id: str
    room_code: str
    expires_at: int
    protocol_version: int = HC_PROTOCOL_VERSION_V2
    game_type: str


# --- C3 WebSocket protocol helpers (additive) ---
HC_WS_PROTOCOL = "happy-club.v1"
HC_WS_PATH = "/api/happy-club/ws"

CLIENT_MESSAGE_TYPES = {"join", "move", "ping", "sync"}
SERVER_MESSAGE_TYPES = {
    "connected",
    "room_snapshot",
    "match_snapshot",
    "phase_changed",
    "round_started",
    "round_resolved",
    "player_updated",
    "pong",
    "error",
    "match_finished",
    "match_cancelled",
    "runtime_unavailable",
}

# --- v2 WebSocket protocol (Section 5: Two-tier Network Architecture) ---
HC_WS_PROTOCOL_V2 = "happy-club.v2"
HC_WS_PATH_V2 = "/api/happy-club/ws/v2"

CLIENT_MESSAGE_TYPES_V2 = {
    "join",
    "move",
    "dash",
    "slap",
    "grab",
    "throw",
    "emote",
    "ping",
    "sync",
}
SERVER_MESSAGE_TYPES_V2 = {
    "connected",
    "room_snapshot",
    "match_snapshot",
    "phase_changed",
    "round_started",
    "round_resolved",
    "player_updated",
    "knockback_applied",
    "ledge_grab_prompt",
    "candy_spawned",
    "candy_picked_up",
    "candy_thrown",
    "candy_stolen",
    "candy_scored",
    "arena_shrinking",
    "stamina_updated",
    "dizzy_applied",
    "emote_played",
    "pong",
    "error",
    "match_finished",
    "match_cancelled",
    "runtime_unavailable",
    "party_cup_update",
}


# v2 Action payloads
class HCv2MovePayload(BaseModel):
    model_config = ConfigDict(extra="forbid")
    dx: float
    dy: float
    dz: float = 0.0


class HCv2DashPayload(BaseModel):
    model_config = ConfigDict(extra="forbid")
    dx: float
    dy: float
    dz: float = 0.0


class HCv2SlapPayload(BaseModel):
    model_config = ConfigDict(extra="forbid")
    target_player_id: str
    dx: float
    dy: float
    dz: float = 0.0


class HCv2GrabPayload(BaseModel):
    model_config = ConfigDict(extra="forbid")
    target_player_id: str


class HCv2ThrowPayload(BaseModel):
    model_config = ConfigDict(extra="forbid")
    dx: float
    dy: float
    dz: float = 0.0
    item_type: Literal["candy", "item"] = "candy"


class HCv2EmotePayload(BaseModel):
    model_config = ConfigDict(extra="forbid")
    emote_id: str


class HCv2ActionEnvelope(BaseModel):
    model_config = ConfigDict(extra="forbid")
    v: Literal[2] = 2
    type: Literal["move", "dash", "slap", "grab", "throw", "emote", "ping", "sync"]
    seq: int
    ts: int | float
    room_id: str | None = None
    payload: dict[str, Any] = Field(default_factory=dict)


# v2 Player state (extended from v1)
class HCv2PlayerState(BaseModel):
    model_config = ConfigDict(extra="forbid")
    player_id: str
    display_name: str
    is_host: bool = False
    is_guest: bool = False
    x: float
    y: float
    z: float = 0.0
    vx: float = 0.0
    vy: float = 0.0
    vz: float = 0.0
    score: int = 0
    stamina: float = 100.0
    max_stamina: float = 100.0
    action_state: Literal[
        "idle", "moving", "dashing", "slapping", "grabbing", "throwing", "dizzy", "exhausted", "ledge_grab"
    ] = "idle"
    held_item: Literal["none", "candy", "item"] = "none"
    dizzy_until: float = 0.0
    team_id: int | None = None
    connected: bool = True
    grace_expired: bool = False


# v2 Match snapshot
class HCv2MatchSnapshot(BaseModel):
    model_config = ConfigDict(extra="forbid")
    protocol: Literal["happy-club.v2"] = "happy-club.v2"
    v: Literal[2] = 2
    room_code: str
    room_id: str
    match_id: str
    game_type: str
    state: str
    round_number: int
    now_s: float
    state_ends_at: float
    players: list[HCv2PlayerState]
    # Game-type specific fields
    # Color Rush
    safe_color: str | None = None
    tile_grid: list[list[str]] | None = None
    # Plushie Knockout
    arena_radius: float | None = None
    arena_center_x: float | None = None
    arena_center_y: float | None = None
    # Gummy Candy Rush
    candies: list[dict[str, Any]] | None = None
    team_scores: dict[int, int] | None = None
    # Party Cup
    party_cup_round: int | None = None
    party_cup_scores: dict[str, int] | None = None
