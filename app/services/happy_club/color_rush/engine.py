"""Server-authoritative Color Rush engine (C2-A).

Deterministic, transport-independent gameplay core for Happy Club Color Rush.
All match state, movement, phase transitions, scoring, and result finalization
are owned by the server. Time is injectable for tests; no real-time sleeps.
"""

from __future__ import annotations

import math
import random
import uuid
from dataclasses import dataclass, field
from datetime import datetime, timezone
from enum import Enum
from typing import Any, Callable, Iterable

from sqlalchemy import select
from sqlalchemy.orm import Session

from app.models.happy_club import HappyClubMatch, HappyClubMatchPlayer
from app.schemas.happy_club import (
    HC_CR_ANNOUNCE_S,
    HC_CR_BASE_SPEED,
    HC_CR_COLORS,
    HC_CR_COUNTDOWN_S,
    HC_CR_GRID_COLS,
    HC_CR_GRID_ROWS,
    HC_CR_INTER_ROUND_S,
    HC_CR_RESOLVE_S,
    HC_CR_ROUNDS,
    HC_CR_SAFE_SCORE,
    HC_CR_SCRAMBLE_BASE_S,
    HC_CR_SCRAMBLE_DECREMENT_S,
    HC_CR_SCRAMBLE_MIN_S,
    HC_CR_WORLD_HEIGHT,
    HC_CR_WORLD_WIDTH,
    HC_GAME_ID,
    HC_GAME_TYPE_COLOR_RUSH,
    HC_MAX_PLAYERS,
    HC_MIN_PLAYERS,
    HC_RECONNECT_GRACE_S,
)


class MatchState(str, Enum):
    """Authoritative Color Rush match lifecycle states."""

    WAITING = "WAITING"
    COUNTDOWN = "COUNTDOWN"
    ANNOUNCE = "ANNOUNCE"
    SCRAMBLE = "SCRAMBLE"
    RESOLVE = "RESOLVE"
    INTER_ROUND = "INTER_ROUND"
    FINISHED = "FINISHED"
    CANCELLED = "CANCELLED"


TERMINAL_STATES = {MatchState.FINISHED, MatchState.CANCELLED}
PHASE_SEQUENCE = [
    MatchState.COUNTDOWN,
    MatchState.ANNOUNCE,
    MatchState.SCRAMBLE,
    MatchState.RESOLVE,
]
TILE_COLORS = [f"color_{i}" for i in range(HC_CR_COLORS)]
CONFIG_VERSION = "color-rush-v1"


def utc_now() -> datetime:
    return datetime.now(timezone.utc)


def clamp(value: float, lower: float, upper: float) -> float:
    return max(lower, min(upper, value))


def scramble_duration_s(round_number: int) -> float:
    """Return scramble duration for a 1-based round number."""
    if round_number < 1:
        raise ValueError("Round number must be >= 1")
    duration = HC_CR_SCRAMBLE_BASE_S - (round_number - 1) * HC_CR_SCRAMBLE_DECREMENT_S
    return max(HC_CR_SCRAMBLE_MIN_S, round(duration, 10))


def phase_duration_s(state: MatchState, round_number: int) -> float:
    """Return phase duration in seconds for the given state/round."""
    if state == MatchState.COUNTDOWN:
        return HC_CR_COUNTDOWN_S
    if state == MatchState.ANNOUNCE:
        return HC_CR_ANNOUNCE_S
    if state == MatchState.SCRAMBLE:
        return scramble_duration_s(round_number)
    if state == MatchState.RESOLVE:
        return HC_CR_RESOLVE_S
    if state == MatchState.INTER_ROUND:
        return HC_CR_INTER_ROUND_S
    return 0.0


@dataclass(frozen=True)
class ColorRushInput:
    """Validated movement input for one player at one server tick."""

    player_id: str
    dx: float
    dy: float

    @classmethod
    def from_payload(cls, payload: dict[str, Any], *, expected_player_id: str) -> "ColorRushInput":
        if not isinstance(payload, dict):
            raise ValueError("Input payload must be an object")
        raw_player = payload.get("player_id", payload.get("playerId", expected_player_id))
        if raw_player != expected_player_id:
            raise ValueError("Input player identity mismatch")
        dx = payload.get("dx", 0.0)
        dy = payload.get("dy", 0.0)
        try:
            dx_f = float(dx)
            dy_f = float(dy)
        except (TypeError, ValueError) as exc:
            raise ValueError("Input direction must be numeric") from exc
        if not math.isfinite(dx_f) or not math.isfinite(dy_f):
            raise ValueError("Input direction must be finite")
        magnitude = math.hypot(dx_f, dy_f)
        if magnitude > 1.0:
            dx_f /= magnitude
            dy_f /= magnitude
        return cls(player_id=expected_player_id, dx=dx_f, dy=dy_f)


@dataclass
class ColorRushPlayer:
    """Authoritative runtime state for one Color Rush participant."""

    player_id: str
    display_name: str
    is_guest: bool = False
    is_host: bool = False
    x: float = 0.0
    y: float = 0.0
    score: int = 0
    safe_rounds: int = 0
    connected: bool = True
    disconnected_at: float | None = None
    grace_expired: bool = False
    rounds_survived: list[bool] = field(default_factory=list)
    input_dx: float = 0.0
    input_dy: float = 0.0

    def to_public_dict(self) -> dict[str, Any]:
        return {
            "player_id": self.player_id,
            "display_name": self.display_name,
            "is_guest": self.is_guest,
            "is_host": self.is_host,
            "x": round(self.x, 4),
            "y": round(self.y, 4),
            "score": self.score,
            "safe_rounds": self.safe_rounds,
            "connected": self.connected,
            "grace_expired": self.grace_expired,
        }


@dataclass
class ColorRushRound:
    """Round metadata for the active or last processed round."""

    round_number: int
    safe_color: str | None = None
    tile_grid: list[list[str]] = field(default_factory=list)
    resolved: bool = False
    resolved_at: float | None = None


@dataclass
class ColorRushResult:
    """Final deterministic match result."""

    match_id: str
    placements: list[dict[str, Any]]
    final_scores: dict[str, int]
    safe_rounds: dict[str, int]
    tie_breakers: dict[str, str]
    summary: dict[str, Any]


class ColorRushEngine:
    """Server-authoritative Color Rush match engine."""

    def __init__(
        self,
        *,
        match_id: str | None = None,
        room_code: str,
        host_subject_id: str,
        players: Iterable[dict[str, Any]],
        now_s: float = 0.0,
        rng: random.Random | None = None,
        db_session_factory: Callable[[], Session] | None = None,
    ) -> None:
        self.match_id = match_id or str(uuid.uuid4())
        self.room_code = str(room_code)
        self.host_subject_id = str(host_subject_id)
        self.now_s = float(now_s)
        self.rng = rng or random.Random()
        self.db_session_factory = db_session_factory

        normalized = self._normalize_players(players)
        self.players: dict[str, ColorRushPlayer] = {p.player_id: p for p in normalized}
        self._validate_player_count()
        self._assign_spawn_positions()

        self.state = MatchState.WAITING
        self.round_number = 0
        self.current_round: ColorRushRound | None = None
        self.state_started_at = self.now_s
        self.state_ends_at = self.now_s
        self.started_at: float | None = None
        self.ended_at: float | None = None
        self.result: ColorRushResult | None = None
        self.cancel_reason: str | None = None
        self._finalized = False
        self._persisted = False
        self._events: list[dict[str, Any]] = []

    @staticmethod
    def _normalize_players(players: Iterable[dict[str, Any]]) -> list[ColorRushPlayer]:
        out: list[ColorRushPlayer] = []
        seen: set[str] = set()
        for raw in players:
            if not isinstance(raw, dict):
                raise ValueError("Each player must be an object")
            pid = str(raw.get("player_id") or raw.get("subject_id") or raw.get("id") or "").strip()
            if not pid:
                raise ValueError("Player id is required")
            if pid in seen:
                raise ValueError("Duplicate player id")
            seen.add(pid)
            name = str(raw.get("display_name") or raw.get("name") or pid)[:80]
            is_guest = bool(raw.get("is_guest", False))
            is_host = bool(raw.get("is_host", False))
            out.append(
                ColorRushPlayer(
                    player_id=pid, display_name=name, is_guest=is_guest, is_host=is_host
                )
            )
        return out

    def _validate_player_count(self) -> None:
        count = len(self.players)
        if count < HC_MIN_PLAYERS or count > HC_MAX_PLAYERS:
            raise ValueError("Player count must be between 2 and 10")

    def _assign_spawn_positions(self) -> None:
        players = list(self.players.values())
        center_x = HC_CR_WORLD_WIDTH / 2.0
        center_y = HC_CR_WORLD_HEIGHT / 2.0
        radius_x = HC_CR_WORLD_WIDTH * 0.25
        radius_y = HC_CR_WORLD_HEIGHT * 0.25
        n = max(1, len(players))
        for idx, player in enumerate(players):
            angle = (2.0 * math.pi * idx) / n
            player.x = clamp(center_x + radius_x * math.cos(angle), 0.0, HC_CR_WORLD_WIDTH)
            player.y = clamp(center_y + radius_y * math.sin(angle), 0.0, HC_CR_WORLD_HEIGHT)

    @property
    def is_terminal(self) -> bool:
        return self.state in TERMINAL_STATES

    @property
    def events(self) -> list[dict[str, Any]]:
        return list(self._events)

    def _emit(self, event_type: str, **payload: Any) -> None:
        self._events.append({"type": event_type, "now_s": self.now_s, **payload})

    def start(self, now_s: float | None = None) -> None:
        """Start match from WAITING into COUNTDOWN for round 1."""
        if now_s is not None:
            self.now_s = float(now_s)
        if self.state != MatchState.WAITING:
            raise ValueError("Match can only start from WAITING")
        if self._active_player_count() < HC_MIN_PLAYERS:
            self.cancel("INSUFFICIENT_PLAYERS")
            return
        self.started_at = self.started_at or self.now_s
        self.round_number = 1
        self._enter_state(MatchState.COUNTDOWN)
        self._emit("match_started", round_number=self.round_number)

    def _active_player_count(self) -> int:
        return len(self.players)

    def _enter_state(self, state: MatchState) -> None:
        self.state = state
        self.state_started_at = self.now_s
        duration = phase_duration_s(state, max(1, self.round_number))
        self.state_ends_at = self.now_s + duration
        if state == MatchState.COUNTDOWN:
            self.current_round = ColorRushRound(round_number=self.round_number)
            self._clear_inputs()
        elif state == MatchState.ANNOUNCE:
            self._prepare_round_layout()
        elif state == MatchState.SCRAMBLE:
            # movement allowed; keep inputs
            pass
        elif state == MatchState.RESOLVE:
            self._clear_inputs()
        elif state == MatchState.INTER_ROUND:
            self._clear_inputs()
        elif state in (MatchState.FINISHED, MatchState.CANCELLED):
            self.state_ends_at = self.now_s
            self.ended_at = self.now_s
        self._emit(
            "phase_changed",
            state=self.state.value,
            round_number=self.round_number,
            ends_at=self.state_ends_at,
        )

    def _prepare_round_layout(self) -> None:
        if self.current_round is None or self.current_round.round_number != self.round_number:
            self.current_round = ColorRushRound(round_number=self.round_number)
        grid = [
            [self.rng.choice(TILE_COLORS) for _ in range(HC_CR_GRID_COLS)]
            for _ in range(HC_CR_GRID_ROWS)
        ]
        safe_color = self.rng.choice(TILE_COLORS)
        self.current_round.tile_grid = grid
        self.current_round.safe_color = safe_color
        self.current_round.resolved = False
        self.current_round.resolved_at = None
        self._emit("round_announced", round_number=self.round_number, safe_color=safe_color)

    def _clear_inputs(self) -> None:
        for player in self.players.values():
            player.input_dx = 0.0
            player.input_dy = 0.0

    def apply_input(
        self, player_id: str, payload: dict[str, Any], now_s: float | None = None
    ) -> bool:
        """Validate and store movement intent for current server tick/phase."""
        if now_s is not None:
            self.advance_to(now_s)
        if self.state != MatchState.SCRAMBLE:
            return False
        player = self.players.get(str(player_id))
        if player is None:
            return False
        if self._is_movement_blocked(player):
            return False
        try:
            inp = ColorRushInput.from_payload(payload, expected_player_id=player.player_id)
        except ValueError:
            return False
        player.input_dx = inp.dx
        player.input_dy = inp.dy
        return True

    def clear_input(self, player_id: str) -> None:
        player = self.players.get(str(player_id))
        if player is not None:
            player.input_dx = 0.0
            player.input_dy = 0.0

    def set_connected(self, player_id: str, connected: bool, now_s: float | None = None) -> bool:
        """Update connection state; supports reconnect within grace period."""
        if now_s is not None:
            self.advance_to(now_s)
        else:
            self._update_disconnect_grace()
        player = self.players.get(str(player_id))
        if player is None or self.is_terminal:
            return False
        if connected:
            # Evaluate expiry at the authoritative reconnect time; exact boundary is expired.
            if self._is_grace_expired(player, now_s=self.now_s):
                player.grace_expired = True
                player.connected = True
                player.disconnected_at = None
                player.input_dx = 0.0
                player.input_dy = 0.0
                return True
            # Active grace: restore connection without accepting client-authoritative state.
            player.connected = True
            player.disconnected_at = None
            player.grace_expired = False
            return True
        # Repeated disconnect notifications must not extend original grace deadline.
        if not player.connected and player.disconnected_at is not None:
            return True
        player.connected = False
        player.disconnected_at = self.now_s
        player.input_dx = 0.0
        player.input_dy = 0.0
        return True

    def _is_movement_blocked(self, player: ColorRushPlayer) -> bool:
        if self.state != MatchState.SCRAMBLE:
            return True
        if player.grace_expired:
            return True
        if not player.connected:
            return True
        return False

    def _grace_elapsed_s(self, player: ColorRushPlayer, now_s: float | None = None) -> float | None:
        if player.disconnected_at is None:
            return None
        ref = self.now_s if now_s is None else float(now_s)
        return ref - player.disconnected_at

    def _is_grace_expired(self, player: ColorRushPlayer, now_s: float | None = None) -> bool:
        """Grace boundary: elapsed < 30s active, elapsed >= 30s expired."""
        if player.grace_expired:
            return True
        elapsed = self._grace_elapsed_s(player, now_s=now_s)
        if elapsed is None:
            return False
        return elapsed >= HC_RECONNECT_GRACE_S

    def _is_eligible_for_survival(
        self, player: ColorRushPlayer, now_s: float | None = None
    ) -> bool:
        """Return whether player can receive survival points at resolve time.

        A disconnected player remains eligible during active reconnect grace
        (elapsed < 30.0s) and is evaluated at the last authoritative position.
        At/after grace expiry (elapsed >= 30.0s), no further survival points.
        """
        return not self._is_grace_expired(player, now_s=now_s)

    def _update_disconnect_grace(self, now_s: float | None = None) -> None:
        ref = self.now_s if now_s is None else float(now_s)
        changed = False
        for player in self.players.values():
            if player.grace_expired:
                continue
            if player.connected or player.disconnected_at is None:
                continue
            if self._is_grace_expired(player, now_s=ref):
                player.grace_expired = True
                player.input_dx = 0.0
                player.input_dy = 0.0
                changed = True
        if changed:
            self._emit("disconnect_grace_expired")

    def advance_to(self, target_now_s: float) -> None:
        """Advance engine time deterministically, processing phase boundaries."""
        target = float(target_now_s)
        if target < self.now_s:
            return
        # Process in bounded iterations to avoid infinite loops on malformed state.
        for _ in range(1000):
            self._update_disconnect_grace()
            if self.is_terminal or self.state == MatchState.WAITING:
                self.now_s = target
                self._update_disconnect_grace()
                return
            if target < self.state_ends_at:
                self._integrate_movement(target - self.now_s)
                self.now_s = target
                self._update_disconnect_grace()
                return
            # Step exactly to boundary.
            dt = max(0.0, self.state_ends_at - self.now_s)
            self._integrate_movement(dt)
            self.now_s = self.state_ends_at
            self._update_disconnect_grace()
            self._on_phase_boundary()
        self.now_s = target

    def tick(self, dt_s: float) -> None:
        """Advance by delta seconds."""
        if dt_s < 0:
            return
        self.advance_to(self.now_s + float(dt_s))

    def _integrate_movement(self, dt_s: float) -> None:
        if dt_s <= 0.0 or self.state != MatchState.SCRAMBLE:
            return
        max_step = HC_CR_BASE_SPEED * dt_s
        for player in self.players.values():
            if self._is_movement_blocked(player):
                player.input_dx = 0.0
                player.input_dy = 0.0
                continue
            dx = player.input_dx
            dy = player.input_dy
            mag = math.hypot(dx, dy)
            if mag <= 0.0:
                continue
            # dx/dy are normalized/stored as intent vector components in [-1,1]
            step_x = dx * max_step
            step_y = dy * max_step
            player.x = clamp(player.x + step_x, 0.0, HC_CR_WORLD_WIDTH)
            player.y = clamp(player.y + step_y, 0.0, HC_CR_WORLD_HEIGHT)

    def _on_phase_boundary(self) -> None:
        if self.is_terminal:
            return
        state = self.state
        if state == MatchState.COUNTDOWN:
            self._enter_state(MatchState.ANNOUNCE)
            return
        if state == MatchState.ANNOUNCE:
            self._enter_state(MatchState.SCRAMBLE)
            return
        if state == MatchState.SCRAMBLE:
            self._enter_state(MatchState.RESOLVE)
            return
        if state == MatchState.RESOLVE:
            self._resolve_round_once()
            if self.round_number >= HC_CR_ROUNDS:
                self._finish_match()
            else:
                self._enter_state(MatchState.INTER_ROUND)
            return
        if state == MatchState.INTER_ROUND:
            self.round_number += 1
            self._enter_state(MatchState.COUNTDOWN)
            return
        if state == MatchState.WAITING:
            return

    def _resolve_round_once(self) -> None:
        """Resolve active round exactly once and award survival points."""
        if self.current_round is None or self.current_round.round_number != self.round_number:
            raise ValueError("No active round to resolve")
        if self.current_round.resolved:
            return
        safe_color = self.current_round.safe_color
        grid = self.current_round.tile_grid
        if not safe_color or not grid:
            raise ValueError("Round layout/safe color missing before resolve")
        for player in self.players.values():
            survived = False
            if self._is_eligible_for_survival(player):
                color = self.tile_color_at(player.x, player.y, grid)
                if color == safe_color:
                    survived = True
            player.rounds_survived.append(bool(survived))
            if survived:
                player.safe_rounds += 1
                player.score += HC_CR_SAFE_SCORE
        self.current_round.resolved = True
        self.current_round.resolved_at = self.now_s
        self._emit("round_resolved", round_number=self.round_number, safe_color=safe_color)

    @staticmethod
    def tile_color_at(x: float, y: float, grid: list[list[str]]) -> str:
        """Map world coordinates to deterministic tile color."""
        if not grid or not grid[0]:
            raise ValueError("Tile grid is empty")
        cols = len(grid[0])
        rows = len(grid)
        if x >= HC_CR_WORLD_WIDTH:
            col = cols - 1
        else:
            col = int((clamp(x, 0.0, HC_CR_WORLD_WIDTH) / HC_CR_WORLD_WIDTH) * cols)
        if y >= HC_CR_WORLD_HEIGHT:
            row = rows - 1
        else:
            row = int((clamp(y, 0.0, HC_CR_WORLD_HEIGHT) / HC_CR_WORLD_HEIGHT) * rows)
        col = max(0, min(cols - 1, col))
        row = max(0, min(rows - 1, row))
        return grid[row][col]

    def cancel(self, reason: str = "CANCELLED") -> None:
        """Cancel match if not already terminal."""
        if self.is_terminal:
            return
        self.cancel_reason = str(reason)
        self._clear_inputs()
        self.result = None
        self._enter_state(MatchState.CANCELLED)
        self._emit("match_cancelled", reason=self.cancel_reason)

    def _finish_match(self) -> None:
        if self.is_terminal:
            return
        self._clear_inputs()
        self._compute_result()
        self._enter_state(MatchState.FINISHED)
        self._emit("match_finished", match_id=self.match_id)

    def _compute_result(self) -> None:
        if self.result is not None:
            return
        players = list(self.players.values())
        # Deterministic tie-breaker: earlier join/spawn order not stored separately, so use player_id lexicographic.
        ranked = sorted(
            players,
            key=lambda p: (-p.score, -p.safe_rounds, p.player_id),
        )
        placements: list[dict[str, Any]] = []
        place = 0
        prev_key = None
        for idx, p in enumerate(ranked, start=1):
            key = (p.score, p.safe_rounds)
            if key != prev_key:
                place = idx
                prev_key = key
            placements.append(
                {
                    "player_id": p.player_id,
                    "display_name": p.display_name,
                    "is_guest": p.is_guest,
                    "score": p.score,
                    "safe_rounds": p.safe_rounds,
                    "placement": place,
                    "connected_end_state": self._end_connection_state(p),
                }
            )
        self.result = ColorRushResult(
            match_id=self.match_id,
            placements=placements,
            final_scores={p.player_id: p.score for p in players},
            safe_rounds={p.player_id: p.safe_rounds for p in players},
            tie_breakers={p.player_id: p.player_id for p in players},
            summary={
                "rounds": HC_CR_ROUNDS,
                "player_count": len(players),
                "host_subject_id": self.host_subject_id,
                "room_code": self.room_code,
                "status": "FINISHED",
            },
        )

    @staticmethod
    def _end_connection_state(player: ColorRushPlayer) -> str:
        if player.grace_expired:
            return "grace_expired"
        return "connected" if player.connected else "disconnected"

    @staticmethod
    def _outcome_for_placement(placement: int, shared_winner_count: int) -> str:
        if placement == 1 and shared_winner_count > 1:
            return "draw"
        if placement == 1:
            return "win"
        return "loss"

    def finalize_and_persist(
        self,
        db: Session | None = None,
        now: datetime | None = None,
        *,
        started_wall_s: float | None = None,
        ended_wall_s: float | None = None,
        manage_transaction: bool = True,
    ) -> dict[str, Any]:
        """Persist completed/cancelled match once; idempotent and transaction-safe.

        Engine time (now_s/started_at/ended_at) is authoritative simulation elapsed
        time in a monotonic/relative domain. Persisted calendar timestamps must be
        UTC wall-clock values: provide started_wall_s/ended_wall_s from the runtime
        owner, or pass now as the wall-clock end reference for relative-time engines.

        When manage_transaction is True (default, backward-compatible), this method
        owns commit/rollback for the work it performs and closes sessions it creates.
        When False, the caller owns commit/rollback/close boundaries and this method
        only mutates the provided session (flushes when rows are added); it must not
        commit, rollback, or close the session.
        """
        if self._persisted and self.result is not None:
            return self._persistence_payload()
        if self._finalized and self._persisted:
            return self._persistence_payload()
        if not self.is_terminal:
            raise ValueError("Match must be terminal before persistence")
        close_db = False
        if db is None:
            if self.db_session_factory is None:
                raise ValueError("Database session or session factory required for persistence")
            db = self.db_session_factory()
            close_db = bool(manage_transaction)
        now_dt = now or utc_now()
        try:
            existing = db.execute(
                select(HappyClubMatch.id).where(HappyClubMatch.id == self.match_id)
            ).scalar_one_or_none()
            if existing is not None:
                self._finalized = True
                self._persisted = True
                if self.state == MatchState.FINISHED and self.result is None:
                    self._compute_result()
                return self._persistence_payload()
            if self.state == MatchState.FINISHED and self.result is None:
                self._compute_result()

            started_s = self.started_at if self.started_at is not None else self.now_s
            ended_s = self.ended_at if self.ended_at is not None else self.now_s
            if ended_s < started_s:
                ended_s = started_s
            sim_started = float(started_s)
            sim_ended = float(ended_s)
            duration_ms = max(0, int(round((sim_ended - sim_started) * 1000)))
            if started_wall_s is not None:
                wall_started = float(started_wall_s)
                wall_ended = (
                    float(ended_wall_s)
                    if ended_wall_s is not None
                    else wall_started + (sim_ended - sim_started)
                )
            else:
                # Engine now_s is relative elapsed time (often starts at 0.0). Persisting
                # it as a unix timestamp would produce invalid 1970-era calendar times.
                # Treat small/non-unix magnitudes as relative and anchor to now_dt.
                if sim_ended < 946684800:  # 2000-01-01 unix seconds
                    end_ref = now_dt
                    wall_ended = end_ref.timestamp()
                    wall_started = wall_ended - (sim_ended - sim_started)
                else:
                    wall_started = sim_started
                    wall_ended = sim_ended
            if wall_ended < wall_started:
                wall_ended = wall_started
            started_dt = datetime.fromtimestamp(wall_started, tz=timezone.utc)
            ended_dt = datetime.fromtimestamp(wall_ended, tz=timezone.utc)

            placements = self.result.placements if self.result else []
            winners = [p for p in placements if p["placement"] == 1]
            result_summary = {
                "match_id": self.match_id,
                "room_code": self.room_code,
                "game_id": HC_GAME_ID,
                "game_type": HC_GAME_TYPE_COLOR_RUSH,
                "state": self.state.value,
                "rounds_completed": min(
                    self.round_number if self.round_number else 0, HC_CR_ROUNDS
                ),
                "placements": placements,
                "cancel_reason": self.cancel_reason,
            }
            match = HappyClubMatch(
                id=self.match_id,
                room_code=self.room_code[:16],
                game_type=HC_GAME_TYPE_COLOR_RUSH,
                host_subject_id=self.host_subject_id[:36],
                status=self.state.value,
                player_count=len(self.players),
                started_at=started_dt,
                ended_at=ended_dt,
                duration_ms=duration_ms,
                config_version=CONFIG_VERSION,
                seed=None,
                result_summary=result_summary,
                created_at=now_dt,
            )
            db.add(match)
            db.flush()

            shared_winner_count = len(winners)
            for placement in placements:
                outcome = self._outcome_for_placement(
                    int(placement["placement"]), shared_winner_count
                )
                player = self.players.get(placement["player_id"])
                stats = {
                    "rounds_survived_flags": list(player.rounds_survived) if player else [],
                }
                db.add(
                    HappyClubMatchPlayer(
                        match_id=self.match_id,
                        subject_id=str(placement["player_id"])[:36],
                        display_name_snapshot=str(placement["display_name"])[:80],
                        is_guest=bool(placement.get("is_guest", False)),
                        score=int(placement["score"]),
                        placement=int(placement["placement"]),
                        outcome=outcome,
                        safe_rounds=int(placement["safe_rounds"]),
                        stats=stats,
                        connected_end_state=str(placement.get("connected_end_state", "unknown"))[
                            :24
                        ],
                        created_at=now_dt,
                    )
                )
            if manage_transaction:
                db.commit()
                self._finalized = True
                self._persisted = True
                return self._persistence_payload()
            db.flush()
            # Caller owns commit boundary and must mark persisted only after successful commit.
            self._finalized = False
            self._persisted = False
            return self._persistence_payload()
        except Exception:
            if manage_transaction:
                try:
                    db.rollback()
                except Exception:
                    pass
            self._finalized = False
            self._persisted = False
            raise
        finally:
            if close_db:
                try:
                    db.close()
                except Exception:
                    pass

    def _persistence_payload(self) -> dict[str, Any]:
        return {
            "persisted": self._persisted,
            "match_id": self.match_id,
            "state": self.state.value,
            "result": None
            if self.result is None
            else {
                "placements": self.result.placements,
                "summary": self.result.summary,
            },
        }

    def get_state_snapshot(self) -> dict[str, Any]:
        """Serializable snapshot for transport integration/tests (no persistence side effects)."""
        return {
            "match_id": self.match_id,
            "room_code": self.room_code,
            "host_subject_id": self.host_subject_id,
            "state": self.state.value,
            "round_number": self.round_number,
            "now_s": self.now_s,
            "state_ends_at": self.state_ends_at,
            "current_round": None
            if self.current_round is None
            else {
                "round_number": self.current_round.round_number,
                "safe_color": self.current_round.safe_color,
                "resolved": self.current_round.resolved,
            },
            "players": [p.to_public_dict() for p in self.players.values()],
            "result": None if self.result is None else self.result.placements,
            "cancel_reason": self.cancel_reason,
        }
