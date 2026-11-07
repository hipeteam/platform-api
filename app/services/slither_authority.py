"""Server-side Slither movement checks and death confirmation.

Clients still simulate food and bots. Player death that other clients must
honor, and the score receipt written to the career table, come from here.
"""

from __future__ import annotations

import secrets
import time
from dataclasses import dataclass, field
from typing import Any

WORLD_SIZE = 3000
WALL_MARGIN = 14
WALL_CONFIRM_MARGIN = 28
HEAD_RADIUS = 14
MAX_SEGMENTS = 48
SHIELD_SECONDS = 2.5
MAX_SPEED_PER_SEC = 520.0
SPEED_SLACK = 40.0
START_SCORE = 160
MAX_SCORE_PER_SEC = 900
KILL_BONUS = 250
HEAD_ON_RATIO = 0.85


@dataclass
class DeathReceipt:
    player_id: str
    player_name: str
    score: int
    kills: int
    length: int = 16
    was_top1: bool = False
    used: bool = False


@dataclass
class SlitherSession:
    player_id: str
    name: str
    skin_id: str
    room_id: str
    alive: bool = True
    x: float | None = None
    y: float | None = None
    segments: list[tuple[float, float]] = field(default_factory=list)
    score: int = START_SCORE
    kills: int = 0
    last_at: float | None = None
    shield_until: float = 0.0


@dataclass
class DeathEvent:
    victim_id: str
    killer_id: str
    killer_name: str
    victim_name: str
    reason: str
    skin_id: str
    x: float
    y: float
    segments: list[dict[str, float]]
    receipt: str
    score: int
    kills: int

    def as_message(self) -> dict[str, Any]:
        return {
            "type": "SNAKE_DIED",
            "data": {
                "id": self.victim_id,
                "serverVerified": True,
                "reason": self.reason,
                "killerId": self.killer_id,
                "killerName": self.killer_name,
                "victimName": self.victim_name,
                "skinId": self.skin_id,
                "x": self.x,
                "y": self.y,
                "segments": self.segments,
            },
        }


def _segment_radius(index: int, length: int) -> float:
    if index == 0:
        return float(HEAD_RADIUS)
    return max(7.0, 13 - (index / max(length, 1)) * 4)


def head_hits_body(head_x: float, head_y: float, segments: list[tuple[float, float]]) -> bool:
    length = len(segments)
    for index in range(1, length):
        sx, sy = segments[index]
        limit = HEAD_RADIUS + _segment_radius(index, length)
        dx = head_x - sx
        dy = head_y - sy
        if dx * dx + dy * dy < limit * limit:
            return True
    return False


def heads_overlap(ax: float, ay: float, bx: float, by: float) -> bool:
    dx = ax - bx
    dy = ay - by
    limit = HEAD_RADIUS * 2
    return dx * dx + dy * dy < limit * limit


def near_wall(x: float, y: float, margin: float = WALL_CONFIRM_MARGIN) -> bool:
    return x <= margin or y <= margin or x >= WORLD_SIZE - margin or y >= WORLD_SIZE - margin


def resolve_head_on(attacker_score: int, defender_score: int) -> tuple[bool, bool]:
    if attacker_score < defender_score * HEAD_ON_RATIO:
        return True, False
    if defender_score < attacker_score * HEAD_ON_RATIO:
        return False, True
    return True, True


class SlitherAuthority:
    def __init__(self) -> None:
        self.sessions: dict[str, SlitherSession] = {}
        self.receipts: dict[str, DeathReceipt] = {}

    def connect(self, player_id: str, name: str, skin_id: str, room_id: str, now: float | None = None) -> None:
        clock = time.monotonic() if now is None else now
        self.sessions[player_id] = SlitherSession(
            player_id=player_id,
            name=name,
            skin_id=skin_id,
            room_id=room_id,
            shield_until=clock + SHIELD_SECONDS,
            last_at=clock,
        )

    def disconnect(self, player_id: str) -> None:
        self.sessions.pop(player_id, None)

    def issue_receipt(
        self,
        player_id: str,
        player_name: str,
        score: int,
        kills: int,
        length: int = 16,
        was_top1: bool = False,
    ) -> str:
        token = secrets.token_urlsafe(24)
        self.receipts[token] = DeathReceipt(
            player_id=player_id,
            player_name=player_name.strip(),
            score=max(0, min(500_000, int(score))),
            kills=max(0, min(500, int(kills))),
            length=max(5, min(MAX_SEGMENTS, int(length))),
            was_top1=bool(was_top1),
        )
        return token

    def take_receipt(self, player_id: str, player_name: str, token: str) -> DeathReceipt | None:
        receipt = self.receipts.get(token)
        if receipt is None or receipt.used:
            return None
        if receipt.player_id != player_id or receipt.player_name != player_name.strip():
            return None
        receipt.used = True
        return receipt

    def apply_snapshot(
        self,
        player_id: str,
        data: dict[str, Any],
        other_ids: list[str],
        now: float | None = None,
    ) -> list[DeathEvent]:
        session = self.sessions.get(player_id)
        if session is None:
            return []
        clock = time.monotonic() if now is None else now
        respawn = bool(data.get("respawn"))
        if not session.alive and not respawn:
            return []

        point = _read_point(data.get("x"), data.get("y"))
        if point is None:
            return []
        x, y = point
        if respawn:
            session.alive = True
            session.kills = 0
            session.score = START_SCORE
            session.shield_until = clock + SHIELD_SECONDS
        elif session.x is not None and session.y is not None and session.last_at is not None:
            elapsed = max(0.0, clock - session.last_at)
            allowed = MAX_SPEED_PER_SEC * max(elapsed, 0.05) + SPEED_SLACK
            dx = x - session.x
            dy = y - session.y
            if dx * dx + dy * dy > allowed * allowed:
                return []

        reported_score = _read_int(data.get("score"), session.score)
        if respawn:
            session.score = START_SCORE
        else:
            elapsed = 0.05 if session.last_at is None else max(0.05, clock - session.last_at)
            cap = session.score + int(MAX_SCORE_PER_SEC * elapsed)
            if reported_score < session.score:
                session.score = reported_score
            else:
                session.score = min(reported_score, cap)

        session.x = x
        session.y = y
        session.segments = _read_segments(data.get("segments"), x, y)
        session.last_at = clock
        if isinstance(data.get("name"), str) and data["name"].strip():
            session.name = data["name"].strip()[:60]
        if isinstance(data.get("skinId"), str) and data["skinId"].strip():
            session.skin_id = data["skinId"].strip()[:50]

        events: list[DeathEvent] = []
        if session.alive and clock >= session.shield_until and near_wall(x, y, WALL_MARGIN):
            event = self._confirm(session, "barrier_wall", "Rào Chắn Năng Lượng", "wall")
            if event:
                events.append(event)
            return events

        if not session.alive or clock < session.shield_until:
            return events

        for other_id in other_ids:
            other = self.sessions.get(other_id)
            if other is None or other.player_id == player_id or not other.alive:
                continue
            if other.room_id != session.room_id or other.x is None or other.y is None:
                continue
            if clock < other.shield_until:
                continue
            events.extend(self._collide(session, other, clock))
            if not session.alive:
                break
        return events

    def apply_client_death(self, player_id: str, data: dict[str, Any]) -> DeathEvent | None:
        session = self.sessions.get(player_id)
        if session is None or not session.alive or time.monotonic() < session.shield_until:
            return None
        reason = str(data.get("reason") or "")
        if reason == "wall":
            point = _read_point(data.get("x"), data.get("y"))
            confirmed = point is not None and near_wall(point[0], point[1])
            if not confirmed and session.x is not None and session.y is not None:
                confirmed = near_wall(session.x, session.y)
            if not confirmed:
                return None
            if point is not None:
                session.x, session.y = point
            return self._confirm(session, "barrier_wall", "Rào Chắn Năng Lượng", "wall")
        if reason in {"self", "self_collision", "bot"}:
            return self._confirm(session, session.player_id, session.name, "self")
        return None

    def _collide(self, attacker: SlitherSession, defender: SlitherSession, now: float) -> list[DeathEvent]:
        if attacker.x is None or attacker.y is None or defender.x is None or defender.y is None:
            return []
        if now < attacker.shield_until:
            return []
        events: list[DeathEvent] = []
        overlap = heads_overlap(attacker.x, attacker.y, defender.x, defender.y)
        if overlap and now >= defender.shield_until:
            attacker_dies, defender_dies = resolve_head_on(attacker.score, defender.score)
            if attacker_dies and defender.alive:
                defender.kills += 1
                defender.score += KILL_BONUS
            if defender_dies and attacker.alive:
                attacker.kills += 1
                attacker.score += KILL_BONUS
            if attacker_dies:
                event = self._confirm(attacker, defender.player_id, defender.name, "player")
                if event:
                    events.append(event)
            if defender_dies and defender.alive:
                event = self._confirm(defender, attacker.player_id, attacker.name, "player")
                if event:
                    events.append(event)
            return events

        if head_hits_body(attacker.x, attacker.y, defender.segments):
            defender.kills += 1
            defender.score += KILL_BONUS
            event = self._confirm(attacker, defender.player_id, defender.name, "player")
            if event:
                events.append(event)
            else:
                defender.kills -= 1
                defender.score -= KILL_BONUS
        return events

    def _confirm(self, victim: SlitherSession, killer_id: str, killer_name: str, reason: str) -> DeathEvent | None:
        if not victim.alive or victim.x is None or victim.y is None:
            return None
        victim.alive = False
        token = self.issue_receipt(
            victim.player_id,
            victim.name,
            victim.score,
            victim.kills,
            len(victim.segments),
        )
        return DeathEvent(
            victim_id=victim.player_id,
            killer_id=killer_id,
            killer_name=killer_name,
            victim_name=victim.name,
            reason=reason,
            skin_id=victim.skin_id,
            x=victim.x,
            y=victim.y,
            segments=[{"x": sx, "y": sy} for sx, sy in victim.segments],
            receipt=token,
            score=victim.score,
            kills=victim.kills,
        )


def _read_int(value: Any, fallback: int) -> int:
    try:
        return int(value)
    except (TypeError, ValueError):
        return fallback


def _read_point(x_value: Any, y_value: Any) -> tuple[float, float] | None:
    try:
        x = float(x_value)
        y = float(y_value)
    except (TypeError, ValueError):
        return None
    if x < -50 or y < -50 or x > WORLD_SIZE + 50 or y > WORLD_SIZE + 50:
        return None
    return x, y


def _read_segments(raw: Any, head_x: float, head_y: float) -> list[tuple[float, float]]:
    points: list[tuple[float, float]] = []
    if isinstance(raw, list):
        for item in raw[:MAX_SEGMENTS]:
            if not isinstance(item, dict):
                continue
            point = _read_point(item.get("x"), item.get("y"))
            if point is not None:
                points.append(point)
    if not points:
        return [(head_x, head_y)]
    points[0] = (head_x, head_y)
    return points
