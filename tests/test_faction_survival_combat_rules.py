"""Tests for the standalone Faction Survival combat rule set."""

from app.services.faction_survival.combat_rules import (
    ACTIVE_SKILL_DEFINITIONS,
    BIOMASS_COOLDOWN_MS,
    CLASS_COMBAT_MODIFIERS,
    EntityDescriptor,
    add_infection,
    apply_cure,
    calculate_damage,
    can_perform_action,
    can_target_or_attack,
    check_transformation_expiry,
    consume_biomass,
    create_infection_state,
    get_movement_speed_multiplier,
    get_skill_definition,
    get_skills_for_class,
)


def test_class_modifiers_capabilities_and_all_active_skill_definitions():
    assert CLASS_COMBAT_MODIFIERS["WARRIOR"]["siegeDamageMultiplier"] == 1.4
    assert CLASS_COMBAT_MODIFIERS["RANGER"]["trapEffectMultiplier"] == 1.35
    assert CLASS_COMBAT_MODIFIERS["TANK"]["infectionResistance"] == 1.25
    assert can_perform_action("BLUE", "CARRY_ENEMY_FLAG")
    assert not can_perform_action("ZOMBIE", "CARRY_ENEMY_FLAG")
    assert can_perform_action("ZOMBIE", "USE_BIOMASS")
    assert not can_perform_action("RED", "USE_BIOMASS")
    assert len(ACTIVE_SKILL_DEFINITIONS) == 9
    assert all(skill["cooldownMs"] > 0 for skill in ACTIVE_SKILL_DEFINITIONS.values())
    assert get_skill_definition("CHARGE")["rangeOverridePx"] == 300
    assert len(get_skills_for_class("WARRIOR")) == 3
    assert len(get_skills_for_class("RANGER")) == 3
    assert len(get_skills_for_class("TANK")) == 3


def test_faction_matrix_covers_players_neutrals_structures_and_traps():
    blue = EntityDescriptor("blue", "HUMAN_PLAYER", "BLUE")
    blue_ally = EntityDescriptor("blue-ally", "HUMAN_PLAYER", "BLUE")
    red = EntityDescriptor("red", "HUMAN_PLAYER", "RED")
    zombie = EntityDescriptor("zombie", "ZOMBIE_PLAYER", "ZOMBIE")
    zombie_ai = EntityDescriptor("zombie-ai", "ZOMBIE_AI", "ZOMBIE")
    neutral = EntityDescriptor("neutral", "NEUTRAL_BOSS")
    blue_gate = EntityDescriptor("blue-gate", "CASTLE_STRUCTURE", "BLUE")
    red_gate = EntityDescriptor("red-gate", "CASTLE_STRUCTURE", "RED")
    blue_trap = EntityDescriptor("blue-trap", "HUMAN_TRAP", "BLUE")

    assert not can_target_or_attack(blue, blue)
    assert not can_target_or_attack(blue, blue_ally)
    assert can_target_or_attack(blue, red)
    assert can_target_or_attack(zombie, blue)
    assert not can_target_or_attack(zombie, zombie_ai)
    assert can_target_or_attack(neutral, zombie)
    assert can_target_or_attack(blue, neutral)
    assert can_target_or_attack(blue, red_gate)
    assert not can_target_or_attack(blue, blue_gate)
    assert can_target_or_attack(blue_trap, zombie)
    assert can_target_or_attack(blue_trap, neutral)
    assert not can_target_or_attack(blue_trap, blue)


def test_infection_resistance_downed_rescue_expiry_and_zombie_immunity():
    tank_state = create_infection_state("tank", "BLUE")
    tank_state, downed, added = add_infection(tank_state, 40, 1000, "TANK")
    assert (downed, added, tank_state.infection_meter) == (False, 32, 32)
    tank_state, downed, added = add_infection(tank_state, 100, 2000, "TANK")
    assert (downed, added, tank_state.infection_meter) == (True, 68, 100)
    assert tank_state.transformation_window_expires_at == 10_000

    rescued, did_rescue, cured = apply_cure(tank_state, 40, "RANGER")
    assert did_rescue and cured == 44
    assert rescued.infection_meter == 56
    assert rescued.is_downed is False
    assert rescued.transformation_window_expires_at is None

    converted, did_convert = check_transformation_expiry(tank_state, 10_000)
    assert did_convert and converted.faction == "ZOMBIE"
    assert converted.is_converted_to_zombie
    immune, downed, added = add_infection(converted, 100, 11_000)
    assert immune.infection_meter == 0
    assert not downed and added == 0


def test_damage_biomass_and_graveyard_speed_formulas():
    damage = calculate_damage("MELEE_HEAVY", 20, attacker_class_id="WARRIOR", skill_multiplier=1.8)
    assert damage["finalDamage"] == 300
    assert damage["classMultiplier"] == 1.25
    assert calculate_damage("SIEGE", 0, attacker_class_id="WARRIOR")["finalDamage"] == 210

    cooldown = consume_biomass(500, 1000, 1, 100_000, 104_999, "ZOMBIE")
    assert cooldown["success"] is False
    assert cooldown["nextAllowedAtMs"] == 105_000
    used = consume_biomass(500, 1000, 1, 100_000, 100_000 + BIOMASS_COOLDOWN_MS, "ZOMBIE")
    assert used["success"] is True
    assert used["newHp"] == 550
    assert used["newBiomassStock"] == 0
    assert get_movement_speed_multiplier("ZOMBIE", True) == 1.1
    assert get_movement_speed_multiplier("BLUE", True) == 1.0
