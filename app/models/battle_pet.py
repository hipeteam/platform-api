"""Battle Pet World domain models for DevNexus: Creatures, Combat Stats, Elements, Skills, Battles, Social Raids."""

import enum
from datetime import datetime
from uuid import uuid4

from app.utils.datetime import utc_now_naive

from sqlalchemy import (
    Boolean,
    Column,
    DateTime,
    Enum,
    Float,
    ForeignKey,
    Integer,
    JSON,
    String,
    Text,
)
from sqlalchemy.orm import relationship

from app.database.session import Base


class ElementType(str, enum.Enum):
    FIRE = "fire"
    WATER = "water"
    EARTH = "earth"
    LIGHTNING = "lightning"
    ICE = "ice"
    NATURE = "nature"
    DARK = "dark"
    LIGHT = "light"


class CombatRole(str, enum.Enum):
    ATTACKER = "attacker"
    TANK = "tank"
    ASSASSIN = "assassin"
    SUPPORT = "support"
    CONTROLLER = "controller"


class BattleSpeciesCatalog(Base):
    __tablename__ = "battle_species_catalog"

    id = Column(String(50), primary_key=True)
    name = Column(String(100), nullable=False)
    title = Column(String(100), nullable=False)
    description = Column(Text, nullable=False)
    element = Column(Enum(ElementType), nullable=False, default=ElementType.FIRE)
    role = Column(Enum(CombatRole), nullable=False, default=CombatRole.ATTACKER)
    is_starter = Column(Boolean, nullable=False, default=False)
    
    # Base Combat Attributes (Level 1)
    base_hp = Column(Integer, nullable=False, default=500)
    base_atk = Column(Integer, nullable=False, default=85)
    base_def = Column(Integer, nullable=False, default=50)
    base_spd = Column(Integer, nullable=False, default=60)
    base_crit_rate = Column(Float, nullable=False, default=0.05)
    
    # Skills json payload: [ { "id": "...", "name": "...", "type": "basic"|"skill"|"ultimate", "power": 80, "cd": 2 } ]
    skills = Column(JSON, nullable=False, default=list)
    evolution_line = Column(JSON, nullable=False, default=list)
    asset_bundle_id = Column(String(100), nullable=False)


class PlayerCreature(Base):
    __tablename__ = "player_creatures"

    id = Column(String(36), primary_key=True, default=lambda: str(uuid4()))
    guest_id = Column(String(64), nullable=False, index=True)
    species_id = Column(String(50), ForeignKey("battle_species_catalog.id"), nullable=False, index=True)
    nickname = Column(String(100), nullable=False)
    
    # Growth & Evolution
    level = Column(Integer, nullable=False, default=1)
    xp = Column(Integer, nullable=False, default=0)
    evolution_tier = Column(Integer, nullable=False, default=1)
    is_in_team = Column(Boolean, nullable=False, default=True)
    team_position = Column(Integer, nullable=False, default=0)  # 0, 1, 2 for 3v3 team
    
    # Real-time Combat Stats calculated from level + species base
    current_hp = Column(Integer, nullable=False, default=500)
    max_hp = Column(Integer, nullable=False, default=500)
    attack = Column(Integer, nullable=False, default=85)
    defense = Column(Integer, nullable=False, default=50)
    speed = Column(Integer, nullable=False, default=60)
    
    # Affection & Bond
    bond = Column(Integer, nullable=False, default=10)
    created_at = Column(DateTime, nullable=False, default=utc_now_naive)
    last_trained_at = Column(DateTime, nullable=False, default=utc_now_naive)

    species = relationship("BattleSpeciesCatalog")


class BattleRecord(Base):
    __tablename__ = "battle_records"

    id = Column(String(36), primary_key=True, default=lambda: str(uuid4()))
    guest_id = Column(String(64), nullable=False, index=True)
    opponent_name = Column(String(100), nullable=False)
    battle_type = Column(String(30), nullable=False, default="pve_wild")  # pve_wild, pvp_arena, raid_mischief
    is_victory = Column(Boolean, nullable=False, default=True)
    coins_reward = Column(Integer, nullable=False, default=0)
    xp_reward = Column(Integer, nullable=False, default=0)
    combat_log = Column(JSON, nullable=False, default=list)
    created_at = Column(DateTime, nullable=False, default=utc_now_naive)


class BattlePvpRating(Base):
    __tablename__ = "battle_pvp_ratings"

    guest_id = Column(String(64), primary_key=True)
    rating = Column(Integer, nullable=False, default=1000)
    wins = Column(Integer, nullable=False, default=0)
    losses = Column(Integer, nullable=False, default=0)
    streak = Column(Integer, nullable=False, default=0)
    updated_at = Column(DateTime, nullable=False, default=utc_now_naive, onupdate=utc_now_naive)


class BattlePvpMatch(Base):
    __tablename__ = "battle_pvp_matches"

    id = Column(String(50), primary_key=True)
    room_id = Column(String(100), nullable=False, index=True)
    player_a_guest_id = Column(String(64), nullable=False, index=True)
    player_b_guest_id = Column(String(64), nullable=False, index=True)
    winner_guest_id = Column(String(64), nullable=True, index=True)
    status = Column(String(20), nullable=False, default="FINISHED")
    turns_total = Column(Integer, nullable=False, default=0)
    rating_changes = Column(JSON, nullable=False, default=list)
    combat_log = Column(JSON, nullable=False, default=list)
    settled_at = Column(DateTime, nullable=False, default=utc_now_naive)


class SocialPlayerProfile(Base):
    __tablename__ = "social_player_profiles"

    guest_id = Column(String(64), primary_key=True)
    display_name = Column(String(100), nullable=False, default="Creature Tamer")
    avatar_species_id = Column(String(50), nullable=False, default="ember_wolf")
    coins = Column(Integer, nullable=False, default=200)
    arena_score = Column(Integer, nullable=False, default=1000)
    habitat_theme = Column(String(50), nullable=False, default="volcanic_den")
    defense_power = Column(Integer, nullable=False, default=150)
    last_active_at = Column(DateTime, nullable=False, default=utc_now_naive, onupdate=utc_now_naive)
