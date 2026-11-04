"""Virtual Pet World API Routes: Adoption, Care Actions, Stats Evaluation, and Inventory."""

from datetime import datetime
from typing import Any, Dict, List, Optional
from fastapi import APIRouter, Depends, HTTPException, status
from pydantic import BaseModel, Field
from sqlalchemy.orm import Session

from app.database.session import get_db
from app.models.love_pet import (
    PetActionType,
    PetMood,
    PetSpeciesCatalog,
    PetStage,
    UserPet,
    UserPetActionLog,
    UserPetInventory,
)
from app.services.pet_world.engine import (
    check_and_apply_evolution,
    clamp,
    evaluate_pet_state,
)

router = APIRouter(prefix="/pet-world", tags=["Virtual Pet World"])


# -----------------------------------------------------------------------------
# Schemas
# -----------------------------------------------------------------------------

class SpeciesResponse(BaseModel):
    id: str
    display_name: str
    description: str
    base_stats: Dict[str, Any]
    asset_bundle_id: str


class AdoptPetRequest(BaseModel):
    species_id: str = Field(..., max_length=50)
    name: str = Field(..., min_length=1, max_length=50)


class PetStatsResponse(BaseModel):
    id: str
    species_id: str
    name: str
    stage: str
    level: int
    xp: int
    hunger: float
    happiness: float
    energy: float
    cleanliness: float
    health: float
    affection: float
    mood: str
    is_sleeping: bool
    last_evaluated_at: str
    adopted_at: str


class PetActionRequest(BaseModel):
    action: PetActionType
    item_id: Optional[str] = None


class ActionResponse(BaseModel):
    success: bool
    message: str
    pet: PetStatsResponse
    evolution_occurred: bool = False
    evolution_message: str = ""


# -----------------------------------------------------------------------------
# Seed Catalog Helper
# -----------------------------------------------------------------------------

def ensure_initial_species(db: Session):
    species_count = db.query(PetSpeciesCatalog).count()
    if species_count == 0:
        catalog = [
            PetSpeciesCatalog(
                id="cat_tuxedo",
                display_name="Tuxedo Cat (Mèo Tuxedo)",
                description="Mèo tuxedo thanh lịch, thích được chải lông và rượt đuổi bóng len.",
                base_stats={"hunger": 80, "energy": 85, "cleanliness": 90, "happiness": 85},
                growth_requirements={"teen_xp": 100, "adult_xp": 300, "ascended_xp": 800},
                asset_bundle_id="cat_tuxedo_v1",
                is_active=True,
            ),
            PetSpeciesCatalog(
                id="dog_shiba",
                display_name="Shiba Inu (Chó Shiba)",
                description="Chú chó Shiba thông minh, tràn đầy năng lượng, luôn trung thành bảo vệ bạn.",
                base_stats={"hunger": 85, "energy": 95, "cleanliness": 80, "happiness": 90},
                growth_requirements={"teen_xp": 100, "adult_xp": 300, "ascended_xp": 800},
                asset_bundle_id="dog_shiba_v1",
                is_active=True,
            ),
            PetSpeciesCatalog(
                id="rabbit_cloud",
                display_name="Cloud Rabbit (Thỏ Bông)",
                description="Bé thỏ lông xù dịu dàng như kẹo bông gòn, thích gặm cà rốt tươi và ngủ trưa.",
                base_stats={"hunger": 75, "energy": 80, "cleanliness": 95, "happiness": 80},
                growth_requirements={"teen_xp": 100, "adult_xp": 300, "ascended_xp": 800},
                asset_bundle_id="rabbit_cloud_v1",
                is_active=True,
            ),
        ]
        db.add_all(catalog)
        db.commit()


# -----------------------------------------------------------------------------
# Endpoints
# -----------------------------------------------------------------------------

@router.get("/species", response_model=List[SpeciesResponse])
async def list_available_species(db: Session = Depends(get_db)):
    """List all adoption center species."""
    ensure_initial_species(db)
    items = db.query(PetSpeciesCatalog).filter(PetSpeciesCatalog.is_active == True).all()
    return [
        SpeciesResponse(
            id=item.id,
            display_name=item.display_name,
            description=item.description,
            base_stats=item.base_stats or {},
            asset_bundle_id=item.asset_bundle_id,
        )
        for item in items
    ]


@router.get("/collection", response_model=List[PetStatsResponse])
async def get_pet_collection(user_id: str = "default_caretaker", db: Session = Depends(get_db)):
    """List all pets owned by this player/guest."""
    pets = db.query(UserPet).filter(UserPet.user_id == user_id).order_by(UserPet.adopted_at.desc()).all()
    res = []
    for pet in pets:
        evaluate_pet_state(pet)
        res.append(PetStatsResponse(
            id=pet.id,
            species_id=pet.species_id,
            name=pet.name,
            stage=pet.stage.value if hasattr(pet.stage, "value") else str(pet.stage),
            level=pet.level,
            xp=pet.xp,
            hunger=round(pet.hunger, 1),
            happiness=round(pet.happiness, 1),
            energy=round(pet.energy, 1),
            cleanliness=round(pet.cleanliness, 1),
            health=round(pet.health, 1),
            affection=round(pet.affection, 1),
            mood=pet.mood.value if hasattr(pet.mood, "value") else str(pet.mood),
            is_sleeping=pet.is_sleeping,
            last_evaluated_at=pet.last_evaluated_at.isoformat(),
            adopted_at=pet.adopted_at.isoformat(),
        ))
    db.commit()
    return res


@router.post("/switch-active/{pet_id}", response_model=PetStatsResponse)
async def switch_active_pet(pet_id: str, user_id: str = "default_caretaker", db: Session = Depends(get_db)):
    """Switch current companion to another pet in collection."""
    target_pet = db.query(UserPet).filter(UserPet.id == pet_id, UserPet.user_id == user_id).first()
    if not target_pet:
        raise HTTPException(status_code=404, detail="Pet not found in your collection")
    evaluate_pet_state(target_pet)
    db.commit()
    return PetStatsResponse(
        id=target_pet.id,
        species_id=target_pet.species_id,
        name=target_pet.name,
        stage=target_pet.stage.value if hasattr(target_pet.stage, "value") else str(target_pet.stage),
        level=target_pet.level,
        xp=target_pet.xp,
        hunger=round(target_pet.hunger, 1),
        happiness=round(target_pet.happiness, 1),
        energy=round(target_pet.energy, 1),
        cleanliness=round(target_pet.cleanliness, 1),
        health=round(target_pet.health, 1),
        affection=round(target_pet.affection, 1),
        mood=target_pet.mood.value if hasattr(target_pet.mood, "value") else str(target_pet.mood),
        is_sleeping=target_pet.is_sleeping,
        last_evaluated_at=target_pet.last_evaluated_at.isoformat(),
        adopted_at=target_pet.adopted_at.isoformat(),
    )


@router.get("/my-pet", response_model=Optional[PetStatsResponse])
async def get_my_pet(user_id: str = "default_caretaker", pet_id: Optional[str] = None, db: Session = Depends(get_db)):
    """Get currently active pet with refreshed deterministic simulation stats."""
    query = db.query(UserPet).filter(UserPet.user_id == user_id)
    if pet_id:
        pet = query.filter(UserPet.id == pet_id).first()
    else:
        pet = query.order_by(UserPet.adopted_at.desc()).first()
    if not pet:
        return None
    evaluate_pet_state(pet)
    db.commit()
    db.refresh(pet)
    return PetStatsResponse(
        id=pet.id,
        species_id=pet.species_id,
        name=pet.name,
        stage=pet.stage.value if hasattr(pet.stage, "value") else str(pet.stage),
        level=pet.level,
        xp=pet.xp,
        hunger=round(pet.hunger, 1),
        happiness=round(pet.happiness, 1),
        energy=round(pet.energy, 1),
        cleanliness=round(pet.cleanliness, 1),
        health=round(pet.health, 1),
        affection=round(pet.affection, 1),
        mood=pet.mood.value if hasattr(pet.mood, "value") else str(pet.mood),
        is_sleeping=pet.is_sleeping,
        last_evaluated_at=pet.last_evaluated_at.isoformat(),
        adopted_at=pet.adopted_at.isoformat(),
    )


@router.post("/adopt", response_model=PetStatsResponse)
async def adopt_pet(payload: AdoptPetRequest, user_id: str = "default_caretaker", db: Session = Depends(get_db)):
    """Adopt a new companion."""
    ensure_initial_species(db)
    # Allow adopting multiple pets to build a collection
    pass
    species = db.query(PetSpeciesCatalog).filter(PetSpeciesCatalog.id == payload.species_id).first()
    if not species:
        raise HTTPException(status_code=404, detail="Selected species not found.")
    
    pet = UserPet(
        user_id=user_id,
        species_id=species.id,
        name=payload.name.strip(),
        stage=PetStage.BABY,
        level=1,
        xp=0,
        hunger=85.0,
        happiness=85.0,
        energy=90.0,
        cleanliness=90.0,
        health=95.0,
        affection=20.0,
        mood=PetMood.HAPPY,
        is_sleeping=False,
    )
    db.add(pet)
    db.commit()
    db.refresh(pet)
    return PetStatsResponse(
        id=pet.id,
        species_id=pet.species_id,
        name=pet.name,
        stage=pet.stage.value if hasattr(pet.stage, "value") else str(pet.stage),
        level=pet.level,
        xp=pet.xp,
        hunger=round(pet.hunger, 1),
        happiness=round(pet.happiness, 1),
        energy=round(pet.energy, 1),
        cleanliness=round(pet.cleanliness, 1),
        health=round(pet.health, 1),
        affection=round(pet.affection, 1),
        mood=pet.mood.value if hasattr(pet.mood, "value") else str(pet.mood),
        is_sleeping=pet.is_sleeping,
        last_evaluated_at=pet.last_evaluated_at.isoformat(),
        adopted_at=pet.adopted_at.isoformat(),
    )


@router.post("/action", response_model=ActionResponse)
async def perform_pet_action(
    payload: PetActionRequest,
    user_id: str = "default_caretaker",
    db: Session = Depends(get_db),
):
    """Perform a care action (feed, play, bathe, sleep, heal) on your pet."""
    pet = db.query(UserPet).filter(UserPet.user_id == user_id).first()
    if not pet:
        raise HTTPException(status_code=404, detail="You do not have a pet yet. Visit Adoption Center!")
    
    # Refresh stats first
    evaluate_pet_state(pet)

    action = payload.action
    msg = ""
    xp_gain = 10
    stat_deltas = {}

    if action == PetActionType.FEED:
        if pet.hunger >= 98.0:
            return ActionResponse(
                success=False,
                message=f"{pet.name} is already completely full!",
                pet=await get_my_pet(user_id, db),
            )
        pet.hunger = clamp(pet.hunger + 30.0)
        pet.happiness = clamp(pet.happiness + 10.0)
        pet.affection = clamp(pet.affection + 3.0)
        msg = f"Yum! {pet.name} happily enjoyed a hearty meal! 🍲"
        stat_deltas = {"hunger": +30, "happiness": +10, "affection": +3}

    elif action == PetActionType.PLAY:
        if pet.energy < 15.0:
            return ActionResponse(
                success=False,
                message=f"{pet.name} is too exhausted to play right now. Let them rest! 💤",
                pet=await get_my_pet(user_id, db),
            )
        pet.happiness = clamp(pet.happiness + 25.0)
        pet.energy = clamp(pet.energy - 15.0)
        pet.cleanliness = clamp(pet.cleanliness - 10.0)
        pet.affection = clamp(pet.affection + 5.0)
        msg = f"Wheee! {pet.name} had a wonderful playtime with you! 🎾"
        stat_deltas = {"happiness": +25, "energy": -15, "cleanliness": -10, "affection": +5}

    elif action == PetActionType.BATHE:
        pet.cleanliness = 100.0
        pet.happiness = clamp(pet.happiness + 15.0)
        msg = f"Sparkling clean! {pet.name} is smelling fresh and smelling good! 🫧🧼"
        stat_deltas = {"cleanliness": 100, "happiness": +15}

    elif action == PetActionType.SLEEP:
        pet.is_sleeping = not pet.is_sleeping
        if pet.is_sleeping:
            pet.sleep_started_at = datetime.utcnow()
            msg = f"Shhh... {pet.name} has curled up to sleep soundly. Good night! 🌙💤"
        else:
            pet.sleep_started_at = None
            msg = f"Good morning! {pet.name} woke up energized and ready to go! ☀️"

    elif action == PetActionType.HEAL:
        pet.health = 100.0
        pet.happiness = clamp(pet.happiness + 10.0)
        msg = f"{pet.name} took vitamins and feels completely healthy again! 💊💖"
        stat_deltas = {"health": 100}

    # Grant EXP and evaluate level up
    pet.xp += xp_gain
    if pet.xp >= (pet.level * 50):
        pet.level += 1
        msg += f" Level Up! {pet.name} reached Level {pet.level}! ⭐"

    # Evaluate evolution
    evolved, evo_msg = check_and_apply_evolution(pet)

    # Record action log
    log = UserPetActionLog(
        pet_id=pet.id,
        action_type=action,
        stat_deltas=stat_deltas,
        item_consumed_id=payload.item_id,
    )
    db.add(log)
    pet.version += 1
    db.commit()
    db.refresh(pet)

    refreshed = await get_my_pet(user_id=user_id, pet_id=pet.id, db=db)
    return ActionResponse(
        success=True,
        message=msg,
        pet=refreshed,
        evolution_occurred=evolved,
        evolution_message=evo_msg,
    )
