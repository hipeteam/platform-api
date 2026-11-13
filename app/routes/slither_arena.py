import asyncio
import json
import math
import time
"""Slither Arena online multiplayer leaderboards and career progression routes."""

from datetime import datetime, timezone
from typing import List, Optional
from uuid import uuid4

from fastapi import APIRouter, Depends, HTTPException, Query, status, WebSocket, WebSocketDisconnect
from pydantic import BaseModel, Field
from typing import Dict, Any
from sqlalchemy import desc, func
from sqlalchemy.orm import Session

from app.config.cors import is_origin_allowed
from app.database.session import get_db
from app.models.slither_arena import SlitherPlayerCareer, SlitherScoreRecord
from app.services.slither_authority import DeathEvent, SlitherAuthority
from app.services.slither_arena.tickets import (
    SlitherTicket,
    issue_ticket,
    validate_ticket,
)
from app.schemas.slither_arena import (
    LeaderboardEntry,
    MatchScoreSubmissionRequest,
    MatchSubmissionResponse,
    PlayerCareerResponse,
    RankTierResponse,
    TeamLeaderboardResponse,
)

router = APIRouter(prefix="/slither", tags=["Slither Arena Online"])


def calculate_rank(highest_score: int, total_kills: int) -> RankTierResponse:
    """Deterministic calculation of player rank tier from high scores and kills."""
    exp = highest_score + total_kills * 80

    if exp >= 5000:
        return RankTierResponse(
            title="Huyền Thoại Vô Địch",
            tier="👑 Grandmaster",
            level=5,
            color="#f59e0b",
            exp=exp,
            next_exp=5000,
            progress=100,
        )
    if exp >= 2500:
        return RankTierResponse(
            title="Bá Chủ Không Gian",
            tier="💎 Diamond",
            level=4,
            color="#38bdf8",
            exp=exp,
            next_exp=5000,
            progress=min(100, int(((exp - 2500) / 2500) * 100)),
        )
    if exp >= 1200:
        return RankTierResponse(
            title="Chúa Tể Đầm Lầy",
            tier="🥇 Gold",
            level=3,
            color="#eab308",
            exp=exp,
            next_exp=2500,
            progress=min(100, int(((exp - 1200) / 1300) * 100)),
        )
    if exp >= 500:
        return RankTierResponse(
            title="Chiến Xà Săn Mồi",
            tier="🥈 Silver",
            level=2,
            color="#94a3b8",
            exp=exp,
            next_exp=1200,
            progress=min(100, int(((exp - 500) / 700) * 100)),
        )
    return RankTierResponse(
        title="Tân Thủ Tập Bò",
        tier="🥉 Bronze",
        level=1,
        color="#d97706",
        exp=exp,
        next_exp=500,
        progress=min(100, int((exp / 500) * 100)),
    )


@router.post("/record", response_model=MatchSubmissionResponse, status_code=status.HTTP_201_CREATED)
def submit_match_record(
    payload: MatchScoreSubmissionRequest,
    db: Session = Depends(get_db),
):
    """Submits a completed match result to the central database, verifies records, and updates career progression."""
    match_receipt = manager.consume_match_receipt(payload.match_receipt, payload.player_id)
    authority_receipt = None
    if match_receipt is None:
        authority_receipt = authority.take_receipt(payload.player_id, payload.player_name, payload.match_receipt)
        if authority_receipt is None:
            status_code = status.HTTP_403_FORBIDDEN if payload.match_receipt in authority.receipts else status.HTTP_409_CONFLICT
            raise HTTPException(status_code=status_code, detail="Match has no valid server receipt or was already submitted")
        clean_name = authority_receipt.player_name
        score = authority_receipt.score
        kills = authority_receipt.kills
        max_length = authority_receipt.length
        skin_id = "gold"
        match_duration_seconds = 0
        was_top1 = authority_receipt.was_top1
    else:
        clean_name = str(match_receipt["player_name"]).strip()
        if not clean_name:
            manager.release_match_receipt(payload.match_receipt)
            raise HTTPException(status_code=status.HTTP_400_BAD_REQUEST, detail="Player name cannot be empty")
        score = int(match_receipt["score"])
        kills = int(match_receipt["kills"])
        max_length = int(match_receipt["max_length"])
        skin_id = str(match_receipt["skin_id"])
        match_duration_seconds = int(match_receipt["match_duration_seconds"])
        was_top1 = bool(match_receipt["was_top1"])

    now = datetime.now(timezone.utc)

    # 1. Audit match record
    match_record = SlitherScoreRecord(
        id=str(uuid4()),
        player_name=clean_name,
        score=score,
        kills=kills,
        max_length=max_length,
        skin_id=skin_id,
        match_duration_seconds=match_duration_seconds,
        was_top1=was_top1,
        created_at=now,
    )
    db.add(match_record)

    # 2. Update or create career
    # Use SELECT ... FOR UPDATE to prevent TOCTOU races where two concurrent
    # submissions for the same player overwrite each other's career stats.
    career = db.query(SlitherPlayerCareer).filter(
        SlitherPlayerCareer.player_name == clean_name
    ).with_for_update().first()

    new_achievements: List[str] = []

    if not career:
        is_new_record = True
        achievements = {}

        career = SlitherPlayerCareer(
            player_name=clean_name,
            highest_score=score,
            highest_kills=kills,
            max_length=max_length,
            total_matches=1,
            total_kills=kills,
            total_score=score,
            used_skins=[skin_id],
            achievements=achievements,
            last_played_at=now,
            created_at=now,
        )
        db.add(career)
    else:
        is_new_record = score > career.highest_score
        career.total_matches += 1
        career.total_kills += kills
        career.total_score += score
        career.last_played_at = now
        if score > career.highest_score:
            career.highest_score = score
        if kills > career.highest_kills:
            career.highest_kills = kills
        if max_length > career.max_length:
            career.max_length = max_length

        used_set = set(career.used_skins or [])
        used_set.add(skin_id)
        career.used_skins = list(used_set)

    # Server-Authoritative Achievement Checks
    current_achievements = dict(career.achievements or {})

    def unlock_badge(badge_id: str, badge_title: str):
        if not current_achievements.get(badge_id):
            current_achievements[badge_id] = True
            new_achievements.append(badge_title)

    if kills >= 1:
        unlock_badge("first_kill", "Phát Súng Đầu Tiên")
    if kills >= 3:
        unlock_badge("slayer", "Chiến Thần Đồ Tể")
    if max_length >= 35:
        unlock_badge("giant_snake", "Người Khổng Lồ")
    if score >= 2000:
        unlock_badge("score_2000", "Cột Mốc 2,000 Điểm")
    if was_top1:
        unlock_badge("arena_king", "Vua Đấu Trường")
    if score >= 500:
        unlock_badge("speed_boost", "Bão Táp Bứt Tốc")
    if career.total_matches >= 5:
        unlock_badge("veteran", "Chiến Binh Bền Bỉ")
    if len(career.used_skins) >= 4:
        unlock_badge("fashionista", "Bộ Sưu Tập Đỉnh Cao")

    career.achievements = current_achievements
    try:
        db.commit()
    except Exception:
        db.rollback()
        if match_receipt is not None:
            manager.release_match_receipt(payload.match_receipt)
        raise
    db.refresh(career)
    if match_receipt is not None:
        manager.mark_match_receipt_used(payload.match_receipt)

    rank_info = calculate_rank(career.highest_score, career.total_kills)

    return MatchSubmissionResponse(
        status="success",
        record_id=match_record.id,
        is_new_personal_record=is_new_record,
        rank=rank_info,
        new_unlocked_achievements=new_achievements,
        total_unlocked_count=len(current_achievements),
        highest_score=career.highest_score,
        total_matches=career.total_matches,
    )


@router.get("/leaderboard", response_model=TeamLeaderboardResponse)
def get_team_leaderboard(
    limit: int = Query(default=10, ge=1, le=50),
    db: Session = Depends(get_db),
):
    """Retrieves top teammate rankings across company/team members ordered by highest score and kills."""
    careers = (
        db.query(SlitherPlayerCareer)
        .order_by(
            desc(SlitherPlayerCareer.highest_score),
            desc(SlitherPlayerCareer.highest_kills),
            desc(SlitherPlayerCareer.total_matches),
        )
        .limit(limit)
        .all()
    )

    total_players = db.query(func.count(SlitherPlayerCareer.player_name)).scalar() or 0

    entries: List[LeaderboardEntry] = []
    for idx, c in enumerate(careers, start=1):
        rank = calculate_rank(c.highest_score, c.total_kills)
        ach_count = len(c.achievements or {})
        entries.append(
            LeaderboardEntry(
                rank=idx,
                player_name=c.player_name,
                highest_score=c.highest_score,
                highest_kills=c.highest_kills,
                total_matches=c.total_matches,
                rank_tier=rank.tier,
                rank_color=rank.color,
                level=rank.level,
                achievements_count=ach_count,
                last_played_at=c.last_played_at,
            )
        )

    return TeamLeaderboardResponse(
        period="all",
        total_players=total_players,
        leaderboard=entries,
    )


@router.get("/career/{player_name}", response_model=PlayerCareerResponse)
def get_player_career(
    player_name: str,
    db: Session = Depends(get_db),
):
    """Retrieves detailed career profile, rank progress, and unlocked badges for a specific player."""
    career = (
        db.query(SlitherPlayerCareer)
        .filter(SlitherPlayerCareer.player_name == player_name.strip())
        .first()
    )
    if not career:
        raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Player career not found")

    rank_info = calculate_rank(career.highest_score, career.total_kills)

    return PlayerCareerResponse(
        player_name=career.player_name,
        highest_score=career.highest_score,
        highest_kills=career.highest_kills,
        max_length=career.max_length,
        total_matches=career.total_matches,
        total_kills=career.total_kills,
        total_score=career.total_score,
        used_skins=career.used_skins or [],
        achievements=career.achievements or {},
        rank=rank_info,
        last_played_at=career.last_played_at,
    )


# =============================================================================
# REALTIME MULTIPLAYER WEBSOCKET HUB (DEFAULT-ARENA)
# =============================================================================

authority = SlitherAuthority()


class SlitherConnectionManager:
    """Manages active WebSocket connections across multiplayer rooms."""

    MAX_PLAYERS_PER_ROOM = 16
    WORLD_SIZE = 3000
    MAX_SYNC_SEGMENTS = 48
    MATCH_RECEIPT_TTL_SECONDS = 900

    def __init__(self):
        # room_id -> {player_id: WebSocket}
        self.rooms: Dict[str, Dict[str, WebSocket]] = {}
        # player_id -> metadata
        self.player_states: Dict[str, Dict[str, Any]] = {}
        self.completed_matches: Dict[str, Dict[str, Any]] = {}
        self.used_match_receipts: set[str] = set()
        self.reserved_match_receipts: set[str] = set()

    async def connect(
        self,
        websocket: WebSocket,
        room_id: str,
        player_id: str,
        player_name: str,
        skin_id: str,
    ) -> bool:
        if len(self.rooms.get(room_id, {})) >= self.MAX_PLAYERS_PER_ROOM:
            await websocket.close(code=1013, reason="Phòng đã đủ người chơi")
            return False
        await websocket.accept()
        if room_id not in self.rooms:
            self.rooms[room_id] = {}
        self.rooms[room_id][player_id] = websocket
        self.player_states[player_id] = {
            "id": player_id,
            "name": player_name,
            "skinId": skin_id,
            "room_id": room_id,
            "x": None,
            "y": None,
            "angle": 0.0,
            "score": 0,
            "kills": 0,
            "max_length": 16,
            "segments": [],
            "isDead": False,
            "last_update": None,
            "match_started_at": time.time(),
        }
        authority.connect(player_id, player_name, skin_id, room_id)

        active_count = len(self.rooms[room_id])
        # Welcome message
        await websocket.send_json({
            "type": "ROOM_WELCOME",
            "data": {
                "room_id": room_id,
                "player_count": active_count,
            },
        })

        # Broadcast to other players in room
        await self.broadcast(
            room_id,
            {
                "type": "MEMBER_JOINED",
                "data": {
                    "id": player_id,
                    "name": player_name,
                    "skinId": skin_id,
                    "player_count": active_count,
                },
            },
            sender_id=player_id,
        )
        return True

    async def disconnect(self, room_id: str, player_id: str):
        if room_id in self.rooms and player_id in self.rooms[room_id]:
            del self.rooms[room_id][player_id]
            if not self.rooms[room_id]:
                del self.rooms[room_id]

        if player_id in self.player_states:
            del self.player_states[player_id]
        authority.disconnect(player_id)

        active_count = len(self.rooms.get(room_id, {}))
        await self.broadcast(
            room_id,
            {
                "type": "MEMBER_LEFT",
                "data": {
                    "id": player_id,
                    "player_count": active_count,
                },
            },
        )

    async def broadcast(self, room_id: str, message: dict, sender_id: Optional[str] = None):
        if room_id not in self.rooms:
            return

        room = self.rooms[room_id]
        targets = [(pid, ws) for pid, ws in list(room.items()) if pid != sender_id]
        if not targets:
            return

        # Serialize once to eliminate redundant json.dumps overhead for every connected peer
        raw_json = json.dumps(message)

        async def _safe_send(pid: str, ws: WebSocket):
            try:
                await ws.send_text(raw_json)
                return None
            except Exception:
                return pid

        # Concurrent non-blocking broadcast eliminates head-of-line blocking from high-ping players
        results = await asyncio.gather(*[_safe_send(pid, ws) for pid, ws in targets], return_exceptions=True)

        for res in results:
            if isinstance(res, str) and res in room:
                del room[res]

    @staticmethod
    def _head_hits_body(x: float, y: float, prev_x: float, prev_y: float, segments: List[Dict[str, float]]) -> bool:
        radius_sq = 25.0 * 25.0
        for index, point in enumerate(segments[1:], start=1):
            ax, ay = float(point["x"]), float(point["y"])
            if index + 1 < len(segments):
                bx = float(segments[index + 1]["x"])
                by = float(segments[index + 1]["y"])
            else:
                bx, by = ax, ay
            abx, aby = bx - ax, by - ay
            denom = abx * abx + aby * aby
            t = 0.0 if denom == 0 else max(0.0, min(1.0, ((x - ax) * abx + (y - ay) * aby) / denom))
            cx, cy = ax + t * abx, ay + t * aby
            if (x - cx) ** 2 + (y - cy) ** 2 <= radius_sq:
                return True
            # Sweep the head path between position packets to reduce tunneling.
            sweep_dx, sweep_dy = x - prev_x, y - prev_y
            sweep_len_sq = sweep_dx * sweep_dx + sweep_dy * sweep_dy
            if sweep_len_sq:
                st = max(0.0, min(1.0, ((cx - prev_x) * sweep_dx + (cy - prev_y) * sweep_dy) / sweep_len_sq))
                sx, sy = prev_x + st * sweep_dx, prev_y + st * sweep_dy
                if (cx - sx) ** 2 + (cy - sy) ** 2 <= radius_sq:
                    return True
        return False

    def issue_match_receipt(self, room_id: str, player_id: str) -> Optional[str]:
        state = self.player_states.get(player_id)
        if not state:
            return None
        now = time.time()
        for token, item in list(self.completed_matches.items()):
            if now - item["issued_at"] > self.MATCH_RECEIPT_TTL_SECONDS:
                self.completed_matches.pop(token, None)
                self.used_match_receipts.discard(token)
                self.reserved_match_receipts.discard(token)
        room = self.rooms.get(room_id, {})
        is_top1 = all(
            peer_id == player_id or peer.get("isDead") or state["score"] >= peer.get("score", 0)
            for peer_id, peer in self.player_states.items()
            if peer.get("room_id") == room_id
        )
        receipt = uuid4().hex
        self.completed_matches[receipt] = {
            "player_id": player_id,
            "player_name": state["name"],
            "score": max(0, min(500000, int(state["score"]))),
            "kills": max(0, min(500, int(state["kills"]))),
            "max_length": max(5, min(5000, int(state["max_length"]))),
            "skin_id": str(state["skinId"])[:50],
            "match_duration_seconds": max(0, min(86400, int(now - state["match_started_at"]))),
            "was_top1": bool(is_top1),
            "issued_at": now,
        }
        return receipt

    def consume_match_receipt(self, receipt: str, player_id: str) -> Optional[Dict[str, Any]]:
        stored = self.completed_matches.get(receipt)
        if not stored or receipt in self.used_match_receipts or receipt in self.reserved_match_receipts:
            return None
        if stored["player_id"] != player_id or time.time() - stored["issued_at"] > self.MATCH_RECEIPT_TTL_SECONDS:
            return None
        self.reserved_match_receipts.add(receipt)
        return stored

    def mark_match_receipt_used(self, receipt: str) -> None:
        self.used_match_receipts.add(receipt)
        self.reserved_match_receipts.discard(receipt)
        self.completed_matches.pop(receipt, None)

    def release_match_receipt(self, receipt: str) -> None:
        self.reserved_match_receipts.discard(receipt)

    async def handle_position(self, room_id: str, player_id: str, data: Dict[str, Any]):
        state = self.player_states.get(player_id)
        if not state:
            return
        try:
            x, y = float(data.get("x")), float(data.get("y"))
            angle, speed = float(data.get("angle", 0)), float(data.get("speed", 0))
        except (TypeError, ValueError):
            return
        if not all(math.isfinite(value) for value in (x, y, angle, speed)):
            return
        x, y = max(0.0, min(self.WORLD_SIZE, x)), max(0.0, min(self.WORLD_SIZE, y))
        try:
            raw_segments = data.get("segments") or []
            segments = [
                {"x": max(0.0, min(self.WORLD_SIZE, float(point["x"]))), "y": max(0.0, min(self.WORLD_SIZE, float(point["y"])))}
                for point in raw_segments[: self.MAX_SYNC_SEGMENTS]
                if isinstance(point, dict) and math.isfinite(float(point.get("x"))) and math.isfinite(float(point.get("y")))
            ]
        except (TypeError, ValueError, KeyError):
            segments = []
        if state.get("isDead") and not data.get("respawn"):
            return
        if data.get("respawn") and state.get("last_update") is not None and not state.get("isDead"):
            return

        now = asyncio.get_running_loop().time()
        previous_x = state.get("x") if state.get("x") is not None else x
        previous_y = state.get("y") if state.get("y") is not None else y
        previous_update = state.get("last_update")
        if previous_update is not None and not state.get("isDead"):
            elapsed = max(0.0, min(1.0, now - previous_update))
            max_distance = max(45.0, speed * elapsed * 60 * 1.25 + 15.0)
            if math.hypot(x - previous_x, y - previous_y) > max_distance:
                return
        if data.get("respawn"):
            previous_x, previous_y = x, y
            state["score"] = 0
            state["kills"] = 0
            state["max_length"] = 16
            state["match_started_at"] = time.time()
        try:
            reported_score = max(0, min(500000, int(data.get("score", 0) or 0)))
        except (TypeError, ValueError, OverflowError):
            reported_score = state["score"]
        elapsed = max(0.0, min(1.0, now - previous_update)) if previous_update is not None else 0.12
        max_score_delta = max(24, int(elapsed * 240))
        score = min(reported_score, 200) if data.get("respawn") else min(
            max(state["score"], reported_score), state["score"] + max_score_delta
        )
        kills = state["kills"]
        peak_length = max(state["max_length"], min(self.MAX_SYNC_SEGMENTS, len(segments)))
        state.update({
            "x": x, "y": y, "angle": ((angle + math.pi) % (2 * math.pi)) - math.pi, "speed": max(0.0, min(8.5, speed)),
            "isBoosting": bool(data.get("isBoosting")),
            "score": max(0, min(500000, score)),
            "kills": max(0, min(500, kills)),
            "max_length": max(5, min(5000, peak_length)),
            "segments": segments,
            "isDead": False,
            "last_update": now,
        })

        victim_id = None
        killer_id = None
        if x <= 14 or x >= self.WORLD_SIZE - 14 or y <= 14 or y >= self.WORLD_SIZE - 14:
            victim_id = player_id
            killer_id = "barrier_wall"
        elif self._head_hits_body(x, y, previous_x, previous_y, state.get("segments") or []):
            victim_id, killer_id = player_id, "gameplay"
        else:
            for opponent_id, opponent in list(self.player_states.items()):
                if opponent_id == player_id or opponent.get("room_id") != room_id or opponent.get("isDead"):
                    continue
                ox, oy = opponent.get("x"), opponent.get("y")
                body = opponent.get("segments") or []
                if ox is None or oy is None or not body:
                    continue
                if (x - ox) ** 2 + (y - oy) ** 2 <= 28 ** 2:
                    if state["score"] < opponent.get("score", 0) * 0.85:
                        victim_id, killer_id = player_id, opponent_id
                    elif opponent.get("score", 0) < state["score"] * 0.85:
                        victim_id, killer_id = opponent_id, player_id
                    else:
                        victim_id, killer_id = player_id, opponent_id
                    break
                if self._head_hits_body(x, y, previous_x, previous_y, body):
                    victim_id, killer_id = player_id, opponent_id
                    break

        if victim_id:
            victim = self.player_states.get(victim_id)
            if victim:
                victim["isDead"] = True
                if killer_id in self.player_states:
                    killer = self.player_states[killer_id]
                    if killer.get("room_id") == room_id and not killer.get("isDead"):
                        killer["kills"] = min(500, int(killer.get("kills", 0)) + 1)
                        killer["score"] = min(500000, int(killer.get("score", 0)) + 250)
                receipt = self.issue_match_receipt(room_id, victim_id)
                victim_socket = self.rooms.get(room_id, {}).get(victim_id)
                if receipt and victim_socket:
                    try:
                        await victim_socket.send_json({"type": "MATCH_RECEIPT", "data": {"receipt": receipt}})
                    except Exception:
                        pass
                await self.broadcast(room_id, {
                    "type": "SNAKE_DIED",
                    "data": {
                        "id": victim_id,
                        "killerId": killer_id,
                        "killerName": "Rào Chắn Năng Lượng ⚡" if killer_id == "barrier_wall" else self.player_states.get(killer_id, {}).get("name", "Đối thủ"),
                        "victimName": victim.get("name", "Chiến Xà"),
                        "skinId": victim.get("skinId", "gold"),
                        "segments": victim.get("segments", []),
                        "serverVerified": True,
                    },
                })
            return

        safe_data = {
            "id": player_id,
            "name": state["name"],
            "skinId": state["skinId"],
            "x": round(x, 1), "y": round(y, 1), "angle": round(angle, 3),
            "speed": round(state["speed"], 1), "isBoosting": state["isBoosting"],
            "score": state["score"], "kills": state["kills"], "segments": segments,
            "eatenFoods": data.get("eatenFoods", [])[:100] if isinstance(data.get("eatenFoods"), list) else [],
        }
        await self.broadcast(room_id, {"type": "SYNC_POSITION", "data": safe_data}, sender_id=player_id)

    async def handle_death_request(self, room_id: str, player_id: str, data: Dict[str, Any]):
        state = self.player_states.get(player_id)
        if not state or state.get("isDead"):
            return
        x, y = state.get("x"), state.get("y")
        if data.get("reason") == "wall":
            try:
                x, y = float(data.get("x")), float(data.get("y"))
            except (TypeError, ValueError):
                return
            if not all(math.isfinite(value) for value in (x, y)) or not (x <= 14 or x >= self.WORLD_SIZE - 14 or y <= 14 or y >= self.WORLD_SIZE - 14):
                return
            state["x"], state["y"] = x, y
            killer_id, killer_name = "barrier_wall", "Rào Chắn Năng Lượng ⚡"
        elif data.get("reason") == "self_collision":
            try:
                requested_x, requested_y = float(data.get("x")), float(data.get("y"))
            except (TypeError, ValueError):
                return
            previous_x = float(state.get("x") or requested_x)
            previous_y = float(state.get("y") or requested_y)
            if not all(math.isfinite(value) for value in (requested_x, requested_y)) or not self._head_hits_body(
                requested_x, requested_y, previous_x, previous_y, state.get("segments") or []
            ):
                return
            killer_id = "gameplay"
            killer_name = "Va thân đối thủ"
        else:
            return
        state["isDead"] = True
        receipt = self.issue_match_receipt(room_id, player_id)
        if receipt:
            try:
                await self.rooms.get(room_id, {}).get(player_id).send_json({"type": "MATCH_RECEIPT", "data": {"receipt": receipt}})
            except Exception:
                pass
        await self.broadcast(room_id, {
            "type": "SNAKE_DIED",
            "data": {"id": player_id, "killerId": killer_id, "killerName": killer_name, "victimName": state["name"], "skinId": state["skinId"], "segments": state.get("segments", []), "serverVerified": True},
        })

    async def emit_death(self, room_id: str, event: DeathEvent):
        message = event.as_message()
        receipt = {
            "type": "MATCH_RECEIPT",
            "data": {"receipt": event.receipt, "score": event.score, "kills": event.kills},
        }
        victim = self.rooms.get(room_id, {}).get(event.victim_id)
        if victim is not None:
            try:
                await victim.send_json(message)
                await victim.send_json(receipt)
            except Exception:
                pass
        await self.broadcast(room_id, message, sender_id=event.victim_id)


manager = SlitherConnectionManager()


def _snapshot_accepted(session: Any, payload: dict) -> bool:
    if session is None or not session.alive or session.x is None or session.y is None:
        return False
    try:
        return (
            abs(session.x - float(payload.get("x"))) < 0.001
            and abs(session.y - float(payload.get("y"))) < 0.001
        )
    except (TypeError, ValueError):
        return False


@router.get("/online")
def get_online_status():
    """Returns online player count in default arena and across server."""
    default_count = len(manager.rooms.get("default-arena", {}))
    total_online = sum(len(conns) for conns in manager.rooms.values())
    return {
        "status": "online",
        "default_arena_count": default_count,
        "total_online": total_online,
    }


# ---------------------------------------------------------------------------
# Slither Arena WebSocket connection ticket
# ---------------------------------------------------------------------------

class SlitherTicketRequest(BaseModel):
    room_id: str = Field(..., min_length=1, max_length=64)
    skin_id: Optional[str] = Field(default=None, max_length=64)


class SlitherTicketResponse(BaseModel):
    ticket: str
    ws_url: str
    expires_at: int  # milliseconds epoch


@router.post("/ticket", response_model=SlitherTicketResponse)
def issue_slither_connection_ticket(
    payload: SlitherTicketRequest,
    db: Session = Depends(get_db),
) -> SlitherTicketResponse:
    """Issue a single-use WebSocket connection ticket for Slither Arena.

    The client must present this ticket as a query parameter when
    connecting to the WebSocket endpoint. Tickets are single-use and
    expire after 5 minutes.
    """
    ticket_row = issue_ticket(
        db,
        player_id="slither-player",  # Anonymous; identity is not tied to a user account
        room_id=payload.room_id,
        skin_id=payload.skin_id,
    )
    expires_ms = int(ticket_row.expires_at.timestamp() * 1000)
    return SlitherTicketResponse(
        ticket=ticket_row.ticket,
        ws_url=f"/api/slither/ws/{payload.room_id}",
        expires_at=expires_ms,
    )


@router.websocket("/ws/{room_id}")
async def slither_websocket_endpoint(
    websocket: WebSocket,
    room_id: str = "default-arena",
    ticket: Optional[str] = None,
    player_name: Optional[str] = None,
    skin_id: Optional[str] = None,
):
    """Slither Arena WebSocket endpoint.

    Requires a valid single-use ticket (issued via POST /slither/ticket).
    Browser-supplied player IDs/names are NOT trusted; identity is derived
    from the validated ticket.
    """
    origin = websocket.headers.get("origin")
    if origin and not is_origin_allowed(
        origin,
        websocket.app.state.cors_origins,
    ):
        await websocket.close(code=1008, reason="Origin not allowed")
        return

    # Validate the connection ticket
    if not ticket:
        await websocket.close(code=1008, reason="Connection ticket required")
        return

    db = next(websocket.app.state.session_factory())
    try:
        ticket_row = validate_ticket(db, ticket)
    finally:
        db.close()

    if ticket_row is None:
        await websocket.close(code=1008, reason="Invalid or expired ticket")
        return

    # Use the ticket's player_id as the authoritative identity.
    # Browser-supplied player_name/skin_id are ignored.
    pid = ticket_row.player_id
    pname = (player_name or "Chiến Xà").strip()
    pskin = skin_id or ticket_row.skin_id or "gold"

    connected = await manager.connect(websocket, room_id, pid, pname, pskin)
    if not connected:
        return
    try:
        while True:
            data = await websocket.receive_json()
            msg_type = data.get("type")
            msg_data = data.get("data", {})
            if not isinstance(msg_data, dict):
                msg_data = {}
            if manager.rooms.get(room_id, {}).get(pid) is not websocket:
                continue

            if msg_type == "SYNC_POSITION":
                others = [other_id for other_id in manager.rooms.get(room_id, {}) if other_id != pid]
                payload = msg_data if isinstance(msg_data, dict) else {}
                events = authority.apply_snapshot(pid, payload, others)
                session = authority.sessions.get(pid)
                accepted = _snapshot_accepted(session, payload)
                if accepted and session is not None:
                    payload["id"] = pid
                    payload["score"] = session.score
                    payload["kills"] = session.kills
                    await manager.broadcast(
                        room_id,
                        {"type": "SYNC_POSITION", "data": payload},
                        sender_id=pid,
                    )
                for event in events:
                    await manager.emit_death(room_id, event)
            elif msg_type == "SNAKE_DIED":
                event = authority.apply_client_death(pid, msg_data if isinstance(msg_data, dict) else {})
                if event is not None:
                    await manager.emit_death(room_id, event)
            elif msg_type == "PING":
                await websocket.send_json({"type": "PONG"})
    except WebSocketDisconnect:
        await manager.disconnect(room_id, pid)
    except Exception:
        await manager.disconnect(room_id, pid)
