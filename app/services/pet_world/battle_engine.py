"""Server-authoritative Turn-based Combat Simulation Engine and Elemental Advantage."""

import random
from typing import Any, Dict, List, Tuple
from app.models.battle_pet import ElementType, PlayerCreature, BattleSpeciesCatalog

# Elemental Advantage matrix: 1.3x damage if advantage, 0.8x if disadvantage
ELEMENT_ADVANTAGES: Dict[str, str] = {
    "fire": "nature",
    "nature": "earth",
    "earth": "lightning",
    "lightning": "water",
    "water": "fire",
    "ice": "fire",
    "light": "dark",
    "dark": "light",
}

def calculate_elemental_multiplier(attacker_elem: str, defender_elem: str) -> float:
    if ELEMENT_ADVANTAGES.get(attacker_elem) == defender_elem:
        return 1.3
    if ELEMENT_ADVANTAGES.get(defender_elem) == attacker_elem:
        return 0.8
    return 1.0

def simulate_creature_attack(
    attacker_name: str,
    attacker_atk: int,
    attacker_elem: str,
    defender_name: str,
    defender_hp: int,
    defender_def: int,
    defender_elem: str,
    skill_name: str = "Strike",
    skill_power: int = 50,
) -> Tuple[int, int, bool, str]:
    """Execute a single attack turn, returns (damage, remaining_hp, is_critical, log_message)."""
    elem_mult = calculate_elemental_multiplier(attacker_elem, defender_elem)
    
    # Critical hit check (10% chance)
    is_crit = random.random() < 0.12
    crit_mult = 1.5 if is_crit else 1.0
    
    # Standard RPG damage formula: (Atk * Power / 100) * (100 / (100 + Def)) * multipliers
    raw_dmg = (attacker_atk * (skill_power / 50.0)) * (100.0 / (100.0 + defender_def))
    final_dmg = max(15, int(raw_dmg * elem_mult * crit_mult * random.uniform(0.9, 1.1)))
    
    new_hp = max(0, defender_hp - final_dmg)
    
    crit_text = " 💥 CRITICAL HIT!" if is_crit else ""
    elem_text = " (Elemental Boost! 🔥)" if elem_mult > 1.0 else ""
    log_msg = f"{attacker_name} used [{skill_name}] dealing {final_dmg} damage to {defender_name}!{crit_text}{elem_text}"
    
    return final_dmg, new_hp, is_crit, log_msg

def simulate_full_pve_battle(
    player_creature: PlayerCreature,
    opponent_name: str = "Wild Shadow Fiend",
    opponent_hp: int = 480,
    opponent_atk: int = 70,
    opponent_def: int = 40,
    opponent_elem: str = "dark",
) -> Tuple[bool, List[str], int, int]:
    """Run full turn-based battle server-side. Returns (is_player_victory, combat_logs, coins, xp)."""
    p_hp = player_creature.max_hp
    o_hp = opponent_hp
    
    p_elem = player_creature.species.element.value if hasattr(player_creature.species.element, "value") else str(player_creature.species.element)
    
    logs: List[str] = [
        f"⚔️ BATTLE START: {player_creature.nickname} ({player_creature.species.name}) vs {opponent_name}!",
    ]
    
    turn = 1
    max_turns = 12
    
    # First turn decided by Speed
    player_first = player_creature.speed >= 60
    
    while p_hp > 0 and o_hp > 0 and turn <= max_turns:
        logs.append(f"--- Turn {turn} ---")
        
        if player_first:
            # Player attacks
            dmg, o_hp, crit, msg = simulate_creature_attack(
                attacker_name=player_creature.nickname,
                attacker_atk=player_creature.attack,
                attacker_elem=p_elem,
                defender_name=opponent_name,
                defender_hp=o_hp,
                defender_def=opponent_def,
                defender_elem=opponent_elem,
                skill_name="Elemental Assault",
                skill_power=60,
            )
            logs.append(msg)
            if o_hp <= 0:
                logs.append(f"🏆 {opponent_name} collapsed! Victory!")
                break
            
            # Opponent counter-attacks
            dmg_o, p_hp, crit_o, msg_o = simulate_creature_attack(
                attacker_name=opponent_name,
                attacker_atk=opponent_atk,
                attacker_elem=opponent_elem,
                defender_name=player_creature.nickname,
                defender_hp=p_hp,
                defender_def=player_creature.defense,
                defender_elem=p_elem,
                skill_name="Dark Slash",
                skill_power=50,
            )
            logs.append(msg_o)
            if p_hp <= 0:
                logs.append(f"💀 {player_creature.nickname} was knocked out! Defeat!")
                break
        else:
            # Opponent attacks first
            dmg_o, p_hp, crit_o, msg_o = simulate_creature_attack(
                attacker_name=opponent_name,
                attacker_atk=opponent_atk,
                attacker_elem=opponent_elem,
                defender_name=player_creature.nickname,
                defender_hp=p_hp,
                defender_def=player_creature.defense,
                defender_elem=p_elem,
                skill_name="Ambush Strike",
                skill_power=50,
            )
            logs.append(msg_o)
            if p_hp <= 0:
                logs.append(f"💀 {player_creature.nickname} was defeated!")
                break
            
            # Player counter-attacks
            dmg, o_hp, crit, msg = simulate_creature_attack(
                attacker_name=player_creature.nickname,
                attacker_atk=player_creature.attack,
                attacker_elem=p_elem,
                defender_name=opponent_name,
                defender_hp=o_hp,
                defender_def=opponent_def,
                defender_elem=opponent_elem,
                skill_name="Counter Flare",
                skill_power=60,
            )
            logs.append(msg)
            if o_hp <= 0:
                logs.append(f"🏆 {opponent_name} fainted! Victory!")
                break
        
        turn += 1
    
    is_victory = p_hp > 0 and o_hp <= 0
    coins = 60 if is_victory else 15
    xp = 40 if is_victory else 10
    
    return is_victory, logs, coins, xp
