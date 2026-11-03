"""Battle Pet World API Routes: Instant Starter Selection, PvE Combat, Evolution, and Social Visit/Mischief."""

import base64
import hashlib
import hmac
import json
import os
import random
import time
import uuid
from typing import Any, Dict, List, Optional
from fastapi import APIRouter, Depends, HTTPException, status
from pydantic import BaseModel, Field
from sqlalchemy.orm import Session

from app.database.session import get_db
from app.models.battle_pet import (
    BattleRecord,
    BattleSpeciesCatalog,
    ElementType,
    CombatRole,
    PlayerCreature,
    SocialPlayerProfile,
)
from app.services.pet_world.battle_engine import simulate_full_pve_battle

router = APIRouter(prefix="/battle-pets", tags=["Battle Pet World"])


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
async def list_starter_creatures(db: Session = Depends(get_db)):
    """List 5 battle starter choices for instant onboarding."""
    if db.query(BattleSpeciesCatalog).count() == 0:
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
async def list_full_creature_catalog(db: Session = Depends(get_db)):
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
async def get_my_creatures(guest_id: str, db: Session = Depends(get_db)):
    """Get active team and collection of creatures for this guest player."""
    creatures = db.query(PlayerCreature).filter(PlayerCreature.guest_id == guest_id).all()
    return [map_creature_response(c) for c in creatures]


@router.post("/adopt-starter", response_model=CreatureResponse)
async def adopt_starter(payload: StarterAdoptionRequest, db: Session = Depends(get_db)):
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
async def train_creature(creature_id: str, guest_id: str, db: Session = Depends(get_db)):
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
async def evolve_creature(creature_id: str, guest_id: str, db: Session = Depends(get_db)):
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
async def start_pve_battle(payload: StartBattleRequest, db: Session = Depends(get_db)):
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
async def list_other_tamers(exclude_guest_id: str = "", db: Session = Depends(get_db)):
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
async def social_interact(payload: SocialInteractionRequest, db: Session = Depends(get_db)):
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
async def generate_realtime_connection_ticket(payload: RealtimeTicketRequest):
    """Generate an HMAC connection ticket for Anima Arena realtime multiplayer WebSocket."""
    secret = os.environ.get("TICKET_SECRET", "dev_local_ticket_secret_placeholder_32chars")
    ws_url = os.environ.get("REALTIME_WS_URL", "ws://127.0.0.1:3001/ws")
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
