"""Faction capabilities, combat math, infection, and movement rules."""

from __future__ import annotations

import math
from dataclasses import dataclass, replace
from typing import Literal

from .lobby import Faction, HumanClass

AttackType = Literal["MELEE_LIGHT", "MELEE_HEAVY", "RANGED", "SIEGE"]
EntityKind = Literal[
    "HUMAN_PLAYER", "ZOMBIE_PLAYER", "ZOMBIE_AI", "UNDEAD_LAIR",
    "NEUTRAL_LIVING_MONSTER", "NEUTRAL_ELITE_MONSTER", "NEUTRAL_BOSS",
    "HUMAN_TRAP", "CASTLE_STRUCTURE",
]

MAX_INFECTION_METER = 100
TRANSFORMATION_WINDOW_MS = 8_000
ZOMBIE_GRAVEYARD_SPEED_BONUS = 0.1
BIOMASS_HEAL_PERCENT = 0.05
BIOMASS_COOLDOWN_MS = 5_000
BASE_ATK_MELEE = 100
BASE_ATK_HEAVY = 160
BASE_ATK_RANGED = 90
BASE_ATK_SIEGE = 150
BASE_DEF_HUMAN = 20
BASE_DEF_ZOMBIE = 10

CLASS_COMBAT_MODIFIERS = {
    "WARRIOR": {
        "meleeDamageMultiplier": 1.25, "rangedDamageMultiplier": 0.8,
        "siegeDamageMultiplier": 1.4, "maxHpMultiplier": 1.1,
        "repairMultiplier": 1.0, "trapEffectMultiplier": 0.9,
        "healingMultiplier": 1.0, "cureMultiplier": 1.0,
        "infectionResistance": 1.0,
    },
    "RANGER": {
        "meleeDamageMultiplier": 0.85, "rangedDamageMultiplier": 1.3,
        "siegeDamageMultiplier": 0.9, "maxHpMultiplier": 0.95,
        "repairMultiplier": 0.9, "trapEffectMultiplier": 1.35,
        "healingMultiplier": 1.0, "cureMultiplier": 1.1,
        "infectionResistance": 1.0,
    },
    "TANK": {
        "meleeDamageMultiplier": 1.0, "rangedDamageMultiplier": 0.75,
        "siegeDamageMultiplier": 1.0, "maxHpMultiplier": 1.4,
        "repairMultiplier": 1.35, "trapEffectMultiplier": 1.0,
        "healingMultiplier": 1.15, "cureMultiplier": 1.0,
        "infectionResistance": 1.25,
    },
}

ACTIVE_SKILL_DEFINITIONS = {
    "HEAVY_STRIKE": {
        "classId": "WARRIOR", "cooldownMs": 6_000, "damageMult": 1.8,
        "attackType": "MELEE_HEAVY", "hitCount": 1, "effectDurationMs": 0,
        "description": "Powerful melee hit dealing 1.8x damage.",
    },
    "WHIRLWIND": {
        "classId": "WARRIOR", "cooldownMs": 12_000, "damageMult": 0.9,
        "attackType": "MELEE_LIGHT", "hitCount": -1, "effectDurationMs": 0,
        "description": "Damages every nearby enemy.",
    },
    "CHARGE": {
        "classId": "WARRIOR", "cooldownMs": 15_000, "damageMult": 1.4,
        "attackType": "MELEE_HEAVY", "hitCount": 1, "effectDurationMs": 500,
        "rangeOverridePx": 300, "description": "Dash to a target and briefly stun it.",
    },
    "MULTI_SHOT": {
        "classId": "RANGER", "cooldownMs": 8_000, "damageMult": 0.7,
        "attackType": "RANGED", "hitCount": 3, "effectDurationMs": 0,
        "description": "Fire up to three arrows in an aim cone.",
    },
    "EXPLOSIVE_ARROW": {
        "classId": "RANGER", "cooldownMs": 18_000, "damageMult": 2.0,
        "attackType": "RANGED", "hitCount": -1, "effectDurationMs": 0,
        "description": "Area damage on arrow impact.",
    },
    "SNARE_TRAP": {
        "classId": "RANGER", "cooldownMs": 20_000, "damageMult": 0.5,
        "attackType": "MELEE_LIGHT", "hitCount": 1, "effectDurationMs": 3_000,
        "description": "Trap and root the first enemy.",
    },
    "SHIELD_WALL": {
        "classId": "TANK", "cooldownMs": 20_000, "damageMult": 0,
        "attackType": "MELEE_LIGHT", "hitCount": 0, "effectDurationMs": 5_000,
        "description": "Reduce incoming damage for nearby allies.",
    },
    "TAUNT": {
        "classId": "TANK", "cooldownMs": 15_000, "damageMult": 0,
        "attackType": "MELEE_LIGHT", "hitCount": -1, "effectDurationMs": 4_000,
        "description": "Force nearby AI enemies to target the Tank.",
    },
    "FORTIFY": {
        "classId": "TANK", "cooldownMs": 25_000, "damageMult": 0,
        "attackType": "MELEE_LIGHT", "hitCount": 0, "effectDurationMs": 8_000,
        "description": "Boost structure repairs for a limited time.",
    },
}


@dataclass(frozen=True)
class EntityDescriptor:
    id: str
    kind: EntityKind
    faction: Faction | None = None
    owner_id: str | None = None


@dataclass
class PlayerInfectionState:
    player_id: str
    faction: Faction
    infection_meter: int = 0
    is_downed: bool = False
    downed_at_timestamp: int | None = None
    transformation_window_expires_at: int | None = None
    is_converted_to_zombie: bool = False


def get_skill_definition(skill_id: str) -> dict:
    definition = ACTIVE_SKILL_DEFINITIONS.get(skill_id)
    if definition is None:
        raise ValueError(f"Unknown skill: {skill_id}")
    return dict(definition, id=skill_id)


def get_skills_for_class(class_id: HumanClass) -> list[dict]:
    return [
        dict(definition, id=skill_id)
        for skill_id, definition in ACTIVE_SKILL_DEFINITIONS.items()
        if definition["classId"] == class_id
    ]


def can_perform_action(faction: Faction, action: str) -> bool:
    if action == "ATTACK":
        return True
    if action == "USE_BIOMASS":
        return faction == "ZOMBIE"
    return action in {
        "CARRY_ENEMY_FLAG", "REPAIR_CASTLE", "BUILD_DEFENSE",
        "USE_HEALING_POTION", "USE_ANTIDOTE", "CURE_TEAMMATE",
    } and faction in {"BLUE", "RED"}


def can_target_or_attack(attacker: EntityDescriptor, target: EntityDescriptor) -> bool:
    if attacker.id == target.id:
        return False
    if target.kind == "CASTLE_STRUCTURE":
        return attacker.faction is None or attacker.faction != target.faction
    if target.kind == "HUMAN_TRAP":
        return False
    if attacker.kind == "HUMAN_TRAP":
        return attacker.faction is None or target.faction != attacker.faction

    zombie_kinds = {"ZOMBIE_PLAYER", "ZOMBIE_AI", "UNDEAD_LAIR"}
    attacker_zombie = attacker.faction == "ZOMBIE" or attacker.kind in zombie_kinds
    target_zombie = target.faction == "ZOMBIE" or target.kind in zombie_kinds
    if attacker_zombie and target_zombie:
        return False
    if attacker.faction is not None and attacker.faction == target.faction:
        return False

    neutral_kinds = {"NEUTRAL_LIVING_MONSTER", "NEUTRAL_ELITE_MONSTER", "NEUTRAL_BOSS"}
    attacker_neutral = attacker.kind in neutral_kinds
    target_neutral = target.kind in neutral_kinds
    if attacker_neutral and target_neutral:
        return False
    if attacker_neutral:
        return target_zombie or target.faction in {"BLUE", "RED"}
    if target_neutral:
        return True
    return attacker.faction is not None and target.faction is not None and attacker.faction != target.faction


def create_infection_state(player_id: str, faction: Faction) -> PlayerInfectionState:
    return PlayerInfectionState(
        player_id=player_id,
        faction=faction,
        is_converted_to_zombie=faction == "ZOMBIE",
    )


def add_infection(
    current: PlayerInfectionState,
    raw_amount: int,
    now_ms: int,
    class_id: HumanClass | None = None,
) -> tuple[PlayerInfectionState, bool, int]:
    if current.faction == "ZOMBIE" or current.is_converted_to_zombie or current.is_downed:
        return replace(current), False, 0
    resistance = CLASS_COMBAT_MODIFIERS[class_id]["infectionResistance"] if class_id else 1.0
    scaled = max(1, round(raw_amount / resistance))
    meter = min(MAX_INFECTION_METER, current.infection_meter + scaled)
    downed = meter >= MAX_INFECTION_METER
    next_state = replace(
        current,
        infection_meter=meter,
        is_downed=downed,
        downed_at_timestamp=now_ms if downed else current.downed_at_timestamp,
        transformation_window_expires_at=(
            now_ms + TRANSFORMATION_WINDOW_MS if downed else current.transformation_window_expires_at
        ),
    )
    return next_state, downed, meter - current.infection_meter


def apply_cure(
    current: PlayerInfectionState,
    cure_amount: int,
    class_id: HumanClass | None = None,
) -> tuple[PlayerInfectionState, bool, int]:
    if current.faction == "ZOMBIE" or current.is_converted_to_zombie:
        return replace(current), False, 0
    multiplier = CLASS_COMBAT_MODIFIERS[class_id]["cureMultiplier"] if class_id else 1.0
    meter = max(0, current.infection_meter - round(cure_amount * multiplier))
    rescued = current.is_downed and meter < MAX_INFECTION_METER
    next_state = replace(
        current,
        infection_meter=meter,
        is_downed=False if rescued else current.is_downed,
        downed_at_timestamp=None if rescued else current.downed_at_timestamp,
        transformation_window_expires_at=(
            None if rescued else current.transformation_window_expires_at
        ),
    )
    return next_state, rescued, current.infection_meter - meter


def check_transformation_expiry(
    current: PlayerInfectionState,
    now_ms: int,
) -> tuple[PlayerInfectionState, bool]:
    expiry = current.transformation_window_expires_at
    if (
        not current.is_downed
        or current.is_converted_to_zombie
        or expiry is None
        or now_ms < expiry
    ):
        return replace(current), False
    return PlayerInfectionState(
        player_id=current.player_id,
        faction="ZOMBIE",
        is_converted_to_zombie=True,
    ), True


def consume_biomass(
    current_hp: int,
    max_hp: int,
    biomass_stock: int,
    last_used_at_ms: int,
    now_ms: int,
    faction: Faction,
) -> dict:
    if faction != "ZOMBIE":
        error = "Only Zombie faction can consume Biomass"
    elif biomass_stock <= 0:
        error = "No Biomass available"
    elif now_ms - last_used_at_ms < BIOMASS_COOLDOWN_MS:
        error = "Biomass is on cooldown"
    else:
        healed = min(max_hp, current_hp + max(1, round(max_hp * BIOMASS_HEAL_PERCENT))) - current_hp
        return {
            "success": True,
            "newHp": current_hp + healed,
            "newBiomassStock": biomass_stock - 1,
            "healedAmount": healed,
            "nextAllowedAtMs": now_ms + BIOMASS_COOLDOWN_MS,
        }
    return {
        "success": False,
        "newHp": current_hp,
        "newBiomassStock": biomass_stock,
        "healedAmount": 0,
        "nextAllowedAtMs": last_used_at_ms + BIOMASS_COOLDOWN_MS
        if error == "Biomass is on cooldown" else last_used_at_ms,
        "error": error,
    }


def get_movement_speed_multiplier(faction: Faction, in_graveyard_zone: bool) -> float:
    return 1.0 + ZOMBIE_GRAVEYARD_SPEED_BONUS if faction == "ZOMBIE" and in_graveyard_zone else 1.0


def calculate_damage(
    attack_type: AttackType,
    target_def: int,
    *,
    attacker_class_id: HumanClass | None = None,
    skill_multiplier: float = 1.0,
) -> dict:
    base_damage = {
        "MELEE_LIGHT": BASE_ATK_MELEE,
        "MELEE_HEAVY": BASE_ATK_HEAVY,
        "RANGED": BASE_ATK_RANGED,
        "SIEGE": BASE_ATK_SIEGE,
    }[attack_type]
    multiplier_key = {
        "MELEE_LIGHT": "meleeDamageMultiplier",
        "MELEE_HEAVY": "meleeDamageMultiplier",
        "RANGED": "rangedDamageMultiplier",
        "SIEGE": "siegeDamageMultiplier",
    }[attack_type]
    class_multiplier = (
        CLASS_COMBAT_MODIFIERS[attacker_class_id][multiplier_key]
        if attacker_class_id else 1.0
    )
    defense_factor = 100 / (100 + max(0, target_def))
    final_damage = max(1, min(9999, math.floor(
        base_damage * class_multiplier * skill_multiplier * defense_factor
    )))
    return {
        "finalDamage": final_damage,
        "baseAtk": base_damage,
        "classMultiplier": class_multiplier,
        "defReduction": defense_factor,
    }
