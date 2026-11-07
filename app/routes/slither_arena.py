"""Slither Arena online multiplayer leaderboards and career progression routes."""

from datetime import datetime, timezone
from typing import List, Optional
from uuid import uuid4

from fastapi import APIRouter, Depends, HTTPException, Query, status, WebSocket, WebSocketDisconnect
from typing import Dict, Any
from sqlalchemy import desc, func
from sqlalchemy.orm import Session

from app.database.session import get_db
from app.models.slither_arena import SlitherPlayerCareer, SlitherScoreRecord
from app.services.slither_authority import DeathEvent, SlitherAuthority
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
    clean_name = payload.player_name.strip()
    if not clean_name:
        raise HTTPException(status_code=status.HTTP_400_BAD_REQUEST, detail="Player name cannot be empty")
    receipt = authority.take_receipt(payload.player_id, clean_name, payload.match_receipt)
    if receipt is None:
        raise HTTPException(status_code=status.HTTP_403_FORBIDDEN, detail="Biên nhận chết không hợp lệ.")
    payload = payload.model_copy(update={
        "score": receipt.score,
        "kills": receipt.kills,
        "max_length": receipt.length,
        "was_top1": receipt.was_top1,
    })

    now = datetime.now(timezone.utc)

    # 1. Audit match record
    match_record = SlitherScoreRecord(
        id=str(uuid4()),
        player_name=clean_name,
        score=payload.score,
        kills=payload.kills,
        max_length=payload.max_length,
        skin_id=payload.skin_id,
        match_duration_seconds=payload.match_duration_seconds,
        was_top1=payload.was_top1,
        created_at=now,
    )
    db.add(match_record)

    # 2. Update or create career
    career = db.query(SlitherPlayerCareer).filter(SlitherPlayerCareer.player_name == clean_name).first()

    new_achievements: List[str] = []

    if not career:
        is_new_record = True
        used_skins = [payload.skin_id]
        achievements = {}

        career = SlitherPlayerCareer(
            player_name=clean_name,
            highest_score=payload.score,
            highest_kills=payload.kills,
            max_length=payload.max_length,
            total_matches=1,
            total_kills=payload.kills,
            total_score=payload.score,
            used_skins=used_skins,
            achievements=achievements,
            last_played_at=now,
            created_at=now,
        )
        db.add(career)
    else:
        is_new_record = payload.score > career.highest_score
        career.total_matches += 1
        career.total_kills += payload.kills
        career.total_score += payload.score
        career.last_played_at = now
        if payload.score > career.highest_score:
            career.highest_score = payload.score
        if payload.kills > career.highest_kills:
            career.highest_kills = payload.kills
        if payload.max_length > career.max_length:
            career.max_length = payload.max_length

        used_set = set(career.used_skins or [])
        used_set.add(payload.skin_id)
        career.used_skins = list(used_set)

    # Server-Authoritative Achievement Checks
    current_achievements = dict(career.achievements or {})

    def unlock_badge(badge_id: str, badge_title: str):
        if not current_achievements.get(badge_id):
            current_achievements[badge_id] = True
            new_achievements.append(badge_title)

    if payload.kills >= 1:
        unlock_badge("first_kill", "Phát Súng Đầu Tiên")
    if payload.kills >= 3:
        unlock_badge("slayer", "Chiến Thần Đồ Tể")
    if payload.max_length >= 35:
        unlock_badge("giant_snake", "Người Khổng Lồ")
    if payload.score >= 2000:
        unlock_badge("score_2000", "Cột Mốc 2,000 Điểm")
    if payload.was_top1:
        unlock_badge("arena_king", "Vua Đấu Trường")
    if payload.score >= 500:
        unlock_badge("speed_boost", "Bão Táp Bứt Tốc")
    if career.total_matches >= 5:
        unlock_badge("veteran", "Chiến Binh Bền Bỉ")
    if len(career.used_skins) >= 4:
        unlock_badge("fashionista", "Bộ Sưu Tập Đỉnh Cao")

    career.achievements = current_achievements
    db.commit()
    db.refresh(career)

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

    def __init__(self):
        # room_id -> {player_id: WebSocket}
        self.rooms: Dict[str, Dict[str, WebSocket]] = {}
        # player_id -> metadata
        self.player_states: Dict[str, Dict[str, Any]] = {}

    async def connect(
        self,
        websocket: WebSocket,
        room_id: str,
        player_id: str,
        player_name: str,
        skin_id: str,
    ):
        await websocket.accept()
        if room_id not in self.rooms:
            self.rooms[room_id] = {}
        self.rooms[room_id][player_id] = websocket
        self.player_states[player_id] = {
            "id": player_id,
            "name": player_name,
            "skinId": skin_id,
            "room_id": room_id,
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
        dead_connections = []
        for pid, ws in list(self.rooms[room_id].items()):
            if pid == sender_id:
                continue
            try:
                await ws.send_json(message)
            except Exception:
                dead_connections.append(pid)

        for pid in dead_connections:
            if pid in self.rooms.get(room_id, {}):
                del self.rooms[room_id][pid]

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


@router.websocket("/ws/{room_id}")
async def slither_websocket_endpoint(
    websocket: WebSocket,
    room_id: str = "default-arena",
    player_id: Optional[str] = None,
    player_name: Optional[str] = None,
    skin_id: Optional[str] = None,
):
    pid = player_id or f"p_{uuid4().hex[:8]}"
    pname = (player_name or "Chiến Xà").strip()
    pskin = skin_id or "gold"

    await manager.connect(websocket, room_id, pid, pname, pskin)
    try:
        while True:
            data = await websocket.receive_json()
            msg_type = data.get("type")
            msg_data = data.get("data", {})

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
