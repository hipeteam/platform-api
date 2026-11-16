"""Server-authoritative Plushie Knockout engine (v2).

Deterministic, transport-independent gameplay core for Happy Club Plushie Knockout.
All match state, movement, physics, knockback, ledge-grab, arena shrink, scoring,
and result finalization are owned by the server. Time is injectable for tests.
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
    HC_GAME_ID,
    HC_GAME_TYPE_PLUSHIE_KNOCKOUT,
    HC_MAX_PLAYERS,
    HC_MIN_PLAYERS,
    HC_PK_ARENA_MIN_RADIUS,
    HC_PK_ARENA_START_RADIUS,
    HC_PK_ARENA_SHRINK_INTERVAL_S,
    HC_PK_DIZZY_DURATION_S,
    HC_PK_KNOCKBACK_BASE,
    HC_PK_LEDGE_GRACE_S,
    HC_PK_MAX_STAMINA,
    HC_PK_ROUNDS,
    HC_PK_STAMINA_COST_DASH,
    HC_PK_STAMINA_COST_GRAB,
    HC_PK_STAMINA_COST_SLAP,
    HC_PK_STAMINA_REGEN_PER_S,
    HC_RECONNECT_GRACE_S,
)


class MatchState(str, Enum):
    WAITING = "WAITING"
    COUNTDOWN = "COUNTDOWN"
    ROUND_START = "ROUND_START"
    PLAYING = "PLAYING"
    LEDGE_GRACE = "LEDGE_GRACE"
    ROUND_END = "ROUND_END"
    INTER_ROUND = "INTER_ROUND"
    FINISHED = "FINISHED"
    CANCELLED = "CANCELLED"


TERMINAL_STATES = {MatchState.FINISHED, MatchState.CANCELLED}
CONFIG_VERSION = "plushie-knockout-v1"
WORLD_WIDTH = 2000.0
WORLD_HEIGHT = 2000.0
BASE_SPEED = 180.0
DASH_SPEED_MULTIPLIER = 2.5
DASH_DURATION_S = 0.3
SLAP_RANGE = 120.0
SLAP_KNOCKBACK = 300.0
GRAB_RANGE = 100.0
KNOCKBACK_RESISTANCE = 0.95
FRICTION = 0.92


def utc_now() -> datetime:
    return datetime.now(timezone.utc)


def clamp(value: float, lower: float, upper: float) -> float:
    return max(lower, min(upper, value))


def vec_length(x: float, y: float) -> float:
    return math.hypot(x, y)


def vec_normalize(x: float, y: float) -> tuple[float, float]:
    length = vec_length(x, y)
    if length == 0:
        return 0.0, 0.0
    return x / length, y / length


@dataclass(frozen=True)
class PKInput:
    player_id: str
    action: str
    dx: float = 0.0
    dy: float = 0.0
    dz: float = 0.0
    target_player_id: str | None = None
    emote_id: str | None = None

    @classmethod
    def from_payload(cls, payload: dict[str, Any], *, expected_player_id: str) -> "PKInput":
        if not isinstance(payload, dict):
            raise ValueError("Input payload must be an object")
        raw_player = payload.get("player_id", payload.get("playerId", expected_player_id))
        if raw_player != expected_player_id:
            raise ValueError("Input player identity mismatch")
        action = payload.get("action", "move")
        dx = payload.get("dx", 0.0)
        dy = payload.get("dy", 0.0)
        dz = payload.get("dz", 0.0)
        target = payload.get("target_player_id", payload.get("targetPlayerId"))
        emote = payload.get("emote_id", payload.get("emoteId"))
        try:
            dx_f = float(dx)
            dy_f = float(dy)
            dz_f = float(dz)
        except (TypeError, ValueError) as exc:
            raise ValueError("Input direction must be numeric") from exc
        if not all(math.isfinite(v) for v in (dx_f, dy_f, dz_f)):
            raise ValueError("Input direction must be finite")
        mag = math.hypot(dx_f, dy_f)
        if mag > 1.0:
            dx_f /= mag
            dy_f /= mag
        return cls(
            player_id=expected_player_id,
            action=action,
            dx=dx_f,
            dy=dy_f,
            dz=dz_f,
            target_player_id=str(target) if target else None,
            emote_id=str(emote) if emote else None,
        )


@dataclass
class PKPlayer:
    player_id: str
    display_name: str
    is_guest: bool = False
    is_host: bool = False
    x: float = 0.0
    y: float = 0.0
    z: float = 0.0
    vx: float = 0.0
    vy: float = 0.0
    vz: float = 0.0
    score: int = 0
    stamina: float = HC_PK_MAX_STAMINA
    max_stamina: float = HC_PK_MAX_STAMINA
    action_state: str = "idle"
    held_item: str = "none"
    dizzy_until: float = 0.0
    team_id: int | None = None
    connected: bool = True
    disconnected_at: float | None = None
    grace_expired: bool = False
    rounds_survived: list[bool] = field(default_factory=list)
    knockouts: int = 0
    times_knocked_out: int = 0
    dash_cooldown: float = 0.0
    slap_cooldown: float = 0.0
    grab_cooldown: float = 0.0
    dash_active: bool = False
    dash_ends_at: float = 0.0
    input_dx: float = 0.0
    input_dy: float = 0.0
    input_action: str = "move"

    def to_public_dict(self) -> dict[str, Any]:
        return {
            "player_id": self.player_id,
            "display_name": self.display_name,
            "is_guest": self.is_guest,
            "is_host": self.is_host,
            "x": round(self.x, 4),
            "y": round(self.y, 4),
            "z": round(self.z, 4),
            "vx": round(self.vx, 4),
            "vy": round(self.vy, 4),
            "vz": round(self.vz, 4),
            "score": self.score,
            "stamina": round(self.stamina, 2),
            "max_stamina": self.max_stamina,
            "action_state": self.action_state,
            "held_item": self.held_item,
            "dizzy_until": round(self.dizzy_until, 4),
            "team_id": self.team_id,
            "connected": self.connected,
            "grace_expired": self.grace_expired,
            "knockouts": self.knockouts,
            "times_knocked_out": self.times_knocked_out,
        }


@dataclass
class PKRound:
    round_number: int
    arena_center_x: float = 0.0
    arena_center_y: float = 0.0
    arena_radius: float = HC_PK_ARENA_START_RADIUS
    alive_players: list[str] = field(default_factory=list)
    resolved: bool = False
    resolved_at: float | None = None
    winner: str | None = None


@dataclass
class PKResult:
    match_id: str
    placements: list[dict[str, Any]]
    final_scores: dict[str, int]
    knockouts: dict[str, int]
    times_knocked_out: dict[str, int]
    summary: dict[str, Any]


class PlushieKnockoutEngine:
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
        self.players: dict[str, PKPlayer] = {p.player_id: p for p in normalized}
        self._validate_player_count()
        self._assign_spawn_positions()

        self.state = MatchState.WAITING
        self.round_number = 0
        self.current_round: PKRound | None = None
        self.state_started_at = self.now_s
        self.state_ends_at = self.now_s
        self.started_at: float | None = None
        self.ended_at: float | None = None
        self.result: PKResult | None = None
        self.cancel_reason: str | None = None
        self._finalized = False
        self._persisted = False
        self._events: list[dict[str, Any]] = []
        self._next_shrink_at = 0.0

    @staticmethod
    def _normalize_players(players: Iterable[dict[str, Any]]) -> list[PKPlayer]:
        out: list[PKPlayer] = []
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
                PKPlayer(
                    player_id=pid,
                    display_name=name,
                    is_guest=is_guest,
                    is_host=is_host,
                )
            )
        return out

    def _validate_player_count(self) -> None:
        count = len(self.players)
        if count < HC_MIN_PLAYERS or count > HC_MAX_PLAYERS:
            raise ValueError("Player count must be between 2 and 10")

    def _assign_spawn_positions(self) -> None:
        players = list(self.players.values())
        n = max(1, len(players))
        for idx, player in enumerate(players):
            angle = (2.0 * math.pi * idx) / n
            radius = HC_PK_ARENA_START_RADIUS * 0.5
            player.x = HC_PK_ARENA_START_RADIUS + radius * math.cos(angle)
            player.y = HC_PK_ARENA_START_RADIUS + radius * math.sin(angle)
            player.z = 0.0

    @property
    def is_terminal(self) -> bool:
        return self.state in TERMINAL_STATES

    @property
    def events(self) -> list[dict[str, Any]]:
        return list(self._events)

    def _emit(self, event_type: str, **payload: Any) -> None:
        self._events.append({"type": event_type, "now_s": self.now_s, **payload})

    def start(self, now_s: float | None = None) -> None:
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
        return len([p for p in self.players.values() if p.connected and not p.grace_expired])

    def _enter_state(self, state: MatchState) -> None:
        self.state = state
        self.state_started_at = self.now_s
        if state == MatchState.COUNTDOWN:
            self.state_ends_at = self.now_s + 3.0
            self.current_round = PKRound(round_number=self.round_number)
            self._clear_inputs()
        elif state == MatchState.ROUND_START:
            self._prepare_round()
            self.state_ends_at = self.now_s + 2.0
        elif state == MatchState.PLAYING:
            self.state_ends_at = self.now_s + 120.0
            self._next_shrink_at = self.now_s + HC_PK_ARENA_SHRINK_INTERVAL_S
        elif state == MatchState.LEDGE_GRACE:
            self.state_ends_at = self.now_s + HC_PK_LEDGE_GRACE_S
        elif state == MatchState.ROUND_END:
            self.state_ends_at = self.now_s + 3.0
            self._clear_inputs()
        elif state == MatchState.INTER_ROUND:
            self.state_ends_at = self.now_s + 3.0
            self._clear_inputs()
        elif state in (MatchState.FINISHED, MatchState.CANCELLED):
            self.state_ends_at = self.now_s
            self.ended_at = self.now_s
        self._emit("phase_changed", state=self.state.value, round_number=self.round_number, ends_at=self.state_ends_at)

    def _prepare_round(self) -> None:
        if self.current_round is None or self.current_round.round_number != self.round_number:
            self.current_round = PKRound(round_number=self.round_number)
        alive = [p for p in self.players.values() if p.connected and not p.grace_expired]
        self.current_round.arena_center_x = WORLD_WIDTH / 2.0
        self.current_round.arena_center_y = WORLD_HEIGHT / 2.0
        self.current_round.arena_radius = HC_PK_ARENA_START_RADIUS
        self.current_round.alive_players = [p.player_id for p in alive]
        self.current_round.resolved = False
        self.current_round.resolved_at = None
        self.current_round.winner = None
        for player in alive:
            player.x = self.current_round.arena_center_x
            player.y = self.current_round.arena_center_y
            player.z = 0.0
            player.vx = 0.0
            player.vy = 0.0
            player.vz = 0.0
            player.stamina = player.max_stamina
            player.action_state = "idle"
            player.held_item = "none"
            player.dizzy_until = 0.0
        self._emit("round_started", round_number=self.round_number, alive=len(alive))

    def _clear_inputs(self) -> None:
        for player in self.players.values():
            player.input_dx = 0.0
            player.input_dy = 0.0
            player.input_action = "move"

    def apply_input(self, player_id: str, payload: dict[str, Any], now_s: float | None = None) -> bool:
        if now_s is not None:
            self.advance_to(now_s)
        if self.state != MatchState.PLAYING:
            return False
        player = self.players.get(str(player_id))
        if player is None:
            return False
        if self._is_movement_blocked(player):
            return False
        try:
            inp = PKInput.from_payload(payload, expected_player_id=player.player_id)
        except ValueError:
            return False
        player.input_dx = inp.dx
        player.input_dy = inp.dy
        player.input_action = inp.action
        if inp.action == "dash":
            return self._try_dash(player)
        elif inp.action == "slap":
            return self._try_slap(player, inp.target_player_id)
        elif inp.action == "grab":
            return self._try_grab(player, inp.target_player_id)
        elif inp.action == "emote":
            self._emit("emote_played", player_id=player.player_id, emote_id=inp.emote_id)
            return True
        return True

    def _try_dash(self, player: PKPlayer) -> bool:
        if player.stamina < HC_PK_STAMINA_COST_DASH:
            return False
        if player.dash_cooldown > 0:
            return False
        if player.dash_active:
            return False
        player.stamina -= HC_PK_STAMINA_COST_DASH
        player.dash_active = True
        player.dash_ends_at = self.now_s + DASH_DURATION_S
        player.dash_cooldown = 1.0
        player.action_state = "dashing"
        self._emit("dash_used", player_id=player.player_id, stamina=player.stamina)
        return True

    def _try_slap(self, player: PKPlayer, target_id: str | None) -> bool:
        if target_id is None:
            return False
        if player.stamina < HC_PK_STAMINA_COST_SLAP:
            return False
        if player.slap_cooldown > 0:
            return False
        target = self.players.get(target_id)
        if target is None or not target.connected or target.grace_expired:
            return False
        if target.player_id == player.player_id:
            return False
        dx = target.x - player.x
        dy = target.y - player.y
        dist = math.hypot(dx, dy)
        if dist > SLAP_RANGE:
            return False
        player.stamina -= HC_PK_STAMINA_COST_SLAP
        player.slap_cooldown = 0.5
        player.action_state = "slapping"
        nx, ny = vec_normalize(dx, dy)
        knockback_x = nx * SLAP_KNOCKBACK
        knockback_y = ny * SLAP_KNOCKBACK
        target.vx += knockback_x
        target.vy += knockback_y
        target.action_state = "dizzy"
        target.dizzy_until = self.now_s + HC_PK_DIZZY_DURATION_S
        self._emit("slap_applied", attacker=player.player_id, target=target.player_id, knockback_x=knockback_x, knockback_y=knockback_y)
        return True

    def _try_grab(self, player: PKPlayer, target_id: str | None) -> bool:
        if target_id is None:
            return False
        if player.stamina < HC_PK_STAMINA_COST_GRAB:
            return False
        if player.grab_cooldown > 0:
            return False
        target = self.players.get(target_id)
        if target is None or not target.connected or target.grace_expired:
            return False
        if target.player_id == player.player_id:
            return False
        dx = target.x - player.x
        dy = target.y - player.y
        dist = math.hypot(dx, dy)
        if dist > GRAB_RANGE:
            return False
        player.stamina -= HC_PK_STAMINA_COST_GRAB
        player.grab_cooldown = 1.0
        player.action_state = "grabbing"
        target.action_state = "dizzy"
        target.dizzy_until = self.now_s + HC_PK_DIZZY_DURATION_S
        nx, ny = vec_normalize(dx, dy)
        grab_knockback = HC_PK_KNOCKBACK_BASE * 0.5
        target.vx += nx * grab_knockback
        target.vy += ny * grab_knockback
        self._emit("grab_applied", attacker=player.player_id, target=target.player_id)
        return True

    def clear_input(self, player_id: str) -> None:
        player = self.players.get(str(player_id))
        if player is not None:
            player.input_dx = 0.0
            player.input_dy = 0.0
            player.input_action = "move"

    def set_connected(self, player_id: str, connected: bool, now_s: float | None = None) -> bool:
        if now_s is not None:
            self.advance_to(now_s)
        else:
            self._update_disconnect_grace()
        player = self.players.get(str(player_id))
        if player is None or self.is_terminal:
            return False
        if connected:
            if self._is_grace_expired(player, now_s=self.now_s):
                player.grace_expired = True
                player.connected = True
                player.disconnected_at = None
                player.input_dx = 0.0
                player.input_dy = 0.0
                return True
            player.connected = True
            player.disconnected_at = None
            player.grace_expired = False
            return True
        if not player.connected and player.disconnected_at is not None:
            return True
        player.connected = False
        player.disconnected_at = self.now_s
        player.input_dx = 0.0
        player.input_dy = 0.0
        return True

    def _is_movement_blocked(self, player: PKPlayer) -> bool:
        if self.state != MatchState.PLAYING:
            return True
        if player.grace_expired:
            return True
        if not player.connected:
            return True
        if player.dizzy_until > self.now_s:
            return True
        return False

    def _grace_elapsed_s(self, player: PKPlayer, now_s: float | None = None) -> float | None:
        if player.disconnected_at is None:
            return None
        ref = self.now_s if now_s is None else float(now_s)
        return ref - player.disconnected_at

    def _is_grace_expired(self, player: PKPlayer, now_s: float | None = None) -> bool:
        if player.grace_expired:
            return True
        elapsed = self._grace_elapsed_s(player, now_s=now_s)
        if elapsed is None:
            return False
        return elapsed >= HC_RECONNECT_GRACE_S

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
        target = float(target_now_s)
        if target < self.now_s:
            return
        for _ in range(1000):
            self._update_disconnect_grace()
            if self.is_terminal or self.state == MatchState.WAITING:
                self.now_s = target
                self._update_disconnect_grace()
                return
            if target < self.state_ends_at:
                self._integrate_physics(target - self.now_s)
                self.now_s = target
                self._update_disconnect_grace()
                return
            dt = max(0.0, self.state_ends_at - self.now_s)
            self._integrate_physics(dt)
            self.now_s = self.state_ends_at
            self._update_disconnect_grace()
            self._on_phase_boundary()
        self.now_s = target

    def tick(self, dt_s: float) -> None:
        if dt_s < 0:
            return
        self.advance_to(self.now_s + float(dt_s))

    def _integrate_physics(self, dt_s: float) -> None:
        if dt_s <= 0.0 or self.state != MatchState.PLAYING:
            return
        if self.current_round is None:
            return

        arena_cx = self.current_round.arena_center_x
        arena_cy = self.current_round.arena_center_y
        arena_r = self.current_round.arena_radius

        for player in self.players.values():
            if self._is_movement_blocked(player):
                player.vx *= FRICTION
                player.vy *= FRICTION
                continue

            if player.dash_active:
                speed = BASE_SPEED * DASH_SPEED_MULTIPLIER
                if self.now_s >= player.dash_ends_at:
                    player.dash_active = False
                    player.action_state = "idle"
            else:
                speed = BASE_SPEED

            if player.input_action == "move" and (player.input_dx != 0.0 or player.input_dy != 0.0):
                player.vx += player.input_dx * speed * dt_s
                player.vy += player.input_dy * speed * dt_s
                player.action_state = "moving"

            player.vx *= FRICTION
            player.vy *= FRICTION

            max_vel = BASE_SPEED * 2.0
            vel = math.hypot(player.vx, player.vy)
            if vel > max_vel:
                player.vx = player.vx / vel * max_vel
                player.vy = player.vy / vel * max_vel

            player.x += player.vx * dt_s
            player.y += player.vy * dt_s

            dx = player.x - arena_cx
            dy = player.y - arena_cy
            dist = math.hypot(dx, dy)
            if dist > arena_r:
                if dist > 0:
                    nx, ny = dx / dist, dy / dist
                    player.x = arena_cx + nx * arena_r
                    player.y = arena_cy + ny * arena_r
                    dot = player.vx * nx + player.vy * ny
                    if dot > 0:
                        player.vx -= dot * nx * KNOCKBACK_RESISTANCE
                        player.vy -= dot * ny * KNOCKBACK_RESISTANCE
                        self._check_ledge_grab(player, nx, ny)
                else:
                    player.x = arena_cx
                    player.y = arena_cy

            player.x = clamp(player.x, 0.0, WORLD_WIDTH)
            player.y = clamp(player.y, 0.0, WORLD_HEIGHT)

        self._update_cooldowns(dt_s)
        self._regen_stamina(dt_s)
        self._check_arena_shrink()
        self._check_eliminations()

    def _update_cooldowns(self, dt_s: float) -> None:
        for player in self.players.values():
            if player.dash_cooldown > 0:
                player.dash_cooldown = max(0.0, player.dash_cooldown - dt_s)
            if player.slap_cooldown > 0:
                player.slap_cooldown = max(0.0, player.slap_cooldown - dt_s)
            if player.grab_cooldown > 0:
                player.grab_cooldown = max(0.0, player.grab_cooldown - dt_s)

    def _regen_stamina(self, dt_s: float) -> None:
        for player in self.players.values():
            if player.stamina < player.max_stamina:
                player.stamina = min(player.max_stamina, player.stamina + HC_PK_STAMINA_REGEN_PER_S * dt_s)

    def _check_arena_shrink(self) -> None:
        if self.current_round is None:
            return
        if self.now_s >= self._next_shrink_at:
            old_radius = self.current_round.arena_radius
            new_radius = max(HC_PK_ARENA_MIN_RADIUS, old_radius * 0.85)
            self.current_round.arena_radius = new_radius
            self._next_shrink_at = self.now_s + HC_PK_ARENA_SHRINK_INTERVAL_S
            self._emit("arena_shrinking", old_radius=old_radius, new_radius=new_radius, round_number=self.round_number)

    def _check_ledge_grab(self, player: PKPlayer, nx: float, ny: float) -> None:
        if player.grace_expired or not player.connected:
            return
        player.action_state = "ledge_grab"
        self._emit("ledge_grab_prompt", player_id=player.player_id, nx=nx, ny=ny)

    def _check_eliminations(self) -> None:
        if self.current_round is None:
            return
        arena_cx = self.current_round.arena_center_x
        arena_cy = self.current_round.arena_center_y
        arena_r = self.current_round.arena_radius
        alive = []
        for player in self.players.values():
            if not player.connected or player.grace_expired:
                continue
            dx = player.x - arena_cx
            dy = player.y - arena_cy
            dist = math.hypot(dx, dy)
            if dist > arena_r + 50.0:
                player.times_knocked_out += 1
                if player.action_state == "ledge_grab":
                    player.x = arena_cx + (dx / dist) * arena_r
                    player.y = arena_cy + (dy / dist) * arena_r
                    player.vx = 0.0
                    player.vy = 0.0
                    player.action_state = "idle"
                    self._emit("ledge_grab_success", player_id=player.player_id)
                else:
                    self._emit("player_knocked_out", player_id=player.player_id, round_number=self.round_number)
                    continue
            alive.append(player.player_id)
        if self.current_round is not None:
            self.current_round.alive_players = alive

    def _on_phase_boundary(self) -> None:
        if self.is_terminal:
            return
        state = self.state
        if state == MatchState.COUNTDOWN:
            self._enter_state(MatchState.ROUND_START)
            return
        if state == MatchState.ROUND_START:
            self._enter_state(MatchState.PLAYING)
            return
        if state == MatchState.PLAYING:
            self._enter_state(MatchState.ROUND_END)
            return
        if state == MatchState.LEDGE_GRACE:
            self._enter_state(MatchState.PLAYING)
            return
        if state == MatchState.ROUND_END:
            self._resolve_round_once()
            alive_count = len(self.current_round.alive_players) if self.current_round else 0
            if alive_count <= 1 or self.round_number >= HC_PK_ROUNDS:
                self._finish_match()
            else:
                self._enter_state(MatchState.INTER_ROUND)
            return
        if state == MatchState.INTER_ROUND:
            self.round_number += 1
            self._enter_state(MatchState.ROUND_START)
            return
        if state == MatchState.WAITING:
            return

    def _resolve_round_once(self) -> None:
        if self.current_round is None or self.current_round.round_number != self.round_number:
            raise ValueError("No active round to resolve")
        if self.current_round.resolved:
            return
        alive = self.current_round.alive_players
        if len(alive) == 1:
            winner_id = alive[0]
            self.current_round.winner = winner_id
            winner = self.players[winner_id]
            winner.score += 10
            winner.knockouts += 1
        elif len(alive) == 0:
            pass
        self.current_round.resolved = True
        self.current_round.resolved_at = self.now_s
        self._emit("round_resolved", round_number=self.round_number, winner=self.current_round.winner, alive=alive)

    def cancel(self, reason: str = "CANCELLED") -> None:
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
        ranked = sorted(players, key=lambda p: (-p.score, -p.knockouts, p.player_id))
        placements: list[dict[str, Any]] = []
        place = 0
        prev_key = None
        for idx, p in enumerate(ranked, start=1):
            key = (p.score, p.knockouts)
            if key != prev_key:
                place = idx
                prev_key = key
            placements.append(
                {
                    "player_id": p.player_id,
                    "display_name": p.display_name,
                    "is_guest": p.is_guest,
                    "score": p.score,
                    "knockouts": p.knockouts,
                    "times_knocked_out": p.times_knocked_out,
                    "placement": place,
                    "connected_end_state": self._end_connection_state(p),
                }
            )
        self.result = PKResult(
            match_id=self.match_id,
            placements=placements,
            final_scores={p.player_id: p.score for p in players},
            knockouts={p.player_id: p.knockouts for p in players},
            times_knocked_out={p.player_id: p.times_knocked_out for p in players},
            summary={
                "rounds": HC_PK_ROUNDS,
                "player_count": len(players),
                "host_subject_id": self.host_subject_id,
                "room_code": self.room_code,
                "status": "FINISHED",
            },
        )

    @staticmethod
    def _end_connection_state(player: PKPlayer) -> str:
        if player.grace_expired:
            return "grace_expired"
        return "connected" if player.connected else "disconnected"

    def finalize_and_persist(
        self,
        db: Session | None = None,
        now: datetime | None = None,
        *,
        started_wall_s: float | None = None,
        ended_wall_s: float | None = None,
        manage_transaction: bool = True,
    ) -> dict[str, Any]:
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
                wall_ended = float(ended_wall_s) if ended_wall_s is not None else wall_started + (sim_ended - sim_started)
            else:
                if sim_ended < 946684800:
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
            result_summary = {
                "match_id": self.match_id,
                "room_code": self.room_code,
                "game_id": HC_GAME_ID,
                "game_type": HC_GAME_TYPE_PLUSHIE_KNOCKOUT,
                "state": self.state.value,
                "rounds_completed": min(self.round_number if self.round_number else 0, HC_PK_ROUNDS),
                "placements": placements,
                "cancel_reason": self.cancel_reason,
            }
            match = HappyClubMatch(
                id=self.match_id,
                room_code=self.room_code[:16],
                game_type=HC_GAME_TYPE_PLUSHIE_KNOCKOUT,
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

            for placement in placements:
                player = self.players.get(placement["player_id"])
                stats = {
                    "knockouts": placement.get("knockouts", 0),
                    "times_knocked_out": placement.get("times_knocked_out", 0),
                }
                outcome = "win" if placement["placement"] == 1 else "loss"
                db.add(
                    HappyClubMatchPlayer(
                        match_id=self.match_id,
                        subject_id=str(placement["player_id"])[:36],
                        display_name_snapshot=str(placement["display_name"])[:80],
                        is_guest=bool(placement.get("is_guest", False)),
                        score=int(placement["score"]),
                        placement=int(placement["placement"]),
                        outcome=outcome,
                        safe_rounds=int(placement.get("knockouts", 0)),
                        stats=stats,
                        connected_end_state=str(placement.get("connected_end_state", "unknown"))[:24],
                        created_at=now_dt,
                    )
                )
            if manage_transaction:
                db.commit()
                self._finalized = True
                self._persisted = True
                return self._persistence_payload()
            db.flush()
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
            "result": None if self.result is None else {"placements": self.result.placements, "summary": self.result.summary},
        }

    def get_state_snapshot(self) -> dict[str, Any]:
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
                "arena_center_x": self.current_round.arena_center_x,
                "arena_center_y": self.current_round.arena_center_y,
                "arena_radius": self.current_round.arena_radius,
                "alive_players": self.current_round.alive_players,
                "resolved": self.current_round.resolved,
            },
            "players": [p.to_public_dict() for p in self.players.values()],
            "result": None if self.result is None else self.result.placements,
            "cancel_reason": self.cancel_reason,
        }