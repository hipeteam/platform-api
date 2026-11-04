import sys

with open('c:/laragon/www/devnexus-backend/app/routes/pet_world.py', 'r', encoding='utf-8') as f:
    text = f.read()

target1 = """@router.get("/my-pet", response_model=Optional[PetStatsResponse])
async def get_my_pet(user_id: str = "default_caretaker", db: Session = Depends(get_db)):"""

repl1 = """@router.get("/collection", response_model=List[PetStatsResponse])
async def get_pet_collection(user_id: str = "default_caretaker", db: Session = Depends(get_db)):
    \"\"\"List all pets owned by this player/guest.\"\"\"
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
    \"\"\"Switch current companion to another pet in collection.\"\"\"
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
    \"\"\"Get currently active pet with refreshed deterministic simulation stats.\"\"\"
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
    )"""

target_my_pet_old = """@router.get("/my-pet", response_model=Optional[PetStatsResponse])
async def get_my_pet(user_id: str = "default_caretaker", db: Session = Depends(get_db)):
    \"\"\"Get currently active pet with refreshed deterministic simulation stats.\"\"\"
    pet = db.query(UserPet).filter(UserPet.user_id == user_id).first()
    if not pet:
        return None
    # Lazily evaluate offline decay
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
    )"""

target2 = """    existing = db.query(UserPet).filter(UserPet.user_id == user_id).first()
    if existing:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail=f"You already have a beloved pet named {existing.name}!",
        )"""

repl2 = """    # Allow adopting multiple pets to build a collection
    pass"""

assert target_my_pet_old in text, "target_my_pet_old not found"
assert target2 in text, "target2 not found"

new_text = text.replace(target_my_pet_old, repl1).replace(target2, repl2)
with open('c:/laragon/www/devnexus-backend/app/routes/pet_world.py', 'w', encoding='utf-8') as f:
    f.write(new_text)

print("SUCCESS: Enabled collection, multi-pet adoption, and switching.")
