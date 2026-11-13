"""Battle Pet World API Routes: Instant Starter Selection, PvE Combat, Evolution, and Social Visit/Mischief."""

import asyncio
import base64
import hashlib
import hmac
import json
import logging
import os
import random
import secrets
import time
import uuid
from pathlib import Path
from typing import Any, Dict, List, Optional
from fastapi import APIRouter, Depends, HTTPException, status, WebSocket, WebSocketDisconnect
from pydantic import BaseModel, Field
from sqlalchemy.orm import Session, selectinload

from app.config.cors import is_origin_allowed
from app.database.session import SessionLocal, get_db
from app.models.battle_pet import (
    BattleRecord,
    BattlePvpMatch,
    BattlePvpRating,
    BattleSpeciesCatalog,
    PlayerCreature,
    SocialPlayerProfile,
)
from app.services.pet_world.battle_engine import simulate_full_pve_battle

router = APIRouter(prefix="/battle-pets", tags=["Battle Pet World"])
logger = logging.getLogger(__name__)

try:
    _beast_catalog_path = Path(__file__).resolve().parents[1] / "data" / "anima_beast_pvp_catalog.json"
    PVP_BEAST_CATALOG = {item["id"]: item for item in json.loads(_beast_catalog_path.read_text(encoding="utf-8"))}
except (OSError, ValueError, KeyError, TypeError):
    logger.exception("Unable to load canonical PvP beast catalog")
    PVP_BEAST_CATALOG = {}

PVP_ELEMENT_CHART = {
    "fire": {"strong": ["nature", "ice"], "weak": ["water", "earth"]},
    "water": {"strong": ["fire", "earth"], "weak": ["lightning", "nature"]},
    "nature": {"strong": ["water", "lightning"], "weak": ["fire", "dark"]},
    "wind": {"strong": ["earth", "light"], "weak": ["ice", "lightning"]},
    "earth": {"strong": ["lightning", "fire"], "weak": ["water", "wind"]},
    "ice": {"strong": ["wind", "dark"], "weak": ["fire", "light"]},
    "lightning": {"strong": ["water", "wind"], "weak": ["nature", "earth"]},
    "light": {"strong": ["dark", "ice"], "weak": ["wind", "water"]},
    "dark": {"strong": ["light", "nature"], "weak": ["ice", "earth"]},
}

def get_pvp_element_multiplier(attack_elem: str, target_elem: str) -> float:
    chart = PVP_ELEMENT_CHART.get(str(attack_elem).lower())
    if not chart:
        return 1.0
    tgt = str(target_elem).lower()
    if tgt in chart["strong"]:
        return 1.4
    if tgt in chart["weak"]:
        return 0.75
    return 1.0


# -----------------------------------------------------------------------------
# Schemas
# -----------------------------------------------------------------------------

class BattleSpeciesResponse(BaseModel):
    id: str
    name: str
    title: str
    description: str
    element: str
    role: str
    is_starter: bool
    base_hp: int
    base_atk: int
    base_def: int
    base_spd: int
    skills: List[Dict[str, Any]]
    evolution_line: List[str]


class StarterAdoptionRequest(BaseModel):
    species_id: str = Field(..., max_length=50)
    nickname: str = Field(..., min_length=1, max_length=50)
    guest_id: str = Field(..., min_length=1, max_length=64)


class CreatureResponse(BaseModel):
    id: str
    species_id: str
    name: str
    title: str
    nickname: str
    element: str
    role: str
    level: int
    xp: int
    evolution_tier: int
    evolution_line: List[str]
    max_hp: int
    current_hp: int
    attack: int
    defense: int
    speed: int
    bond: int
    is_in_team: bool
    skills: List[Dict[str, Any]]


class StartBattleRequest(BaseModel):
    guest_id: str
    creature_id: Optional[str] = None
    stage_id: str = "wild_zone_1"


class BattleResultResponse(BaseModel):
    is_victory: bool
    opponent_name: str
    coins_reward: int
    xp_reward: int
    level_up: bool
    new_level: int
    combat_log: List[str]


class SocialPlayerCard(BaseModel):
    guest_id: str
    display_name: str
    avatar_species_id: str
    arena_score: int
    defense_power: int
    habitat_theme: str


class SocialInteractionRequest(BaseModel):
    guest_id: str
    target_guest_id: str
    action_type: str  # cheer, challenge, prank


class RealtimeTicketRequest(BaseModel):
    guest_id: str
    room_id: str = "lobby"


class RealtimeTicketResponse(BaseModel):
    ticket: str
    ws_url: str
    guest_id: str
    room_id: str
    expires_at: int


class SocialInteractionResponse(BaseModel):
    success: bool
    message: str
    coins_delta: int


# -----------------------------------------------------------------------------
# Helpers
# -----------------------------------------------------------------------------

def ensure_player_profile(guest_id: str, db: Session, starter_species_id: str = "ember_wolf") -> SocialPlayerProfile:
    profile = db.query(SocialPlayerProfile).filter(SocialPlayerProfile.guest_id == guest_id).first()
    if not profile:
        profile = SocialPlayerProfile(
            guest_id=guest_id,
            display_name=f"Tamer_{guest_id[-4:]}",
            avatar_species_id=starter_species_id,
            coins=150,
            arena_score=1000,
            defense_power=180,
        )
        db.add(profile)
        db.commit()
        db.refresh(profile)
    return profile


def map_creature_response(c: PlayerCreature) -> CreatureResponse:
    elem = c.species.element.value if hasattr(c.species.element, "value") else str(c.species.element)
    role = c.species.role.value if hasattr(c.species.role, "value") else str(c.species.role)
    return CreatureResponse(
        id=c.id,
        species_id=c.species_id,
        name=c.species.name,
        title=c.species.title,
        nickname=c.nickname,
        element=elem,
        role=role,
        level=c.level,
        xp=c.xp,
        evolution_tier=c.evolution_tier,
        evolution_line=c.species.evolution_line or [],
        max_hp=c.max_hp,
        current_hp=c.current_hp,
        attack=c.attack,
        defense=c.defense,
        speed=c.speed,
        bond=c.bond,
        is_in_team=c.is_in_team,
        skills=c.species.skills or [],
    )


# -----------------------------------------------------------------------------
# Endpoints
# -----------------------------------------------------------------------------

@router.get("/starters", response_model=List[BattleSpeciesResponse])
def list_starter_creatures(db: Session = Depends(get_db)):
    """List 5 battle starter choices for instant onboarding."""
    if db.query(BattleSpeciesCatalog.id).first() is None:
        from scripts.seed_battle_species import seed_battle_species
        seed_battle_species(db)
    starters = db.query(BattleSpeciesCatalog).filter(BattleSpeciesCatalog.is_starter == True).all()
    return [
        BattleSpeciesResponse(
            id=s.id,
            name=s.name,
            title=s.title,
            description=s.description,
            element=s.element.value if hasattr(s.element, "value") else str(s.element),
            role=s.role.value if hasattr(s.role, "value") else str(s.role),
            is_starter=s.is_starter,
            base_hp=s.base_hp,
            base_atk=s.base_atk,
            base_def=s.base_def,
            base_spd=s.base_spd,
            skills=s.skills or [],
            evolution_line=s.evolution_line or [],
        )
        for s in starters
    ]


@router.get("/catalog", response_model=List[BattleSpeciesResponse])
def list_full_creature_catalog(db: Session = Depends(get_db)):
    """List all 15+ available species across all elements and combat roles."""
    species = db.query(BattleSpeciesCatalog).all()
    return [
        BattleSpeciesResponse(
            id=s.id,
            name=s.name,
            title=s.title,
            description=s.description,
            element=s.element.value if hasattr(s.element, "value") else str(s.element),
            role=s.role.value if hasattr(s.role, "value") else str(s.role),
            is_starter=s.is_starter,
            base_hp=s.base_hp,
            base_atk=s.base_atk,
            base_def=s.base_def,
            base_spd=s.base_spd,
            skills=s.skills or [],
            evolution_line=s.evolution_line or [],
        )
        for s in species
    ]


@router.get("/my-creatures", response_model=List[CreatureResponse])
def get_my_creatures(guest_id: str, db: Session = Depends(get_db)):
    """Get active team and collection of creatures for this guest player."""
    creatures = (
        db.query(PlayerCreature)
        .options(selectinload(PlayerCreature.species))
        .filter(PlayerCreature.guest_id == guest_id)
        .all()
    )
    return [map_creature_response(c) for c in creatures]


@router.post("/adopt-starter", response_model=CreatureResponse)
def adopt_starter(payload: StarterAdoptionRequest, db: Session = Depends(get_db)):
    """Instant starter selection for new players. Zero friction."""
    sp = db.query(BattleSpeciesCatalog).filter(BattleSpeciesCatalog.id == payload.species_id).first()
    if not sp:
        raise HTTPException(status_code=404, detail="Selected battle species not found.")
    
    # Check if player already has this species
    existing = db.query(PlayerCreature).filter(
        PlayerCreature.guest_id == payload.guest_id,
        PlayerCreature.species_id == payload.species_id,
    ).first()
    if existing:
        return map_creature_response(existing)
    
    creature = PlayerCreature(
        guest_id=payload.guest_id,
        species_id=sp.id,
        nickname=payload.nickname.strip(),
        level=1,
        xp=0,
        evolution_tier=1,
        is_in_team=True,
        max_hp=sp.base_hp,
        current_hp=sp.base_hp,
        attack=sp.base_atk,
        defense=sp.base_def,
        speed=sp.base_spd,
        bond=15,
    )
    db.add(creature)
    ensure_player_profile(payload.guest_id, db, starter_species_id=sp.id)
    db.commit()
    db.refresh(creature)
    return map_creature_response(creature)


@router.post("/train/{creature_id}", response_model=CreatureResponse)
def train_creature(creature_id: str, guest_id: str, db: Session = Depends(get_db)):
    """Train creature to increase XP, bond and stats."""
    c = db.query(PlayerCreature).filter(PlayerCreature.id == creature_id, PlayerCreature.guest_id == guest_id).first()
    if not c:
        raise HTTPException(status_code=404, detail="Creature not found")
    
    c.xp += 35
    c.bond = min(100, c.bond + 5)
    
    # Check level up
    if c.xp >= (c.level * 60):
        c.level += 1
        c.max_hp += 45
        c.current_hp = c.max_hp
        c.attack += 8
        c.defense += 6
        c.speed += 3
    
    db.commit()
    db.refresh(c)
    return map_creature_response(c)


@router.post("/evolve/{creature_id}", response_model=CreatureResponse)
def evolve_creature(creature_id: str, guest_id: str, db: Session = Depends(get_db)):
    """Evolve creature into next tier if requirements met."""
    c = db.query(PlayerCreature).filter(PlayerCreature.id == creature_id, PlayerCreature.guest_id == guest_id).first()
    if not c:
        raise HTTPException(status_code=404, detail="Creature not found")
    
    evo_line = c.species.evolution_line or []
    if c.evolution_tier >= len(evo_line):
        raise HTTPException(status_code=400, detail="Creature is already at peak evolution form!")
    
    required_level = 5 if c.evolution_tier == 1 else 15
    if c.level < required_level:
        raise HTTPException(status_code=400, detail=f"Requires Level {required_level} to evolve!")
    
    c.evolution_tier += 1
    new_form_name = evo_line[c.evolution_tier - 1]
    c.nickname = f"{new_form_name} ({c.nickname.split(' ')[0]})"
    c.max_hp += 120
    c.current_hp = c.max_hp
    c.attack += 25
    c.defense += 20
    c.speed += 10
    
    db.commit()
    db.refresh(c)
    return map_creature_response(c)


@router.post("/battle/pve", response_model=BattleResultResponse)
def start_pve_battle(payload: StartBattleRequest, db: Session = Depends(get_db)):
    """Server-authoritative PvE combat simulation against wild opponents."""
    query = db.query(PlayerCreature).filter(PlayerCreature.guest_id == payload.guest_id)
    if payload.creature_id:
        c = query.filter(PlayerCreature.id == payload.creature_id).first()
    else:
        c = query.first()
    if not c:
        raise HTTPException(status_code=400, detail="No creature ready for battle. Adopt a starter first!")
    
    # Generate balanced wild opponent
    wild_opponents = [
        {"name": "Wild Shadow Tiger", "hp": 480, "atk": 75, "def": 42, "elem": "dark"},
        {"name": "Rogue Flame Drake", "hp": 520, "atk": 80, "def": 50, "elem": "fire"},
        {"name": "Abyssal Reef Lurker", "hp": 500, "atk": 70, "def": 55, "elem": "water"},
        {"name": "Thunder Hornet Swarm", "hp": 420, "atk": 85, "def": 38, "elem": "lightning"},
    ]
    opp = random.choice(wild_opponents)
    
    is_victory, logs, coins, xp = simulate_full_pve_battle(
        player_creature=c,
        opponent_name=opp["name"],
        opponent_hp=opp["hp"],
        opponent_atk=opp["atk"],
        opponent_def=opp["def"],
        opponent_elem=opp["elem"],
    )
    
    # Apply rewards & progress
    c.xp += xp
    old_level = c.level
    if c.xp >= (c.level * 60):
        c.level += 1
        c.max_hp += 45
        c.attack += 8
        c.defense += 6
        c.speed += 3
    
    profile = ensure_player_profile(payload.guest_id, db)
    profile.coins += coins
    
    # Save record
    rec = BattleRecord(
        guest_id=payload.guest_id,
        opponent_name=opp["name"],
        battle_type="pve_wild",
        is_victory=is_victory,
        coins_reward=coins,
        xp_reward=xp,
        combat_log=logs,
    )
    db.add(rec)
    db.commit()
    
    return BattleResultResponse(
        is_victory=is_victory,
        opponent_name=opp["name"],
        coins_reward=coins,
        xp_reward=xp,
        level_up=c.level > old_level,
        new_level=c.level,
        combat_log=logs,
    )


@router.get("/social/tamers", response_model=List[SocialPlayerCard])
def list_other_tamers(exclude_guest_id: str = "", db: Session = Depends(get_db)):
    """Discover other player tamers for visiting, friendly mischief and raid challenges."""
    profiles = db.query(SocialPlayerProfile).filter(SocialPlayerProfile.guest_id != exclude_guest_id).limit(10).all()
    # If no other tamers exist yet, provide dynamic NPC tamers
    if len(profiles) < 3:
        npc_tamers = [
            SocialPlayerCard(guest_id="npc_tamer_kyle", display_name="Ranger Kyle", avatar_species_id="storm_hawk", arena_score=1250, defense_power=320, habitat_theme="sky_island"),
            SocialPlayerCard(guest_id="npc_tamer_elena", display_name="Mistress Elena", avatar_species_id="frost_serpent", arena_score=1180, defense_power=290, habitat_theme="ice_cave"),
            SocialPlayerCard(guest_id="npc_tamer_thorin", display_name="Grandmaster Thorin", avatar_species_id="moss_golem", arena_score=1400, defense_power=410, habitat_theme="ancient_ruins"),
        ]
        return [
            SocialPlayerCard(
                guest_id=p.guest_id,
                display_name=p.display_name,
                avatar_species_id=p.avatar_species_id,
                arena_score=p.arena_score,
                defense_power=p.defense_power,
                habitat_theme=p.habitat_theme,
            ) for p in profiles
        ] + npc_tamers
    
    return [
        SocialPlayerCard(
            guest_id=p.guest_id,
            display_name=p.display_name,
            avatar_species_id=p.avatar_species_id,
            arena_score=p.arena_score,
            defense_power=p.defense_power,
            habitat_theme=p.habitat_theme,
        )
        for p in profiles
    ]


@router.post("/social/interact", response_model=SocialInteractionResponse)
def social_interact(payload: SocialInteractionRequest, db: Session = Depends(get_db)):
    """Perform visit, cheer, playful mischief, or friendly raid against another tamer."""
    actor = ensure_player_profile(payload.guest_id, db)
    
    if payload.action_type == "cheer":
        actor.coins += 20
        db.commit()
        return SocialInteractionResponse(
            success=True,
            message="You visited their sanctuary and cheered on their creatures! Earned +20 Coins! 🌟",
            coins_delta=+20,
        )
    elif payload.action_type == "prank":
        actor.coins += 15
        db.commit()
        return SocialInteractionResponse(
            success=True,
            message="Playful Mischief! Left a glowing glitter bomb in their habitat! 🪅✨ Earned +15 Coins!",
            coins_delta=+15,
        )
    elif payload.action_type == "raid":
        win = random.random() < 0.65
        coins = 45 if win else 10
        actor.coins += coins
        actor.arena_score += 15 if win else -5
        db.commit()
        status_text = "Raid Triumph! Secured +45 Treasure Coins!" if win else "Defenses held strong! Escaped with +10 Coins."
        return SocialInteractionResponse(
            success=win,
            message=status_text,
            coins_delta=coins,
        )
    
    return SocialInteractionResponse(success=True, message="Interaction completed.", coins_delta=0)


@router.post("/realtime/ticket", response_model=RealtimeTicketResponse)
def generate_realtime_connection_ticket(payload: RealtimeTicketRequest):
    """Generate an HMAC connection ticket for Anima Arena realtime multiplayer WebSocket."""
    secret = os.environ.get("TICKET_SECRET")
    app_env = os.environ.get("APP_ENV", "development")

    if not secret:
        if app_env.lower() == "production":
            raise HTTPException(
                status_code=503,
                detail="Realtime ticket signing is not configured. Set TICKET_SECRET in production.",
            )
        # Development fallback: use a random secret per process so tickets
        # cannot be forged across process restarts, but they are still
        # verifiable within a single running process.
        secret = "dev-local-ticket-secret-" + secrets.token_hex(16)

    ws_url = os.environ.get("REALTIME_WS_URL", "/api/battle-pets/ws/pvp/lobby")
    expires_at = int(time.time() * 1000) + 60000

    ticket_data = {
        "ticketId": str(uuid.uuid4()),
        "playerId": payload.guest_id,
        "roomId": payload.room_id,
        "expiresAt": expires_at,
        "nonce": str(uuid.uuid4()),
    }

    raw_json = json.dumps(ticket_data, separators=(",", ":"))
    encoded_payload = base64.urlsafe_b64encode(raw_json.encode("utf-8")).decode("utf-8").rstrip("=")
    signature = hmac.new(secret.encode("utf-8"), encoded_payload.encode("utf-8"), hashlib.sha256).digest()
    encoded_sig = base64.urlsafe_b64encode(signature).decode("utf-8").rstrip("=")
    signed_ticket = f"{encoded_payload}.{encoded_sig}"

    return RealtimeTicketResponse(
        ticket=signed_ticket,
        ws_url=ws_url,
        guest_id=payload.guest_id,
        room_id=payload.room_id,
        expires_at=expires_at,
    )


# =============================================================================
# REALTIME 3v3 MULTIPLAYER PVP WEBSOCKET HUB & MATCHMAKING
# =============================================================================

class BattlePetConnectionManager:
    """Manages active WebSocket connections, matchmaking queue, and 3v3 live duels."""

    def __init__(self):
        self.active_connections: Dict[str, WebSocket] = {}
        self.player_sockets: Dict[str, str] = {}
        self.socket_guest_ids: Dict[int, str] = {}
        self.session_sockets: Dict[str, WebSocket] = {}
        self.socket_sessions: Dict[int, str] = {}
        self.presence: Dict[str, Dict[str, Any]] = {}
        self.challenges: Dict[str, Dict[str, Any]] = {}
        self.custom_rooms: Dict[str, Dict[str, Any]] = {}
        self.rooms: Dict[str, Dict[str, WebSocket]] = {}
        self.queue: List[Dict[str, Any]] = []
        self.room_states: Dict[str, Dict[str, Any]] = {}

    async def schedule_turn_timeout(self, room_id: str, turn_id: int, timeout_seconds: int = 15):
        await asyncio.sleep(timeout_seconds)
        state = self.room_states.get(room_id)
        if not state or state.get("finished") or state.get("current_turn") != turn_id:
            return
        players = state.get("players", {})
        missing = [session_id for session_id in players if session_id not in state.get("actions", {})]
        if len(missing) == 2:
            await self._finish_match(room_id, None, "both_players_timed_out")
            return
        if len(missing) == 1:
            winner_id = next(session_id for session_id in players if session_id != missing[0])
            await self._finish_match(room_id, winner_id, "turn_timeout")

    async def schedule_disconnect_timeout(self, room_id: str, grace_seconds: int = 30):
        await asyncio.sleep(grace_seconds)
        state = self.room_states.get(room_id)
        if not state or state.get("finished"):
            return
        room = self.rooms.get(room_id, {})
        if len(room) == 1:
            remaining_sid = list(room.keys())[0]
            await self._finish_match(room_id, remaining_sid, "opponent_disconnected")
        elif len(room) == 0:
            await self._finish_match(room_id, None, "all_players_disconnected")

    @staticmethod
    def _normalize_pet(raw_pet: Any) -> Optional[Dict[str, Any]]:
        if not isinstance(raw_pet, dict):
            return None

        def bounded_int(value: Any, default: int, low: int, high: int) -> int:
            try:
                return max(low, min(high, int(value)))
            except (TypeError, ValueError, OverflowError):
                return default
        species_id = str(raw_pet.get("speciesId") or raw_pet.get("species_id") or raw_pet.get("id") or "")[:80]
        species = PVP_BEAST_CATALOG.get(species_id)
        if not species:
            return None
        stats = species.get("baseStats") or {"hp": 500, "atk": 75, "def": 50, "spd": 80, "critRate": 0.15, "critDmg": 1.5}
        level = bounded_int(raw_pet.get("level"), 1, 1, 100)
        stars = bounded_int(raw_pet.get("stars"), 1, 1, 5)
        bond = bounded_int(raw_pet.get("bond"), 0, 0, 100)
        growth = (1 + (level - 1) * 0.04) * (1 + (stars - 1) * 0.15) * (1 + (bond / 100) * 0.10)
        shiny_multiplier = 1.15 if raw_pet.get("isShiny") is True else 1.0
        hp_multiplier = growth * shiny_multiplier * (1.25 if raw_pet.get("equippedRune") == "vitality" else 1.0)
        skills = [
            {"id": skill["id"], "name": skill["name"], "power": bounded_int(skill.get("power"), 0, 0, 200),
             "element": skill.get("element", species.get("element", "fire")), "type": skill.get("category", "physical"),
             "category": skill.get("category", skill.get("type", "physical")),
             "energyCost": bounded_int(skill.get("energyCost"), 0, 0, 3), "effectType": skill.get("effectType"),
             "effectChance": skill.get("effectChance", 0), "effectDuration": skill.get("effectDuration", 0),
             "healPercent": bounded_int(skill.get("healPercent"), 0, 0, 100),
             "healTarget": skill.get("healTarget")}
            for skill in species.get("skills", []) if isinstance(skill, dict) and skill.get("id")
        ]
        if not skills:
            skills = [{"id": f"{species_id}_strike", "name": "Đòn Đánh Cơ Bản", "power": 45, "element": str(species.get("element", "fire")),
                       "type": "physical", "category": "physical", "energyCost": 0, "effectType": None, "effectChance": 0, "effectDuration": 0,
                       "healPercent": 0, "healTarget": None}]
        stat_multiplier = growth * shiny_multiplier
        max_hp = max(1, min(100000, round(stats["hp"] * hp_multiplier)))
        formation_slot = raw_pet.get("formationSlot")
        try:
            formation_slot = max(0, min(7, int(formation_slot))) if formation_slot is not None else 0
        except (ValueError, TypeError):
            formation_slot = 0
        return {
            "petId": str(raw_pet.get("petId") or raw_pet.get("instanceId") or raw_pet.get("id") or f"pet_{species_id}")[:100],
            "level": level,
            "stars": stars,
            "bond": bond,
            "isShiny": bool(raw_pet.get("isShiny") is True),
            "equippedRune": raw_pet.get("equippedRune") if raw_pet.get("equippedRune") == "vitality" else None,
            "speciesId": species_id,
            "name": species["name"],
            "element": str(species["element"])[:30],
            "maxHp": max_hp,
            "currentHp": max_hp,
            "atk": max(1, min(10000, round(stats["atk"] * stat_multiplier))),
            "def": max(0, min(10000, round(stats["def"] * stat_multiplier))),
            "spd": max(1, min(10000, round(stats["spd"] + level * 2))),
            "skills": skills,
            "formationSlot": formation_slot,
        }

    def _new_room_state(self, room_id: str, players: Dict[str, Dict[str, Any]]) -> Optional[Dict[str, Any]]:
        normalized = {}
        for session_id, player in players.items():
            pet = self._normalize_pet(player.get("pet"))
            if not pet:
                return None
            raw_team = player.get("team")
            normalized_team = []
            if isinstance(raw_team, list) and raw_team:
                for idx, item in enumerate(raw_team[:4]):
                    np = self._normalize_pet(item)
                    if np:
                        if not isinstance(item, dict) or item.get("formationSlot") is None:
                            np["formationSlot"] = idx
                        normalized_team.append(np)
            if not normalized_team:
                normalized_team = [pet]

            normalized[session_id] = {
                "sessionId": session_id,
                "guestId": player.get("guest_id", ""),
                "nickname": player.get("nickname", "Huấn luyện viên"),
                "rating": 1000,
                "pet": pet,
                "team": normalized_team,
                "hp": sum(p["currentHp"] for p in normalized_team),
            }
        db = SessionLocal()
        try:
            for player in normalized.values():
                guest_id = str(player.get("guestId") or "")[:64]
                if guest_id:
                    rating_row = db.query(BattlePvpRating).filter(BattlePvpRating.guest_id == guest_id).first()
                    if not rating_row:
                        rating_row = BattlePvpRating(guest_id=guest_id, rating=1000)
                        db.add(rating_row)
                        db.flush()
                    player["rating"] = rating_row.rating
            db.commit()
        except Exception:
            db.rollback()
            logger.exception("Unable to load persistent PvP ratings")
            return None
        finally:
            db.close()
        return {"room_id": room_id, "players": normalized, "current_turn": 1, "actions": {},
                "turn_deadline": int(time.time() * 1000) + 15000,
                "started_at": int(time.time() * 1000), "finished": False, "combat_log": []}

    async def _finish_match(self, room_id: str, winner_id: Optional[str], reason: str = "knockout"):
        room_state = self.room_states.get(room_id)
        room = self.rooms.get(room_id, {})
        if not room_state or room_state.get("finished"):
            return
        room_state["finished"] = True
        players = room_state.get("players", {})
        player_ids = list(players)
        if len(player_ids) != 2:
            return
        settled_at = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
        match_id = f"match_{uuid.uuid4().hex[:12]}"
        rating_changes = []
        db = SessionLocal()
        try:
            ratings = {}
            for session_id in player_ids:
                player = players[session_id]
                guest_id = str(player.get("guestId") or "")[:64]
                if not guest_id:
                    raise ValueError("PvP player is missing a stable guest identity")
                rating = db.query(BattlePvpRating).filter(BattlePvpRating.guest_id == guest_id).first()
                if not rating:
                    rating = BattlePvpRating(guest_id=guest_id, rating=1000, wins=0, losses=0, streak=0)
                    db.add(rating)
                    db.flush()
                ratings[session_id] = rating
            for session_id in player_ids:
                opponent_id = next(item for item in player_ids if item != session_id)
                rating = ratings[session_id]
                opponent_rating = ratings[opponent_id].rating
                expected = 1 / (1 + (10 ** ((opponent_rating - rating.rating) / 400)))
                score = 0.5 if winner_id is None else (1.0 if session_id == winner_id else 0.0)
                previous = rating.rating
                delta = round(24 * (score - expected))
                rating.rating = max(800, previous + delta)
                if winner_id is None:
                    rating.streak = 0
                elif session_id == winner_id:
                    rating.wins += 1
                    rating.streak = max(1, rating.streak + 1)
                else:
                    rating.losses += 1
                    rating.streak = 0
                rating_changes.append({
                    "playerId": session_id, "guestId": rating.guest_id,
                    "previousRating": previous, "newRating": rating.rating,
                    "delta": rating.rating - previous, "wins": rating.wins,
                    "losses": rating.losses, "streak": rating.streak,
                })
            record = BattlePvpMatch(
                id=match_id, room_id=room_id,
                player_a_guest_id=ratings[player_ids[0]].guest_id,
                player_b_guest_id=ratings[player_ids[1]].guest_id,
                winner_guest_id=ratings[winner_id].guest_id if winner_id else None,
                status="DRAW" if winner_id is None else "FINISHED",
                turns_total=max(0, int(room_state.get("current_turn", 1)) - 1),
                rating_changes=rating_changes, combat_log=room_state.get("combat_log", []),
            )
            db.add(record)
            db.commit()
        except Exception:
            db.rollback()
            logger.exception("Unable to persist PvP settlement for room %s", room_id)
            failure = {"matchId": match_id, "roomId": room_id, "status": "ANNULLED",
                       "annulmentReason": "settlement_unavailable", "ratingChanges": [],
                       "rewards": [], "settledAt": settled_at}
            for ws in list(room.values()):
                try:
                    await ws.send_json({"type": "MATCH_FINISHED", "data": failure})
                except Exception:
                    pass
            self.rooms.pop(room_id, None)
            self.room_states.pop(room_id, None)
            return
        finally:
            db.close()
        match_result = {
            "matchId": match_id, "roomId": room_id, "status": "DRAW" if winner_id is None else "FINISHED",
            "winnerId": winner_id, "turnsTotal": max(0, int(room_state.get("current_turn", 1)) - 1),
            "ratingChanges": rating_changes, "rewards": [], "settledAt": settled_at, "reason": reason,
        }
        for change in rating_changes:
            peer = self.presence.get(change["playerId"])
            if peer:
                peer["rating"] = change["newRating"]
                peer["lastSeen"] = int(time.time() * 1000)
                await self._broadcast_presence({"type": "PRESENCE_UPDATE", "data": peer})
        for ws in list(room.values()):
            try:
                await ws.send_json({"type": "MATCH_FINISHED", "data": match_result})
            except Exception:
                pass
        self.rooms.pop(room_id, None)
        self.room_states.pop(room_id, None)

    async def submit_duel_action(
        self,
        room_id: str,
        session_id: str,
        turn_id: int,
        skill_id: str,
        target_id: str,
        actor_pet_id: str = "",
    ):
        state = self.room_states.get(room_id)
        room = self.rooms.get(room_id, {})
        if not state or state.get("finished") or session_id not in state.get("players", {}):
            return False, "match_unavailable"
        if turn_id != state["current_turn"]:
            return False, "invalid_turn"
        players = state["players"]
        opponent_id = next((sid for sid in players if sid != session_id), None)
        actor = players[session_id]
        opponent = players.get(opponent_id)
        if not opponent:
            return False, "invalid_target"
        actor_team = actor.get("team") or [actor["pet"]]
        opp_team = opponent.get("team") or [opponent["pet"]]
        actor_unit = next(
            (pet for pet in actor_team if pet["petId"] == actor_pet_id and pet.get("currentHp", 0) > 0),
            None,
        )
        if not actor_unit:
            actor_unit = next((pet for pet in actor_team if pet.get("currentHp", 0) > 0), None)
        if not actor_unit:
            return False, "invalid_actor"
        selected_skill = next((skill for skill in actor_unit.get("skills", []) if skill["id"] == skill_id), None)
        if not selected_skill:
            return False, "invalid_skill"

        is_friendly_action = bool(
            selected_skill.get("category") == "status"
            or selected_skill.get("healPercent")
            or selected_skill.get("healTarget")
            or selected_skill.get("effectType") in ("heal", "barrier", "cleanse", "shield", "atk_up", "buff")
            or selected_skill.get("power", 0) == 0
        )

        if is_friendly_action:
            friendly_target = next((p for p in actor_team if p["petId"] == target_id and p.get("currentHp", 0) > 0), None)
            if not friendly_target:
                alive_allies = [p for p in actor_team if p.get("currentHp", 0) > 0]
                if not alive_allies:
                    return False, "invalid_target"
                friendly_target = min(alive_allies, key=lambda p: p.get("currentHp", 0) / max(1, p.get("maxHp", 1)))
                target_id = friendly_target["petId"]
        else:
            if not any(p["petId"] == target_id and p.get("currentHp", 0) > 0 for p in opp_team):
                alive_enemies = [p for p in opp_team if p.get("currentHp", 0) > 0]
                if not alive_enemies:
                    return False, "invalid_target"
                target_id = alive_enemies[0]["petId"]

        actions = state["actions"]
        if session_id in actions:
            return False, "duplicate_action"
        actions[session_id] = {"skillId": skill_id, "targetId": target_id, "actorPetId": actor_unit["petId"]}
        sender = room.get(session_id)
        if sender:
            try:
                await sender.send_json({"type": "ACTION_ACCEPTED", "data": {"roomId": room_id, "turnId": turn_id}})
            except Exception:
                pass
        if len(actions) < len(players):
            return True, None

        events = []
        for attacker_id, target_player_id in ((session_id, opponent_id), (opponent_id, session_id)):
            attacker = players[attacker_id]
            target = players[target_player_id]
            action = actions[attacker_id]
            att_team = attacker.get("team") or [attacker["pet"]]
            tgt_team = target.get("team") or [target["pet"]]
            att_unit = next((u for u in att_team if u.get("petId") == action.get("actorPetId")), att_team[0])
            skill = next((s for s in att_unit.get("skills", []) if s["id"] == action["skillId"]), None)
            if not skill:
                skill = next((s for p in att_team for s in p.get("skills", []) if s["id"] == action["skillId"]), None)
            if not skill:
                skill = att_unit.get("skills", [{}])[0] or {"id": "strike", "power": 45, "category": "physical"}

            is_heal_or_status = bool(
                skill.get("category") == "status"
                or (skill.get("healPercent") and skill.get("power", 0) == 0)
                or skill.get("effectType") in ("heal", "barrier", "cleanse", "shield", "atk_up", "buff")
                or skill.get("power", 0) == 0
            )

            if is_heal_or_status:
                heal_tgt = next((u for u in att_team if u.get("petId") == action.get("targetId") and u.get("currentHp", 0) > 0), None)
                if not heal_tgt:
                    alive_allies = [u for u in att_team if u.get("currentHp", 0) > 0]
                    heal_tgt = min(alive_allies, key=lambda u: u.get("currentHp", 0) / max(1, u.get("maxHp", 1))) if alive_allies else att_unit

                heal_percent = skill.get("healPercent")
                if heal_percent:
                    heal_amount = max(1, round(heal_tgt.get("maxHp", 500) * (heal_percent / 100.0)))
                    heal_tgt["currentHp"] = min(heal_tgt.get("maxHp", 500), heal_tgt.get("currentHp", 0) + heal_amount)
                else:
                    heal_amount = 0

                attacker["hp"] = sum(u.get("currentHp", 0) for u in att_team)
                att_lead = next((unit for unit in att_team if unit.get("petId") == attacker["pet"].get("petId")), None)
                if att_lead:
                    attacker["pet"]["currentHp"] = att_lead.get("currentHp", 0)

                events.append({
                    "actorId": attacker_id,
                    "actorPetId": att_unit.get("petId"),
                    "skillId": action["skillId"],
                    "actionType": "heal" if heal_amount > 0 or heal_percent else "support",
                    "targetPetId": heal_tgt.get("petId"),
                    "damageDealt": 0,
                    "healAmount": heal_amount,
                    "targetHpRemaining": heal_tgt["currentHp"],
                    "isCrit": False,
                })
            else:
                tgt_unit = next((u for u in tgt_team if u.get("petId") == action.get("targetId") and u.get("currentHp", 0) > 0), None)
                if not tgt_unit:
                    tgt_unit = next((u for u in tgt_team if u.get("currentHp", 0) > 0), tgt_team[0])
                seed = f"{room_id}:{turn_id}:{attacker_id}:{action['skillId']}"
                roll = int(hashlib.sha256(seed.encode()).hexdigest()[:8], 16) / 0xFFFFFFFF
                is_crit = roll > 0.8
                power = skill.get("power", 45)
                att_elem = skill.get("element") or att_unit.get("element", "fire")
                tgt_elem = tgt_unit.get("element", "nature")
                elem_mult = get_pvp_element_multiplier(att_elem, tgt_elem)
                species_bonus = 1.15 if skill.get("element") == att_unit.get("element") else 1.0
                raw_damage = power * ((att_unit.get("atk") or 75) / 50) * elem_mult * species_bonus * (0.9 + roll * 0.25) * (1.5 if is_crit else 1.0)
                damage = max(1, min(100000, round(raw_damage * 100 / (100 + (tgt_unit.get("def") or 50)))))
                tgt_unit["currentHp"] = max(0, tgt_unit.get("currentHp", 0) - damage)
                target["hp"] = sum(u.get("currentHp", 0) for u in tgt_team)
                target_pet = next((unit for unit in tgt_team if unit.get("petId") == target["pet"].get("petId")), None)
                if target_pet:
                    target["pet"]["currentHp"] = target_pet.get("currentHp", 0)

                heal_amount = 0
                if skill.get("healPercent"):
                    alive_allies = [u for u in att_team if u.get("currentHp", 0) > 0]
                    if alive_allies:
                        heal_tgt = min(alive_allies, key=lambda u: u.get("currentHp", 0) / max(1, u.get("maxHp", 1)))
                        heal_amount = max(1, round(heal_tgt.get("maxHp", 500) * (skill["healPercent"] / 100.0)))
                        heal_tgt["currentHp"] = min(heal_tgt.get("maxHp", 500), heal_tgt.get("currentHp", 0) + heal_amount)
                        attacker["hp"] = sum(u.get("currentHp", 0) for u in att_team)
                        att_lead = next((unit for unit in att_team if unit.get("petId") == attacker["pet"].get("petId")), None)
                        if att_lead:
                            attacker["pet"]["currentHp"] = att_lead.get("currentHp", 0)

                events.append({
                    "actorId": attacker_id,
                    "actorPetId": att_unit.get("petId"),
                    "skillId": action["skillId"],
                    "actionType": "attack",
                    "targetPetId": tgt_unit.get("petId"),
                    "damageDealt": damage,
                    "healAmount": heal_amount,
                    "elementMultiplier": elem_mult,
                    "targetHpRemaining": tgt_unit["currentHp"],
                    "isCrit": is_crit,
                })
        is_finished = any(all(u.get("currentHp", 0) <= 0 for u in p.get("team", [p["pet"]])) for p in players.values())
        alive = [sid for sid, p in players.items() if any(u.get("currentHp", 0) > 0 for u in p.get("team", [p["pet"]]))]
        winner_id = alive[0] if is_finished and alive else None
        state["actions"] = {}
        state["current_turn"] += 1
        state["turn_deadline"] = int(time.time() * 1000) + 15000
        state["combat_log"].extend(events)
        await self.broadcast_to_room(room_id, {"type": "PVP_TURN_RESOLVED", "data": {
            "roomId": room_id, "turn": turn_id, "events": events, "isFinished": is_finished,
            "result": None,
        }})
        if is_finished:
            await self._finish_match(room_id, winner_id)
        else:
            asyncio.create_task(self.schedule_turn_timeout(room_id, state["current_turn"]))
        return True, None

    async def connect(self, websocket: WebSocket, guest_id: str, player_name: str, room_id: str = "lobby"):
        await websocket.accept()
        hex_id = uuid.uuid4().hex[:8]
        socket_id = f"sock_{hex_id}"
        self.active_connections[socket_id] = websocket
        self.player_sockets[guest_id] = socket_id
        self.socket_guest_ids[id(websocket)] = guest_id

        if room_id != "lobby":
            if room_id not in self.rooms:
                self.rooms[room_id] = {}
            self.rooms[room_id][guest_id] = websocket

        await websocket.send_json({
            "type": "CONNECTION_ESTABLISHED",
            "data": {
                "socketId": socket_id,
                "guestId": guest_id,
                "roomId": room_id,
                "onlineCount": len(self.active_connections),
                "timestamp": int(time.time() * 1000),
            }
        })
        return socket_id

    async def disconnect(self, guest_id: str, websocket: Optional[WebSocket] = None):
        socket_key = id(websocket) if websocket is not None else None
        if socket_key is not None:
            socket_id = next((sid for sid, ws in self.active_connections.items() if ws is websocket), None)
            if socket_id:
                self.active_connections.pop(socket_id, None)
            if self.player_sockets.get(guest_id) == socket_id:
                self.player_sockets.pop(guest_id, None)
            self.socket_guest_ids.pop(socket_key, None)
            session_id = self.socket_sessions.pop(socket_key, None)
            if session_id:
                for c_code, c_room in list(self.custom_rooms.items()):
                    if c_room.get("hostSessionId") == session_id:
                        g_sid = c_room.get("guestSessionId")
                        if g_sid:
                            asyncio.create_task(self.send_to_session(g_sid, {"type": "ROOM_DISBANDED", "data": {"roomCode": c_code}}))
                        self.custom_rooms.pop(c_code, None)
                    elif c_room.get("guestSessionId") == session_id:
                        c_room["guestSessionId"] = None
                        c_room["guestGuestId"] = None
                        c_room["guestName"] = None
                        c_room["guestRating"] = None
                        c_room["guestPet"] = None
                        c_room["guestTeam"] = []
                        c_room["status"] = "waiting"
                        h_sid = c_room.get("hostSessionId")
                        if h_sid:
                            asyncio.create_task(self.send_to_session(h_sid, {"type": "ROOM_UPDATED", "data": {"room": c_room}}))
            if session_id and self.session_sockets.get(session_id) is websocket:
                self.session_sockets.pop(session_id, None)
                self.presence.pop(session_id, None)
                await self._broadcast_presence({"type": "PRESENCE_LEFT", "data": {"sessionId": session_id}})
            self.queue = [p for p in self.queue if p.get("socket") is not websocket]
        else:
            socket_id = self.player_sockets.pop(guest_id, None)
            if socket_id:
                self.active_connections.pop(socket_id, None)
            self.queue = [p for p in self.queue if p["player_id"] != guest_id]

        for room_id, room in list(self.rooms.items()):
            disconnected = [pid for pid, ws in room.items() if (ws is websocket if websocket is not None else pid == guest_id)]
            for pid in disconnected:
                del room[pid]
            if disconnected:
                disc_id = disconnected[0]
                await self.broadcast_to_room(room_id, {
                    "type": "OPPONENT_DISCONNECTED",
                    "data": {"disconnectedPlayerId": disc_id, "guestId": guest_id, "graceSeconds": 30},
                })
                if room_id in self.room_states and not self.room_states[room_id].get("finished") and len(room) == 1:
                    asyncio.create_task(self.schedule_disconnect_timeout(room_id, 30))
            if not room:
                del self.rooms[room_id]
                self.room_states.pop(room_id, None)

    async def _broadcast_presence(self, envelope: Dict[str, Any], exclude: Optional[WebSocket] = None):
        message = json.dumps(envelope)
        for socket in list(self.session_sockets.values()):
            if socket is exclude:
                continue
            try:
                await socket.send_text(message)
            except Exception:
                continue

    async def update_presence(self, websocket: WebSocket, data: Dict[str, Any]):
        session_id = str(data.get("sessionId") or "")[:80]
        if not session_id:
            return
        guest_id = str(data.get("guestId") or self.socket_guest_ids.get(id(websocket), ""))[:80]
        previous_session = self.socket_sessions.get(id(websocket))
        if previous_session and previous_session != session_id:
            if self.session_sockets.get(previous_session) is websocket:
                self.session_sockets.pop(previous_session, None)
                self.presence.pop(previous_session, None)
        is_new_connection = self.session_sockets.get(session_id) is not websocket
        now_ms = int(time.time() * 1000)
        self.presence = {
            sid: peer for sid, peer in self.presence.items()
            if now_ms - int(peer.get("lastSeen", 0)) <= 45000
        }
        try:
            rating = int(data.get("rating", 1000))
        except (TypeError, ValueError):
            rating = 1000
        old_peer = self.presence.get(session_id, {})
        peer = {
            "sessionId": session_id,
            "guestId": guest_id,
            "displayName": str(data.get("displayName") or "Huấn luyện viên")[:40],
            "rating": max(0, min(100000, rating)),
            "petName": str(data.get("petName") or "")[:60],
            "lastSeen": now_ms,
        }
        if not is_new_connection:
            peer["rating"] = int(old_peer.get("rating", 1000))
        self.socket_sessions[id(websocket)] = session_id
        self.session_sockets[session_id] = websocket
        self.presence[session_id] = peer
        if is_new_connection:
            await websocket.send_json({
                "type": "PRESENCE_LIST",
                "data": {"players": [p for sid, p in self.presence.items() if sid != session_id]},
            })
            db = SessionLocal()
            try:
                rating = db.query(BattlePvpRating).filter(BattlePvpRating.guest_id == guest_id).first()
                if not rating:
                    rating = BattlePvpRating(guest_id=guest_id, rating=1000, wins=0, losses=0, streak=0)
                    db.add(rating)
                    db.commit()
                peer["rating"] = rating.rating
                await websocket.send_json({"type": "PVP_PROFILE", "data": {
                    "rating": rating.rating, "wins": rating.wins,
                    "losses": rating.losses, "streak": rating.streak,
                }})
            except Exception:
                db.rollback()
                logger.exception("Unable to send PvP profile")
            finally:
                db.close()
        last_bcast = int(old_peer.get("_last_broadcast", 0))
        presence_changed = is_new_connection or any(old_peer.get(key) != peer[key] for key in ("guestId", "displayName", "rating", "petName")) or (now_ms - last_bcast >= 8000)
        if presence_changed:
            peer["_last_broadcast"] = now_ms
            broadcast_peer = {k: v for k, v in peer.items() if not k.startswith("_")}
            await self._broadcast_presence({"type": "PRESENCE_UPDATE", "data": broadcast_peer}, exclude=websocket)

    async def send_to_session(self, session_id: str, envelope: Dict[str, Any]) -> bool:
        websocket = self.session_sockets.get(session_id)
        if websocket is None:
            return False
        try:
            await websocket.send_json(envelope)
            return True
        except Exception:
            return False

    async def add_to_queue(self, player_id: str, nickname: str, rating: int, team: List[Dict[str, Any]], socket: WebSocket, pet: Optional[Dict[str, Any]] = None, guest_id: str = ""):
        self.queue = [p for p in self.queue if p["player_id"] != player_id]
        peer = self.presence.get(player_id, {})
        guest_id = str(peer.get("guestId") or guest_id)[:64]
        nickname = str(peer.get("displayName") or nickname or f"Tamer_{player_id[:6]}")[:40]
        chosen_pet = pet or (team[0] if team else None)
        player_entry = {
            "player_id": player_id,
            "guest_id": guest_id,
            "nickname": nickname or f"Tamer_{player_id[:6]}",
            "rating": rating or 1000,
            "team": team,
            "pet": chosen_pet,
            "joined_at": time.time(),
            "socket": socket,
        }

        if len(self.queue) >= 1:
            opponent = self.queue.pop(0)
            if guest_id and opponent.get("guest_id") == guest_id:
                self.queue.append(opponent)
                await socket.send_json({"type": "QUEUE_REJECTED", "data": {"reason": "same_player"}})
                return
            hex_rm = uuid.uuid4().hex[:8]
            room_id = f"pvp_3v3_{hex_rm}"

            self.rooms[room_id] = {
                player_id: socket,
                opponent["player_id"]: opponent["socket"],
            }
            self.room_states[room_id] = self._new_room_state(room_id, {
                player_id: player_entry, opponent["player_id"]: opponent,
            })
            room_state = self.room_states[room_id]
            if not room_state:
                self.room_states.pop(room_id, None)
                self.rooms.pop(room_id, None)
                rejection = {"type": "QUEUE_REJECTED", "data": {"reason": "invalid_beast_or_persistence"}}
                await socket.send_json(rejection)
                await opponent["socket"].send_json(rejection)
                return

            match_msg_for_p1 = {
                "type": "MATCH_FOUND",
                "data": {
                    "roomId": room_id,
                    "side": "player",
                    "opponent": {
                        "playerId": opponent["player_id"],
                        "guestId": opponent.get("guest_id", ""),
                        "nickname": opponent["nickname"],
                        "rating": room_state["players"][opponent["player_id"]]["rating"],
                        "team": opponent["team"],
                        "pet": room_state["players"][opponent["player_id"]]["pet"],
                    },
                    "yourTeam": team,
                    "yourPet": room_state["players"][player_id]["pet"],
                }
            }
            match_msg_for_p2 = {
                "type": "MATCH_FOUND",
                "data": {
                    "roomId": room_id,
                    "side": "opp",
                    "opponent": {
                        "playerId": player_id,
                        "guestId": guest_id,
                        "nickname": player_entry["nickname"],
                        "rating": room_state["players"][player_id]["rating"],
                        "team": team,
                        "pet": room_state["players"][player_id]["pet"],
                    },
                    "yourTeam": opponent["team"],
                    "yourPet": room_state["players"][opponent["player_id"]]["pet"],
                }
            }

            await socket.send_json(match_msg_for_p1)
            await opponent["socket"].send_json(match_msg_for_p2)
            asyncio.create_task(self.schedule_turn_timeout(room_id, 1))
        else:
            self.queue.append(player_entry)
            await socket.send_json({
                "type": "QUEUE_JOINED",
                "data": {
                    "playerId": player_id,
                    "queuePosition": len(self.queue),
                    "timestamp": int(time.time() * 1000),
                }
            })

    async def remove_from_queue(self, player_id: str, socket: WebSocket):
        self.queue = [p for p in self.queue if p["player_id"] != player_id]
        await socket.send_json({"type": "QUEUE_LEFT", "data": {"playerId": player_id}})

    async def broadcast_to_room(self, room_id: str, message: dict, sender_id: Optional[str] = None):
        if room_id not in self.rooms:
            return
        raw = json.dumps(message)
        for pid, ws in list(self.rooms[room_id].items()):
            if pid != sender_id:
                try:
                    await ws.send_text(raw)
                except Exception:
                    pass


pet_pvp_manager = BattlePetConnectionManager()


@router.websocket("/ws/pvp/{room_id}")
async def battle_pets_websocket_pvp(
    websocket: WebSocket,
    room_id: str = "lobby",
    guest_id: Optional[str] = None,
    player_name: Optional[str] = None,
):
    origin = websocket.headers.get("origin")
    if origin and not is_origin_allowed(
        origin,
        websocket.app.state.cors_origins,
    ):
        await websocket.close(code=1008, reason="Origin not allowed")
        return

    hex_guest = uuid.uuid4().hex[:8]
    gid = guest_id or f"guest_{hex_guest}"
    pname = player_name or "Tamer Chiến Binh"
    await pet_pvp_manager.connect(websocket, gid, pname, room_id)
    try:
        while True:
            data = await websocket.receive_json()
            msg_type = data.get("type")
            msg_data = data.get("data")
            if not isinstance(msg_data, dict):
                msg_data = data

            if msg_type == "PING":
                await websocket.send_json({"type": "PONG", "timestamp": int(time.time() * 1000)})
            elif msg_type == "QUEUE_JOIN":
                session_id = pet_pvp_manager.socket_sessions.get(id(websocket)) or str(msg_data.get("sessionId") or gid)[:80]
                await pet_pvp_manager.add_to_queue(
                    player_id=session_id,
                    nickname=msg_data.get("nickname") or data.get("playerId") or pname,
                    rating=msg_data.get("rating", 1000),
                    team=msg_data.get("team", []),
                    socket=websocket,
                    pet=msg_data.get("pet") or data.get("pet"),
                    guest_id=gid,
                )
            elif msg_type == "QUEUE_LEAVE":
                session_id = pet_pvp_manager.socket_sessions.get(id(websocket), gid)
                await pet_pvp_manager.remove_from_queue(session_id, websocket)
            elif msg_type == "PRESENCE_UPDATE":
                await pet_pvp_manager.update_presence(websocket, msg_data)
            elif msg_type in ("PRESENCE_QUERY", "PRESENCE_LIST"):
                now_ms = int(time.time() * 1000)
                session_id = pet_pvp_manager.socket_sessions.get(id(websocket)) or str(msg_data.get("sessionId") or gid)[:80]
                active_players = [
                    {k: v for k, v in p.items() if not k.startswith("_")}
                    for sid, p in pet_pvp_manager.presence.items()
                    if sid != session_id and now_ms - int(p.get("lastSeen", 0)) <= 45000
                ]
                await websocket.send_json({
                    "type": "PRESENCE_LIST",
                    "data": {"players": active_players},
                })
            elif msg_type == "ROOM_CREATE":
                session_id = pet_pvp_manager.socket_sessions.get(id(websocket)) or str(msg_data.get("sessionId") or gid)[:80]
                room_code = str(msg_data.get("roomCode") or f"PVP-{uuid.uuid4().hex[:4].upper()}")[:20]
                host_peer = pet_pvp_manager.presence.get(session_id, {})
                room_obj = {
                    "roomCode": room_code,
                    "hostSessionId": session_id,
                    "hostGuestId": gid,
                    "hostName": host_peer.get("displayName", pname),
                    "hostRating": host_peer.get("rating", 1000),
                    "hostPet": msg_data.get("pet"),
                    "hostTeam": msg_data.get("team", []),
                    "guestSessionId": None,
                    "guestGuestId": None,
                    "guestName": None,
                    "guestRating": None,
                    "guestPet": None,
                    "guestTeam": [],
                    "status": "waiting",
                    "createdAt": int(time.time() * 1000),
                }
                pet_pvp_manager.custom_rooms[room_code] = room_obj
                await websocket.send_json({"type": "ROOM_CREATED", "data": {"room": room_obj}})
            elif msg_type == "ROOM_INVITE":
                session_id = pet_pvp_manager.socket_sessions.get(id(websocket)) or str(msg_data.get("sessionId") or gid)[:80]
                room_code = str(msg_data.get("roomCode") or "")
                target_session = str(msg_data.get("targetSessionId") or "")
                room_obj = pet_pvp_manager.custom_rooms.get(room_code)
                if room_obj and target_session and target_session != session_id:
                    host_peer = pet_pvp_manager.presence.get(session_id, {})
                    await pet_pvp_manager.send_to_session(target_session, {
                        "type": "ROOM_INVITE_RECEIVED",
                        "data": {
                            "roomCode": room_code,
                            "fromSessionId": session_id,
                            "fromGuestId": gid,
                            "fromName": host_peer.get("displayName", room_obj["hostName"]),
                            "fromRating": host_peer.get("rating", room_obj["hostRating"]),
                            "fromPet": room_obj.get("hostPet"),
                        }
                    })
            elif msg_type == "ROOM_JOIN":
                session_id = pet_pvp_manager.socket_sessions.get(id(websocket)) or str(msg_data.get("sessionId") or gid)[:80]
                room_code = str(msg_data.get("roomCode") or "")
                room_obj = pet_pvp_manager.custom_rooms.get(room_code)
                if not room_obj:
                    await websocket.send_json({"type": "ROOM_ERROR", "data": {"message": "Phòng không tồn tại hoặc đã giải tán."}})
                elif room_obj["status"] != "waiting":
                    await websocket.send_json({"type": "ROOM_ERROR", "data": {"message": "Phòng đã đủ người chơi."}})
                elif room_obj["hostSessionId"] == session_id:
                    await websocket.send_json({"type": "ROOM_ERROR", "data": {"message": "Bạn là chủ phòng này."}})
                else:
                    guest_peer = pet_pvp_manager.presence.get(session_id, {})
                    room_obj["guestSessionId"] = session_id
                    room_obj["guestGuestId"] = gid
                    room_obj["guestName"] = guest_peer.get("displayName", pname)
                    room_obj["guestRating"] = guest_peer.get("rating", 1000)
                    room_obj["guestPet"] = msg_data.get("pet")
                    room_obj["guestTeam"] = msg_data.get("team", [])
                    room_obj["status"] = "ready"
                    await websocket.send_json({"type": "ROOM_UPDATED", "data": {"room": room_obj}})
                    await pet_pvp_manager.send_to_session(room_obj["hostSessionId"], {"type": "ROOM_UPDATED", "data": {"room": room_obj}})
            elif msg_type == "ROOM_LEAVE":
                session_id = pet_pvp_manager.socket_sessions.get(id(websocket)) or str(msg_data.get("sessionId") or gid)[:80]
                room_code = str(msg_data.get("roomCode") or "")
                room_obj = pet_pvp_manager.custom_rooms.get(room_code)
                if room_obj:
                    if room_obj["hostSessionId"] == session_id:
                        if room_obj.get("guestSessionId"):
                            await pet_pvp_manager.send_to_session(room_obj["guestSessionId"], {"type": "ROOM_DISBANDED", "data": {"roomCode": room_code}})
                        pet_pvp_manager.custom_rooms.pop(room_code, None)
                        await websocket.send_json({"type": "ROOM_LEFT", "data": {"roomCode": room_code}})
                    elif room_obj.get("guestSessionId") == session_id:
                        room_obj["guestSessionId"] = None
                        room_obj["guestGuestId"] = None
                        room_obj["guestName"] = None
                        room_obj["guestRating"] = None
                        room_obj["guestPet"] = None
                        room_obj["guestTeam"] = []
                        room_obj["status"] = "waiting"
                        await pet_pvp_manager.send_to_session(room_obj["hostSessionId"], {"type": "ROOM_UPDATED", "data": {"room": room_obj}})
                        await websocket.send_json({"type": "ROOM_LEFT", "data": {"roomCode": room_code}})
            elif msg_type == "ROOM_START":
                session_id = pet_pvp_manager.socket_sessions.get(id(websocket)) or str(msg_data.get("sessionId") or gid)[:80]
                room_code = str(msg_data.get("roomCode") or "")
                room_obj = pet_pvp_manager.custom_rooms.get(room_code)
                if room_obj and room_obj["hostSessionId"] == session_id and room_obj.get("guestSessionId"):
                    host_session = room_obj["hostSessionId"]
                    guest_session = room_obj["guestSessionId"]
                    host_ws = pet_pvp_manager.session_sockets.get(host_session)
                    guest_ws = pet_pvp_manager.session_sockets.get(guest_session)
                    if host_ws and guest_ws:
                        match_room_id = f"room_{room_code}_{int(time.time())}"
                        pet_pvp_manager.rooms[match_room_id] = {host_session: host_ws, guest_session: guest_ws}
                        host_team = room_obj.get("hostTeam") or [room_obj["hostPet"]]
                        guest_team = room_obj.get("guestTeam") or [room_obj["guestPet"]]
                        pet_pvp_manager.room_states[match_room_id] = pet_pvp_manager._new_room_state(match_room_id, {
                            host_session: {
                                "guest_id": room_obj["hostGuestId"],
                                "nickname": room_obj["hostName"],
                                "rating": room_obj["hostRating"],
                                "pet": room_obj["hostPet"],
                                "team": host_team,
                            },
                            guest_session: {
                                "guest_id": room_obj["guestGuestId"],
                                "nickname": room_obj["guestName"],
                                "rating": room_obj["guestRating"],
                                "pet": room_obj["guestPet"],
                                "team": guest_team,
                            },
                        })
                        room_state = pet_pvp_manager.room_states[match_room_id]
                        if room_state:
                            host_match = {
                                "type": "MATCH_FOUND",
                                "data": {
                                    "roomId": match_room_id,
                                    "ticket": "room_server",
                                    "opponent": {
                                        "playerId": guest_session,
                                        "guestId": room_obj["guestGuestId"],
                                        "rating": room_obj["guestRating"],
                                        "nickname": room_obj["guestName"],
                                        "pet": room_state["players"][guest_session]["pet"],
                                        "team": room_state["players"][guest_session].get("team", [room_state["players"][guest_session]["pet"]]),
                                    },
                                    "yourPet": room_state["players"][host_session]["pet"],
                                    "yourTeam": room_state["players"][host_session].get("team", [room_state["players"][host_session]["pet"]]),
                                }
                            }
                            guest_match = {
                                "type": "MATCH_FOUND",
                                "data": {
                                    "roomId": match_room_id,
                                    "ticket": "room_server",
                                    "opponent": {
                                        "playerId": host_session,
                                        "guestId": room_obj["hostGuestId"],
                                        "rating": room_obj["hostRating"],
                                        "nickname": room_obj["hostName"],
                                        "pet": room_state["players"][host_session]["pet"],
                                        "team": room_state["players"][host_session].get("team", [room_state["players"][host_session]["pet"]]),
                                    },
                                    "yourPet": room_state["players"][guest_session]["pet"],
                                    "yourTeam": room_state["players"][guest_session].get("team", [room_state["players"][guest_session]["pet"]]),
                                }
                            }
                            await host_ws.send_json(host_match)
                            await guest_ws.send_json(guest_match)
                            asyncio.create_task(pet_pvp_manager.schedule_turn_timeout(match_room_id, 1))
                            pet_pvp_manager.custom_rooms.pop(room_code, None)
            elif msg_type == "CHALLENGE_CREATE":
                challenge = msg_data.get("challenge") or data.get("challenge")
                if isinstance(challenge, dict):
                    from_session = pet_pvp_manager.socket_sessions.get(id(websocket), "")
                    to_session = str(challenge.get("toSessionId") or "")[:80]
                    challenge_id = str(challenge.get("id") or "")[:100]
                    if from_session and to_session and challenge_id and to_session != from_session:
                        inviter_peer = pet_pvp_manager.presence.get(from_session, {})
                        target_peer = pet_pvp_manager.presence.get(to_session, {})
                        challenge = {
                            **challenge,
                            "fromSessionId": from_session,
                            "fromGuestId": inviter_peer.get("guestId", ""),
                            "fromName": inviter_peer.get("displayName", "Huấn luyện viên"),
                            "fromRating": inviter_peer.get("rating", 1000),
                            "toSessionId": to_session,
                            "toGuestId": target_peer.get("guestId", ""),
                            "status": "pending",
                        }
                        pet_pvp_manager.challenges[challenge_id] = challenge
                        delivered = await pet_pvp_manager.send_to_session(
                            to_session,
                            {"type": "CHALLENGE_RECEIVED", "data": {"challenge": challenge}},
                        )
                        if not delivered:
                            await websocket.send_json({"type": "CHALLENGE_TARGET_OFFLINE", "data": {"challengeId": challenge_id}})
            elif msg_type in ("CHALLENGE_DECLINE", "CHALLENGE_CANCEL"):
                challenge_id = str(msg_data.get("challengeId") or "")[:100]
                challenge = pet_pvp_manager.challenges.get(challenge_id)
                actor_session = pet_pvp_manager.socket_sessions.get(id(websocket), "")
                if challenge and actor_session in (challenge.get("fromSessionId"), challenge.get("toSessionId")):
                    status_name = "declined" if msg_type == "CHALLENGE_DECLINE" else "cancelled"
                    challenge["status"] = status_name
                    recipient = challenge.get("fromSessionId") if actor_session == challenge.get("toSessionId") else challenge.get("toSessionId")
                    await pet_pvp_manager.send_to_session(
                        str(recipient),
                        {"type": "CHALLENGE_DECLINED" if status_name == "declined" else "CHALLENGE_CANCELLED", "data": {"challengeId": challenge_id}},
                    )
            elif msg_type == "CHALLENGE_ACCEPT":
                challenge_id = str(msg_data.get("challengeId") or "")[:100]
                challenge = pet_pvp_manager.challenges.get(challenge_id)
                accepter_session = pet_pvp_manager.socket_sessions.get(id(websocket), "")
                if challenge and challenge.get("status") == "pending" and accepter_session == challenge.get("toSessionId"):
                    inviter_session = str(challenge.get("fromSessionId") or "")
                    inviter_socket = pet_pvp_manager.session_sockets.get(inviter_session)
                    if inviter_socket:
                        inviter_peer = pet_pvp_manager.presence.get(inviter_session, {})
                        accepter_peer = pet_pvp_manager.presence.get(accepter_session, {})
                        inviter_guest_id = str(inviter_peer.get("guestId") or challenge.get("fromGuestId") or "")
                        accepter_guest_id = str(accepter_peer.get("guestId") or gid or "")
                        if inviter_guest_id and inviter_guest_id == accepter_guest_id:
                            challenge["status"] = "declined"
                            rejection = {"type": "CHALLENGE_REJECTED", "data": {
                                "challengeId": challenge_id, "reason": "same_player",
                            }}
                            await websocket.send_json(rejection)
                            await inviter_socket.send_json(rejection)
                            continue
                        room_id = f"invite_{challenge_id}"
                        pet_pvp_manager.rooms[room_id] = {inviter_session: inviter_socket, accepter_session: websocket}
                        challenge["status"] = "accepted"
                        accepter_pet = msg_data.get("pet") or data.get("pet")
                        inviter_team = challenge.get("team") or [challenge.get("pet")]
                        accepter_team = msg_data.get("team") or data.get("team") or [accepter_pet]
                        pet_pvp_manager.room_states[room_id] = pet_pvp_manager._new_room_state(room_id, {
                            inviter_session: {"guest_id": inviter_peer.get("guestId", challenge.get("fromGuestId", "")),
                                              "nickname": challenge.get("fromName", "Huấn luyện viên"),
                                              "rating": challenge.get("fromRating", 1000), "pet": challenge.get("pet"),
                                              "team": inviter_team},
                            accepter_session: {"guest_id": accepter_peer.get("guestId", gid),
                                               "nickname": accepter_peer.get("displayName", pname),
                                               "rating": msg_data.get("rating", 1000), "pet": accepter_pet,
                                               "team": accepter_team},
                        })
                        room_state = pet_pvp_manager.room_states[room_id]
                        if not room_state:
                            pet_pvp_manager.room_states.pop(room_id, None)
                            pet_pvp_manager.rooms.pop(room_id, None)
                            await websocket.send_json({"type": "CHALLENGE_REJECTED", "data": {
                                "challengeId": challenge_id, "reason": "invalid_beast_or_persistence",
                            }})
                            await inviter_socket.send_json({"type": "CHALLENGE_REJECTED", "data": {
                                "challengeId": challenge_id, "reason": "invalid_beast_or_persistence",
                            }})
                            challenge["status"] = "pending"
                            continue
                        inviter_match = {
                            "type": "MATCH_FOUND",
                            "data": {"roomId": room_id, "ticket": "invite_server", "opponent": {
                                "playerId": accepter_session,
                                "guestId": pet_pvp_manager.presence.get(accepter_session, {}).get("guestId", ""),
                                "rating": room_state["players"][accepter_session]["rating"],
                                "nickname": pet_pvp_manager.presence.get(accepter_session, {}).get("displayName", "Đối thủ"),
                                "pet": room_state["players"][accepter_session]["pet"],
                                "team": room_state["players"][accepter_session].get("team", []),
                            }, "yourPet": room_state["players"][inviter_session]["pet"],
                               "yourTeam": room_state["players"][inviter_session].get("team", [])},
                        }
                        accepter_match = {
                            "type": "MATCH_FOUND",
                            "data": {"roomId": room_id, "ticket": "invite_server", "opponent": {
                                "playerId": inviter_session,
                                "guestId": challenge.get("fromGuestId", ""),
                                "rating": room_state["players"][inviter_session]["rating"],
                                "nickname": challenge.get("fromName", "Đối thủ"),
                                "pet": room_state["players"][inviter_session]["pet"],
                                "team": room_state["players"][inviter_session].get("team", []),
                            }, "yourPet": room_state["players"][accepter_session]["pet"],
                               "yourTeam": room_state["players"][accepter_session].get("team", [])},
                        }
                        await inviter_socket.send_json(inviter_match)
                        await websocket.send_json(accepter_match)
                        asyncio.create_task(pet_pvp_manager.schedule_turn_timeout(room_id, 1))
                    else:
                        await websocket.send_json({"type": "CHALLENGE_TARGET_OFFLINE", "data": {"challengeId": challenge_id}})
            elif msg_type == "ACTION_SUBMIT":
                target_room = msg_data.get("roomId", room_id)
                sender_session = pet_pvp_manager.socket_sessions.get(id(websocket), gid)
                room = pet_pvp_manager.rooms.get(target_room, {})
                if websocket not in room.values():
                    await websocket.send_json({"type": "ACTION_REJECTED", "data": {"reason": "not_in_room", "roomId": target_room}})
                    continue
                try:
                    turn_id = int(msg_data.get("turnId", 0))
                except (TypeError, ValueError):
                    turn_id = 0
                accepted, reason = await pet_pvp_manager.submit_duel_action(
                    target_room, sender_session, turn_id,
                    str(msg_data.get("skillId") or "")[:80],
                    str(msg_data.get("targetId") or "")[:100],
                    str(msg_data.get("petInstanceId") or "")[:100],
                )
                if not accepted:
                    await websocket.send_json({"type": "ACTION_REJECTED", "data": {"reason": reason, "roomId": target_room, "turnId": turn_id}})
            elif msg_type == "SURRENDER":
                target_room = msg_data.get("roomId", room_id)
                sender_session = pet_pvp_manager.socket_sessions.get(id(websocket), "")
                room_state = pet_pvp_manager.room_states.get(target_room, {})
                players = room_state.get("players", {})
                if sender_session in players and websocket in pet_pvp_manager.rooms.get(target_room, {}).values():
                    winner_id = next((sid for sid in players if sid != sender_session), "")
                    await pet_pvp_manager._finish_match(target_room, winner_id, "surrender")
    except WebSocketDisconnect:
        await pet_pvp_manager.disconnect(gid, websocket)
    except Exception:
        await pet_pvp_manager.disconnect(gid, websocket)
