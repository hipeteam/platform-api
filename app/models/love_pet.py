"""Love Lab and Virtual Pet domain models for DevNexus."""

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


# ==========================================
# 1. LOVE LAB DOMAIN
# ==========================================

class LoveExperienceType(str, enum.Enum):
    CONFESSION = "confession"
    LOVE_PAGE = "love_page"
    MYSTERY_GIFT = "mystery_gift"


class LoveExperienceStatus(str, enum.Enum):
    DRAFT = "draft"
    PUBLISHED = "published"
    ARCHIVED = "archived"


class LoveExperience(Base):
    __tablename__ = "love_experiences"

    id = Column(String(36), primary_key=True, default=lambda: str(uuid4()))
    owner_id = Column(String(36), ForeignKey("users.id", ondelete="SET NULL"), nullable=True, index=True)
    type = Column(Enum(LoveExperienceType), nullable=False, default=LoveExperienceType.CONFESSION)
    title = Column(String(255), nullable=False, default="Our Little Secret")
    slug = Column(String(64), unique=True, nullable=False, index=True)
    recipient_name = Column(String(100), nullable=False, default="My Love")
    status = Column(Enum(LoveExperienceStatus), nullable=False, default=LoveExperienceStatus.DRAFT)
    
    # Configuration payload validated by Pydantic schemas
    theme_config = Column(JSON, nullable=False, default=dict)
    content_config = Column(JSON, nullable=False, default=dict)
    
    # Optional security for recipient
    recipient_passcode_hash = Column(String(255), nullable=True)
    
    # Analytics & interaction records
    view_count = Column(Integer, nullable=False, default=0)
    accepted_at = Column(DateTime, nullable=True)
    
    created_at = Column(DateTime, nullable=False, default=utc_now_naive)
    updated_at = Column(DateTime, nullable=False, default=utc_now_naive, onupdate=utc_now_naive)

    assets = relationship("LoveExperienceAsset", back_populates="experience", cascade="all, delete-orphan")


class LoveExperienceAsset(Base):
    __tablename__ = "love_experience_assets"

    id = Column(String(36), primary_key=True, default=lambda: str(uuid4()))
    experience_id = Column(String(36), ForeignKey("love_experiences.id", ondelete="CASCADE"), nullable=False, index=True)
    file_path = Column(String(500), nullable=False)
    media_type = Column(String(50), nullable=False, default="image")
    file_size_bytes = Column(Integer, nullable=False, default=0)
    created_at = Column(DateTime, nullable=False, default=utc_now_naive)

    experience = relationship("LoveExperience", back_populates="assets")


# ==========================================
# 2. VIRTUAL PET WORLD DOMAIN
# ==========================================

class PetStage(str, enum.Enum):
    BABY = "baby"
    TEEN = "teen"
    ADULT = "adult"
    ASCENDED = "ascended"


class PetMood(str, enum.Enum):
    HAPPY = "happy"
    NEUTRAL = "neutral"
    HUNGRY = "hungry"
    SLEEPY = "sleepy"
    SICK = "sick"
    EXCITED = "excited"


class PetActionType(str, enum.Enum):
    FEED = "feed"
    PLAY = "play"
    BATHE = "bathe"
    SLEEP = "sleep"
    HEAL = "heal"
    LEVEL_UP = "level_up"
    EVOLVE = "evolve"


class PetSpeciesCatalog(Base):
    __tablename__ = "pet_species_catalog"

    id = Column(String(50), primary_key=True)
    display_name = Column(String(100), nullable=False)
    description = Column(Text, nullable=False)
    base_stats = Column(JSON, nullable=False, default=dict)
    growth_requirements = Column(JSON, nullable=False, default=dict)
    asset_bundle_id = Column(String(100), nullable=False)
    is_active = Column(Boolean, nullable=False, default=True)


class UserPet(Base):
    __tablename__ = "user_pets"

    id = Column(String(36), primary_key=True, default=lambda: str(uuid4()))
    user_id = Column(String(36), ForeignKey("users.id", ondelete="CASCADE"), nullable=False, index=True)
    species_id = Column(String(50), ForeignKey("pet_species_catalog.id"), nullable=False, index=True)
    name = Column(String(100), nullable=False, default="Buddy")
    stage = Column(Enum(PetStage), nullable=False, default=PetStage.BABY)
    level = Column(Integer, nullable=False, default=1)
    xp = Column(Integer, nullable=False, default=0)
    
    # Dynamic floating stats (0.0 to 100.0)
    hunger = Column(Float, nullable=False, default=80.0)
    happiness = Column(Float, nullable=False, default=80.0)
    energy = Column(Float, nullable=False, default=90.0)
    cleanliness = Column(Float, nullable=False, default=85.0)
    health = Column(Float, nullable=False, default=95.0)
    affection = Column(Float, nullable=False, default=20.0)
    
    mood = Column(Enum(PetMood), nullable=False, default=PetMood.HAPPY)
    is_sleeping = Column(Boolean, nullable=False, default=False)
    sleep_started_at = Column(DateTime, nullable=True)
    
    # Optimistic locking
    version = Column(Integer, nullable=False, default=1)
    
    # Simulation anchor
    last_evaluated_at = Column(DateTime, nullable=False, default=utc_now_naive, index=True)
    adopted_at = Column(DateTime, nullable=False, default=utc_now_naive)

    species = relationship("PetSpeciesCatalog")
    action_logs = relationship("UserPetActionLog", back_populates="pet", cascade="all, delete-orphan")


class UserPetInventory(Base):
    __tablename__ = "user_pet_inventories"

    id = Column(String(36), primary_key=True, default=lambda: str(uuid4()))
    user_id = Column(String(100), nullable=False, index=True)
    item_id = Column(String(50), nullable=False)
    category = Column(String(50), nullable=False, default="food")
    quantity = Column(Integer, nullable=False, default=0)
    updated_at = Column(DateTime, nullable=False, default=utc_now_naive, onupdate=utc_now_naive)


class UserPetActionLog(Base):
    __tablename__ = "user_pet_action_logs"

    id = Column(Integer, primary_key=True, autoincrement=True)
    pet_id = Column(String(36), ForeignKey("user_pets.id", ondelete="CASCADE"), nullable=False, index=True)
    action_type = Column(Enum(PetActionType), nullable=False)
    stat_deltas = Column(JSON, nullable=False, default=dict)
    item_consumed_id = Column(String(50), nullable=True)
    created_at = Column(DateTime, nullable=False, default=utc_now_naive, index=True)

    pet = relationship("UserPet", back_populates="action_logs")
