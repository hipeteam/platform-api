"""Pydantic schemas for Slither Arena scores, career, and team leaderboard."""

from datetime import datetime
from typing import Any, Dict, List
from pydantic import BaseModel, Field


class MatchScoreSubmissionRequest(BaseModel):
    player_id: str = Field(..., min_length=1, max_length=80)
    match_receipt: str = Field(..., min_length=16, max_length=128)
    player_name: str = Field(..., min_length=1, max_length=60)
    score: int = Field(..., ge=0, le=500000)
    kills: int = Field(..., ge=0, le=500)
    max_length: int = Field(default=16, ge=5, le=5000)
    skin_id: str = Field(default="gold", max_length=50)
    match_duration_seconds: int = Field(default=0, ge=0, le=86400)
    was_top1: bool = Field(default=False)


class RankTierResponse(BaseModel):
    title: str
    tier: str
    level: int
    color: str
    exp: int
    next_exp: int
    progress: int


class MatchSubmissionResponse(BaseModel):
    status: str
    record_id: str
    is_new_personal_record: bool
    rank: RankTierResponse
    new_unlocked_achievements: List[str]
    total_unlocked_count: int
    highest_score: int
    total_matches: int


class LeaderboardEntry(BaseModel):
    rank: int
    player_name: str
    highest_score: int
    highest_kills: int
    total_matches: int
    rank_tier: str
    rank_color: str
    level: int
    achievements_count: int
    last_played_at: datetime


class TeamLeaderboardResponse(BaseModel):
    period: str
    total_players: int
    leaderboard: List[LeaderboardEntry]


class PlayerCareerResponse(BaseModel):
    player_name: str
    highest_score: int
    highest_kills: int
    max_length: int
    total_matches: int
    total_kills: int
    total_score: int
    used_skins: List[str]
    achievements: Dict[str, Any]
    rank: RankTierResponse
    last_played_at: datetime
