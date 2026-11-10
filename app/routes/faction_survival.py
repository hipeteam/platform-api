"""Faction Survival Warfare — realtime connection ticket endpoint.

Generates an HMAC-SHA256 signed ticket that the realtime service uses to
authenticate a player WebSocket connection scoped to the faction-survival game.

Route: POST /api/realtime/games/faction-survival/ticket

Security model:
- Player identity is derived from a verified Anima bearer token (require_player
  dependency from anima_accounts). Browser-supplied player IDs are NOT trusted.
- A separate env var (FACTION_SURVIVAL_TICKET_SECRET) is used so compromising the
  Anima token secret does not expose realtime tickets and vice-versa.
- Ticket payload is JSON-encoded, base64url-encoded, and HMAC-SHA256 signed.
  Format: "<base64url(payload)>.<base64url(signature)>" (no padding).
- Tickets expire in 60 seconds (ms epoch in `expiresAt`).
- gameId and protocolVersion are embedded to allow the realtime service to scope
  and validate tickets per game without a shared secret rotation.
"""

import base64
import hashlib
import hmac
import json
import time
import uuid
from typing import Literal, Optional

from fastapi import APIRouter, Depends, HTTPException, Request
from pydantic import BaseModel, Field
from sqlalchemy.orm import Session

from app.database.session import get_db
from app.models.anima_account import AnimaPlayer
from app.routes.anima_accounts import require_player

# ---------------------------------------------------------------------------
# Constants
# ---------------------------------------------------------------------------

_GAME_ID = "faction-survival"
_PROTOCOL_VERSION = 1
_TICKET_TTL_MS = 60_000  # 60 seconds in milliseconds

_DEFAULT_DEV_SECRET = "dev_fs_placeholder_32chars_secret!"  # 33 chars — development only

# ---------------------------------------------------------------------------
# Router
# ---------------------------------------------------------------------------

router = APIRouter(
    prefix="/realtime/games/faction-survival",
    tags=["Faction Survival Realtime"],
)

# ---------------------------------------------------------------------------
# Request / Response schemas
# ---------------------------------------------------------------------------


class FactionSurvivalTicketRequest(BaseModel):
    """Request body for ticket generation.

    room_id is required so the ticket is scoped to a specific room and cannot
    be replayed in a different room.  preferred_role is optional metadata —
    the server embeds it in the ticket payload so the realtime service can
    surface it without an extra round-trip, but it is not used for auth.
    """

    room_id: str = Field(..., min_length=1, max_length=128, description="Target room ID")
    preferred_role: Optional[Literal["BLUE", "RED", "VOLUNTEER_ZOMBIE", "AUTO"]] = Field(
        default=None,
        description="Preferred faction; role assignment remains server-authoritative",
    )


class FactionSurvivalTicketResponse(BaseModel):
    ticket: str = Field(..., description="Signed HMAC connection ticket")
    ws_url: str = Field(..., description="WebSocket URL for the realtime service")
    player_id: str = Field(..., description="Authenticated player ID embedded in ticket")
    room_id: str = Field(..., description="Room ID the ticket is scoped to")
    expires_at: int = Field(..., description="Unix epoch milliseconds when the ticket expires")


# ---------------------------------------------------------------------------
# Signing helper (pure function — easy to unit-test)
# ---------------------------------------------------------------------------


def _sign_ticket(
    player_id: str,
    room_id: str,
    preferred_role: Optional[str],
    secret: str,
) -> tuple[str, int]:
    """Create a signed ticket string and return (ticket, expires_at_ms).

    Payload fields mirror ``ConnectionTicketPayload`` in the realtime service's
    ``ticket-validator.ts`` so the two services stay in sync:

        ticketId        — UUID v4, unique per issuance
        playerId        — verified player ID from authenticated session
        roomId          — room scope
        expiresAt       — Unix epoch milliseconds
        nonce           — UUID v4, single-use (deduplicated by realtime service)
        gameId          — "faction-survival" (required by realtime for game scoping)
        protocolVersion — 1 (must match realtime's EXPECTED_PROTOCOL_VERSION)
        preferredRole   — optional, forwarded for room-join metadata only
    """
    expires_at = int(time.time() * 1000) + _TICKET_TTL_MS

    payload: dict = {
        "ticketId": str(uuid.uuid4()),
        "playerId": player_id,
        "roomId": room_id,
        "expiresAt": expires_at,
        "nonce": str(uuid.uuid4()),
        "gameId": _GAME_ID,
        "protocolVersion": _PROTOCOL_VERSION,
    }
    if preferred_role is not None:
        payload["preferredRole"] = preferred_role

    raw_json = json.dumps(payload, separators=(",", ":"), sort_keys=True)
    encoded_payload = (
        base64.urlsafe_b64encode(raw_json.encode("utf-8")).decode("utf-8").rstrip("=")
    )
    sig_bytes = hmac.new(
        secret.encode("utf-8"),
        encoded_payload.encode("utf-8"),
        hashlib.sha256,
    ).digest()
    encoded_sig = base64.urlsafe_b64encode(sig_bytes).decode("utf-8").rstrip("=")

    return f"{encoded_payload}.{encoded_sig}", expires_at


# ---------------------------------------------------------------------------
# Endpoint
# ---------------------------------------------------------------------------


@router.post("/ticket", response_model=FactionSurvivalTicketResponse)
def generate_faction_survival_ticket(
    body: FactionSurvivalTicketRequest,
    request: Request,
    current_player: AnimaPlayer = Depends(require_player),
    _db: Session = Depends(get_db),
) -> FactionSurvivalTicketResponse:
    """Generate a signed realtime connection ticket for Faction Survival Warfare.

    Requires a valid Anima bearer token in the ``Authorization`` header.
    The player ID is taken from the authenticated session — not from the request
    body — so clients cannot impersonate other players.
    """
    app_settings = request.app.state.settings
    secret = app_settings.faction_survival_ticket_secret
    ws_url = app_settings.faction_survival_ws_url
    if app_settings.app_env.lower() != "production":
        secret = secret or _DEFAULT_DEV_SECRET
        ws_url = ws_url or "ws://localhost:3001/api/realtime/games/faction-survival/ws"

    is_production = app_settings.app_env.lower() == "production"
    if not secret or len(secret) < 32 or (is_production and "placeholder" in secret.lower()):
        raise HTTPException(
            status_code=500,
            detail="Realtime ticket secret is not configured correctly.",
        )
    if not ws_url or not ws_url.startswith(("ws://", "wss://", "/")):
        raise HTTPException(
            status_code=500,
            detail="Realtime WebSocket URL is not configured correctly.",
        )

    ticket, expires_at = _sign_ticket(
        player_id=str(current_player.id),
        room_id=body.room_id,
        preferred_role=body.preferred_role,
        secret=secret,
    )

    return FactionSurvivalTicketResponse(
        ticket=ticket,
        ws_url=ws_url,
        player_id=str(current_player.id),
        room_id=body.room_id,
        expires_at=expires_at,
    )
