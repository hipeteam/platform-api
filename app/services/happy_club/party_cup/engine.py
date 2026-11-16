"""Party Cup Orchestration Service (v2).

Manages multi-mode tournament flow: Color Rush -> Plushie Knockout -> Gummy Candy Rush.
Handles cumulative scoring, mode transitions, and champion determination.
"""

from __future__ import annotations

import asyncio
import uuid
from dataclasses import dataclass, field
from datetime import datetime, timezone
from enum import Enum
from typing import Any, Callable, Dict, List, Optional

from sqlalchemy import select
from sqlalchemy.orm import Session

from app.models.happy_club import HappyClubMatch, HappyClubMatchPlayer
from app.schemas.happy_club import (
    HC_GAME_ID,
    HC_GAME_TYPE_COLOR_RUSH,
    HC_GAME_TYPE_GUMMY_CANDY_RUSH,
    HC_GAME_TYPE_PLUSHIE_KNOCKOUT,
    HC_PC_MODES,
    HC_PC_POINTS_PER_PLACEMENT,
)
from app.services.happy_club.color_rush.engine import ColorRushEngine
from app.services.happy_club.gummy_candy_rush.engine import GummyCandyRushEngine
from app.services.happy_club.plushie_knockout.engine import PlushieKnockoutEngine


class PartyCupPhase(str, Enum):
    WAITING = "WAITING"
    MODE_RUNNING = "MODE_RUNNING"
    MODE_TRANSITION = "MODE_TRANSITION"
    COMPLETED = "COMPLETED"
    CANCELLED = "CANCELLED"


TERMINAL_PHASES = {PartyCupPhase.COMPLETED, PartyCupPhase.CANCELLED}
CONFIG_VERSION = "party-cup-v1"


def utc_now() -> datetime:
    return datetime.now(timezone.utc)


@dataclass
class PartyCupPlayer:
    player_id: str
    display_name: str
    is_guest: bool = False
    is_host: bool = False
    total_score: int = 0
    mode_scores: Dict[str, int] = field(default_factory=dict)


@dataclass
class PartyCupRoundResult:
    mode: str
    placements: List[Dict[str, Any]]
    winner: Optional[str] = None


@dataclass
class PartyCupResult:
    party_cup_id: str
    room_code: str
    champion: Optional[str] = None
    placements: List[Dict[str, Any]] = field(default_factory=list)
    round_results: List[PartyCupRoundResult] = field(default_factory=list)
    summary: Dict[str, Any] = field(default_factory=dict)


class PartyCupEngine:
    """Orchestrates a 3-mode Party Cup tournament."""

    def __init__(
        self,
        *,
        party_cup_id: str | None = None,
        room_code: str,
        host_subject_id: str,
        players: List[Dict[str, Any]],
        now_s: float = 0.0,
        rng: Any = None,
        db_session_factory: Callable[[], Session] | None = None,
    ) -> None:
        self.party_cup_id = party_cup_id or str(uuid.uuid4())
        self.room_code = str(room_code)
        self.host_subject_id = str(host_subject_id)
        self.now_s = float(now_s)
        self.rng = rng or __import__('random').Random()
        self.db_session_factory = db_session_factory

        self.players: Dict[str, PartyCupPlayer] = {
            p["player_id"]: PartyCupPlayer(
                player_id=p["player_id"],
                display_name=p.get("display_name", p["player_id"]),
                is_guest=p.get("is_guest", False),
                is_host=p.get("is_host", False),
            )
            for p in players
        }

        self.phase = PartyCupPhase.WAITING
        self.current_mode_index = 0
        self.current_mode_engine: ColorRushEngine | PlushieKnockoutEngine | GummyCandyRushEngine | None = None
        self.current_match_id: str | None = None
        self.round_results: List[PartyCupRoundResult] = []
        self.mode_winners: Dict[str, Optional[str]] = {mode: None for mode in HC_PC_MODES}
        self.started_at: Optional[float] = None
        self.ended_at: Optional[float] = None
        self.result: Optional[PartyCupResult] = None
        self.cancel_reason: Optional[str] = None
        self._finalized = False
        self._persisted = False
        self._events: List[Dict[str, Any]] = []

    @property
    def is_terminal(self) -> bool:
        return self.phase in TERMINAL_PHASES

    @property
    def current_mode(self) -> str:
        if self.current_mode_index < len(HC_PC_MODES):
            return HC_PC_MODES[self.current_mode_index]
        return HC_PC_MODES[-1]

    @property
    def events(self) -> List[Dict[str, Any]]:
        return list(self._events)

    def _emit(self, event_type: str, **payload: Any) -> None:
        self._events.append({"type": event_type, "now_s": self.now_s, **payload})

    def start(self, now_s: float | None = None) -> None:
        if now_s is not None:
            self.now_s = float(now_s)
        if self.phase != PartyCupPhase.WAITING:
            raise ValueError("Party Cup can only start from WAITING")
        if len(self.players) < 2:
            self.cancel("INSUFFICIENT_PLAYERS")
            return
        self.started_at = self.started_at or self.now_s
        self.phase = PartyCupPhase.MODE_RUNNING
        self._start_current_mode()
        self._emit("party_cup_started", mode=self.current_mode)

    def _start_current_mode(self) -> None:
        mode = self.current_mode
        players_list = list(self.players.values())

        if mode == HC_GAME_TYPE_COLOR_RUSH:
            self.current_mode_engine = ColorRushEngine(
                match_id=str(uuid.uuid4()),
                room_code=self.room_code,
                host_subject_id=self.host_subject_id,
                players=[
                    {
                        "player_id": p.player_id,
                        "display_name": p.display_name,
                        "is_guest": p.is_guest,
                        "is_host": p.is_host,
                    }
                    for p in players_list
                ],
                now_s=0.0,
                rng=self.rng,
                db_session_factory=self.db_session_factory,
            )
        elif mode == HC_GAME_TYPE_PLUSHIE_KNOCKOUT:
            self.current_mode_engine = PlushieKnockoutEngine(
                match_id=str(uuid.uuid4()),
                room_code=self.room_code,
                host_subject_id=self.host_subject_id,
                players=[
                    {
                        "player_id": p.player_id,
                        "display_name": p.display_name,
                        "is_guest": p.is_guest,
                        "is_host": p.is_host,
                    }
                    for p in players_list
                ],
                now_s=0.0,
                rng=self.rng,
                db_session_factory=self.db_session_factory,
            )
        elif mode == HC_GAME_TYPE_GUMMY_CANDY_RUSH:
            self.current_mode_engine = GummyCandyRushEngine(
                match_id=str(uuid.uuid4()),
                room_code=self.room_code,
                host_subject_id=self.host_subject_id,
                players=[
                    {
                        "player_id": p.player_id,
                        "display_name": p.display_name,
                        "is_guest": p.is_guest,
                        "is_host": p.is_host,
                    }
                    for p in players_list
                ],
                now_s=0.0,
                rng=self.rng,
                db_session_factory=self.db_session_factory,
            )

        if self.current_mode_engine:
            self.current_match_id = self.current_mode_engine.match_id
            self.current_mode_engine.start(0.0)

    def advance_to(self, target_now_s: float) -> None:
        target = float(target_now_s)
        if target < self.now_s:
            return

        # Advance current mode engine
        if self.current_mode_engine and not self.current_mode_engine.is_terminal:
            self.current_mode_engine.advance_to(target)
            self.now_s = target
            return

        # Check if current mode finished
        if self.current_mode_engine and self.current_mode_engine.is_terminal:
            if self.phase == PartyCupPhase.MODE_RUNNING:
                self._finish_current_mode()
            elif self.phase == PartyCupPhase.MODE_TRANSITION:
                self._advance_to_next_mode()

        self.now_s = target

    def _finish_current_mode(self) -> None:
        if not self.current_mode_engine or not self.current_mode_engine.result:
            return

        mode = self.current_mode
        placements = self.current_mode_engine.result.placements
        winner = placements[0]["player_id"] if placements else None

        # Award Party Cup points based on placement
        for placement in placements:
            player_id = placement["player_id"]
            place = placement["placement"]
            pc_points = HC_PC_POINTS_PER_PLACEMENT.get(place, 0)
            player = self.players.get(player_id)
            if player:
                player.total_score += pc_points
                player.mode_scores[mode] = pc_points

        self.mode_winners[mode] = winner
        self.round_results.append(PartyCupRoundResult(mode=mode, placements=placements, winner=winner))

        self._emit("party_cup_mode_finished", mode=mode, winner=winner, placements=placements)

        # Check if all modes done
        if self.current_mode_index >= len(HC_PC_MODES) - 1:
            self._finish_party_cup()
        else:
            self.phase = PartyCupPhase.MODE_TRANSITION
            self._emit("party_cup_mode_transition", next_mode=HC_PC_MODES[self.current_mode_index + 1])

    def _advance_to_next_mode(self) -> None:
        self.current_mode_index += 1
        self.current_mode_engine = None
        self.current_match_id = None
        self.phase = PartyCupPhase.MODE_RUNNING
        self._start_current_mode()
        self._emit("party_cup_mode_started", mode=self.current_mode)

    def _finish_party_cup(self) -> None:
        self.phase = PartyCupPhase.COMPLETED
        self.ended_at = self.now_s
        self._compute_final_result()
        self._emit("party_cup_finished", champion=self.result.champion if self.result else None)

    def _compute_final_result(self) -> None:
        if self.result is not None:
            return

        players_list = list(self.players.values())
        ranked = sorted(players_list, key=lambda p: (-p.total_score, p.player_id))
        champion = ranked[0].player_id if ranked else None

        placements = []
        for idx, p in enumerate(ranked, start=1):
            placements.append({
                "player_id": p.player_id,
                "display_name": p.display_name,
                "is_guest": p.is_guest,
                "total_score": p.total_score,
                "mode_scores": p.mode_scores,
                "placement": idx,
            })

        self.result = PartyCupResult(
            party_cup_id=self.party_cup_id,
            room_code=self.room_code,
            champion=champion,
            placements=placements,
            round_results=self.round_results,
            summary={
                "modes_played": len(self.round_results),
                "player_count": len(players_list),
                "host_subject_id": self.host_subject_id,
                "room_code": self.room_code,
                "status": "COMPLETED",
            },
        )

    def cancel(self, reason: str = "CANCELLED") -> None:
        if self.is_terminal:
            return
        self.cancel_reason = str(reason)
        self.result = None
        self.phase = PartyCupPhase.CANCELLED
        self.ended_at = self.now_s
        self._emit("party_cup_cancelled", reason=self.cancel_reason)

    def get_state_snapshot(self) -> Dict[str, Any]:
        current_mode_snapshot = None
        if self.current_mode_engine:
            current_mode_snapshot = self.current_mode_engine.get_state_snapshot()

        return {
            "party_cup_id": self.party_cup_id,
            "room_code": self.room_code,
            "host_subject_id": self.host_subject_id,
            "phase": self.phase.value,
            "current_mode_index": self.current_mode_index,
            "current_mode": self.current_mode,
            "mode_winners": self.mode_winners,
            "players": [
                {
                    "player_id": p.player_id,
                    "display_name": p.display_name,
                    "is_guest": p.is_guest,
                    "is_host": p.is_host,
                    "total_score": p.total_score,
                    "mode_scores": p.mode_scores,
                }
                for p in self.players.values()
            ],
            "round_results": [
                {"mode": r.mode, "placements": r.placements, "winner": r.winner}
                for r in self.round_results
            ],
            "result": None if self.result is None else {
                "champion": self.result.champion,
                "placements": self.result.placements,
                "summary": self.result.summary,
            },
            "current_mode_engine": current_mode_snapshot,
            "cancel_reason": self.cancel_reason,
        }

    # --- Delegation methods for v2 actions (used by realtime layer) ---

    def apply_move(self, player_id: str, payload: dict[str, Any], now_s: float | None = None) -> bool:
        """Delegate move to current mode engine."""
        if self.current_mode_engine is None:
            return False
        return self.current_mode_engine.apply_input(player_id, {"type": "move", **payload}, now_s=now_s)

    def apply_dash(self, player_id: str, payload: dict[str, Any], now_s: float | None = None) -> bool:
        """Delegate dash to current mode engine."""
        if self.current_mode_engine is None:
            return False
        return self.current_mode_engine.apply_input(player_id, {"type": "dash", **payload}, now_s=now_s)

    def apply_slap(self, player_id: str, payload: dict[str, Any], now_s: float | None = None) -> bool:
        """Delegate slap to current mode engine."""
        if self.current_mode_engine is None:
            return False
        return self.current_mode_engine.apply_input(player_id, {"type": "slap", **payload}, now_s=now_s)

    def apply_grab(self, player_id: str, payload: dict[str, Any], now_s: float | None = None) -> bool:
        """Delegate grab to current mode engine."""
        if self.current_mode_engine is None:
            return False
        return self.current_mode_engine.apply_input(player_id, {"type": "grab", **payload}, now_s=now_s)

    def apply_throw(self, player_id: str, payload: dict[str, Any], now_s: float | None = None) -> bool:
        """Delegate throw to current mode engine."""
        if self.current_mode_engine is None:
            return False
        return self.current_mode_engine.apply_input(player_id, {"type": "throw", **payload}, now_s=now_s)

    def apply_emote(self, player_id: str, payload: dict[str, Any], now_s: float | None = None) -> bool:
        """Delegate emote to current mode engine."""
        if self.current_mode_engine is None:
            return False
        return self.current_mode_engine.apply_input(player_id, {"type": "emote", **payload}, now_s=now_s)

    def finalize_and_persist(
        self,
        db: Session | None = None,
        now: datetime | None = None,
        *,
        started_wall_s: float | None = None,
        ended_wall_s: float | None = None,
        manage_transaction: bool = True,
    ) -> Dict[str, Any]:
        if self._persisted and self.result is not None:
            return self._persistence_payload()
        if self._finalized and self._persisted:
            return self._persistence_payload()
        if not self.is_terminal:
            raise ValueError("Party Cup must be terminal before persistence")

        close_db = False
        if db is None:
            if self.db_session_factory is None:
                raise ValueError("Database session or session factory required for persistence")
            db = self.db_session_factory()
            close_db = bool(manage_transaction)

        now_dt = now or utc_now()

        try:
            existing = db.execute(
                select(HappyClubMatch.id).where(HappyClubMatch.id == self.party_cup_id)
            ).scalar_one_or_none()
            if existing is not None:
                self._finalized = True
                self._persisted = True
                return self._persistence_payload()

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

            result_summary = {
                "party_cup_id": self.party_cup_id,
                "room_code": self.room_code,
                "game_id": HC_GAME_ID,
                "game_type": "party_cup",
                "state": self.phase.value,
                "placements": self.result.placements if self.result else [],
                "round_results": [
                    {"mode": r.mode, "placements": r.placements, "winner": r.winner}
                    for r in self.round_results
                ],
                "cancel_reason": self.cancel_reason,
            }

            match = HappyClubMatch(
                id=self.party_cup_id,
                room_code=self.room_code[:16],
                game_type="party_cup",
                host_subject_id=self.host_subject_id[:36],
                status=self.phase.value,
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

            for placement in self.result.placements if self.result else []:
                player = self.players.get(placement["player_id"])
                stats = {
                    "mode_scores": placement.get("mode_scores", {}),
                    "total_score": placement.get("total_score", 0),
                }
                outcome = "win" if placement["placement"] == 1 else "loss"
                db.add(
                    HappyClubMatchPlayer(
                        match_id=self.party_cup_id,
                        subject_id=str(placement["player_id"])[:36],
                        display_name_snapshot=str(placement["display_name"])[:80],
                        is_guest=bool(placement.get("is_guest", False)),
                        score=int(placement["total_score"]),
                        placement=int(placement["placement"]),
                        outcome=outcome,
                        safe_rounds=0,
                        stats=stats,
                        connected_end_state="connected",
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

    def _persistence_payload(self) -> Dict[str, Any]:
        return {
            "persisted": self._persisted,
            "party_cup_id": self.party_cup_id,
            "phase": self.phase.value,
            "result": None if self.result is None else {
                "champion": self.result.champion,
                "placements": self.result.placements,
                "summary": self.result.summary,
            },
        }