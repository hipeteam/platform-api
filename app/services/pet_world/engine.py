"""Virtual Pet Simulation Engine: Deterministic decay formulas, mood computation and evolution rules."""

from datetime import datetime, timezone
from typing import Dict, Tuple

from app.models.love_pet import PetMood, PetStage, UserPet

# Decay rates per second (converted from hourly design rates)
# Hunger: -5 / hour -> -5 / 3600 per sec
HUNGER_DECAY_PER_SEC = 5.0 / 3600.0
# Cleanliness: -3 / hour
CLEANLINESS_DECAY_PER_SEC = 3.0 / 3600.0
# Energy: -2 / hour when awake; +20 / hour when sleeping
ENERGY_DECAY_PER_SEC = 2.0 / 3600.0
ENERGY_SLEEP_GAIN_PER_SEC = 20.0 / 3600.0
# Happiness: -4 / hour
HAPPINESS_DECAY_PER_SEC = 4.0 / 3600.0

MAX_OFFLINE_SECONDS_CAP = 7 * 86400  # Cap offline calculations to 7 days max


def clamp(val: float, min_val: float = 0.0, max_val: float = 100.0) -> float:
    return max(min_val, min(max_val, val))


def compute_mood(hunger: float, happiness: float, energy: float, health: float) -> PetMood:
    """Determine dynamic pet mood from core stats."""
    if health < 25.0:
        return PetMood.SICK
    if hunger < 25.0:
        return PetMood.HUNGRY
    if energy < 20.0:
        return PetMood.SLEEPY
    if happiness > 80.0 and energy > 60.0:
        return PetMood.EXCITED
    if happiness >= 50.0:
        return PetMood.HAPPY
    return PetMood.NEUTRAL


def evaluate_pet_state(pet: UserPet) -> None:
    """Apply lazy deterministic evaluation to update pet stats based on elapsed time."""
    now = datetime.utcnow()
    last_time = pet.last_evaluated_at or now
    elapsed_seconds = (now - last_time).total_seconds()
    
    if elapsed_seconds <= 0:
        return
    
    # Cap maximum offline decay to prevent permanent destruction
    elapsed_seconds = min(elapsed_seconds, MAX_OFFLINE_SECONDS_CAP)

    # Calculate stat changes
    pet.hunger = clamp(pet.hunger - (elapsed_seconds * HUNGER_DECAY_PER_SEC))
    pet.cleanliness = clamp(pet.cleanliness - (elapsed_seconds * CLEANLINESS_DECAY_PER_SEC))
    pet.happiness = clamp(pet.happiness - (elapsed_seconds * HAPPINESS_DECAY_PER_SEC))

    if pet.is_sleeping:
        pet.energy = clamp(pet.energy + (elapsed_seconds * ENERGY_SLEEP_GAIN_PER_SEC))
        # Wake up if full energy
        if pet.energy >= 100.0:
            pet.is_sleeping = False
            pet.sleep_started_at = None
    else:
        pet.energy = clamp(pet.energy - (elapsed_seconds * ENERGY_DECAY_PER_SEC))

    # Health is influenced by hunger, cleanliness and energy
    wellbeing_avg = (pet.hunger + pet.cleanliness + pet.energy) / 3.0
    if wellbeing_avg < 30.0:
        pet.health = clamp(pet.health - (elapsed_seconds * (3.0 / 3600.0)))
    elif wellbeing_avg > 70.0 and pet.health < 100.0:
        pet.health = clamp(pet.health + (elapsed_seconds * (2.0 / 3600.0)))

    pet.mood = compute_mood(pet.hunger, pet.happiness, pet.energy, pet.health)
    pet.last_evaluated_at = now


def check_and_apply_evolution(pet: UserPet) -> Tuple[bool, str]:
    """Evaluate evolution requirements based on level and affection."""
    old_stage = pet.stage
    if pet.level >= 20 and pet.affection >= 90.0 and pet.stage != PetStage.ASCENDED:
        pet.stage = PetStage.ASCENDED
        return True, f"{pet.name} has ASCENDED to Mythical Form! ✨🌟"
    elif pet.level >= 10 and pet.stage == PetStage.TEEN:
        pet.stage = PetStage.ADULT
        return True, f"{pet.name} has grown into a magnificent Adult! 🐾"
    elif pet.level >= 5 and pet.stage == PetStage.BABY:
        pet.stage = PetStage.TEEN
        return True, f"{pet.name} has evolved into an active Teenager! 🌟"
    return False, ""
