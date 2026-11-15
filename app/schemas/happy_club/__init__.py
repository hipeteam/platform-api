"""Happy Club schemas and protocol constants (C1 foundation)."""

from __future__ import annotations

from enum import Enum
from typing import Any, Literal

from pydantic import BaseModel, ConfigDict, Field, field_validator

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


class StartMatchResponse(BaseModel):
    room_code: str
    room_id: str
    match_id: str
    status: str
    state: str
    round_number: int = 0
    player_count: int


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
