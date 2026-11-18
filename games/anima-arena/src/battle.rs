//! Server-authoritative turn-based PvE combat (ported from the legacy Python battle engine).
//! `app/services/pet_world/battle_engine.py`).

use rand::Rng;

const ELEMENT_ADVANTAGES: &[(&str, &str)] = &[
    ("fire", "nature"),
    ("nature", "earth"),
    ("earth", "lightning"),
    ("lightning", "water"),
    ("water", "fire"),
    ("ice", "fire"),
    ("light", "dark"),
    ("dark", "light"),
];

pub struct Combatant {
    pub nickname: String,
    pub species_name: String,
    pub attack: i32,
    pub defense: i32,
    pub speed: i32,
    pub element: String,
    pub max_hp: i32,
}

pub struct Opponent {
    pub name: String,
    pub hp: i32,
    pub attack: i32,
    pub defense: i32,
    pub element: String,
}

pub struct BattleOutcome {
    pub is_victory: bool,
    pub logs: Vec<String>,
    pub coins: i32,
    pub xp: i32,
}

fn advantage_of(element: &str) -> Option<&'static str> {
    ELEMENT_ADVANTAGES
        .iter()
        .find(|(attacker, _)| *attacker == element)
        .map(|(_, defender)| *defender)
}

/// 1.3x if advantage, 0.8x if disadvantage, else 1.0x.
pub fn elemental_multiplier(attacker_elem: &str, defender_elem: &str) -> f64 {
    if advantage_of(attacker_elem) == Some(defender_elem) {
        return 1.3;
    }
    if advantage_of(defender_elem) == Some(attacker_elem) {
        return 0.8;
    }
    1.0
}

#[allow(clippy::too_many_arguments)]
fn simulate_attack_in_stage(
    attacker_name: &str,
    attacker_atk: i32,
    attacker_elem: &str,
    defender_name: &str,
    defender_hp: i32,
    defender_def: i32,
    defender_elem: &str,
    skill_name: &str,
    skill_power: i32,
    stage_id: &str,
) -> (i32, i32, bool, String) {
    let (base_dmg, is_crit, elem_mult) = calc_damage(
        attacker_atk,
        attacker_elem,
        defender_def,
        defender_elem,
        skill_power,
    );
    let stage_mult = stage_modifier(stage_id).element_multiplier(attacker_elem);
    let final_dmg = ((base_dmg as f64 * stage_mult).round() as i32).max(15);
    let new_hp = (defender_hp - final_dmg).max(0);

    let crit_text = if is_crit {
        " ðŸ’¥ CRITICAL HIT!"
    } else {
        ""
    };
    let elem_text = if elem_mult > 1.0 {
        " (Elemental Boost! ðŸ”¥)"
    } else {
        ""
    };
    let stage_text = if stage_mult > 1.0 {
        " [Stage Boost]"
    } else {
        ""
    };
    let log = format!(
        "{attacker_name} used [{skill_name}] dealing {final_dmg} damage to {defender_name}!{crit_text}{elem_text}{stage_text}"
    );
    (final_dmg, new_hp, is_crit, log)
}

/// Arena modifier configuration keyed by `stage_id`.
#[derive(Debug, Clone, PartialEq)]
pub struct StageModifier {
    pub stage_id: String,
    pub boosted_elements: &'static [&'static str],
    pub dampened_elements: &'static [&'static str],
    pub element_boost_mult: f64,
    pub element_dampen_mult: f64,
    pub crit_bonus: f64,
    pub speed_bonus_elements: &'static [&'static str],
    pub speed_bonus: i32,
    pub heal_mult: f64,
}

impl StageModifier {
    pub fn element_multiplier(&self, element: &str) -> f64 {
        let norm = element.trim().to_ascii_lowercase();
        if self.boosted_elements.contains(&norm.as_str()) {
            self.element_boost_mult
        } else if self.dampened_elements.contains(&norm.as_str()) {
            self.element_dampen_mult
        } else {
            1.0
        }
    }

    pub fn effective_speed(&self, element: &str, base_speed: i32) -> i32 {
        let norm = element.trim().to_ascii_lowercase();
        if self.speed_bonus_elements.contains(&norm.as_str()) {
            base_speed + self.speed_bonus
        } else {
            base_speed
        }
    }
}

/// Resolve deterministic arena modifiers from a `stage_id`.
pub fn stage_modifier(stage_id: &str) -> StageModifier {
    let norm = stage_id.trim().to_ascii_lowercase();
    match norm.as_str() {
        "volcano" | "volcanic_den" | "caldera" | "wild_zone_fire" => StageModifier {
            stage_id: norm,
            boosted_elements: &["fire", "earth"],
            dampened_elements: &["ice", "nature"],
            element_boost_mult: 1.15,
            element_dampen_mult: 0.90,
            crit_bonus: 0.0,
            speed_bonus_elements: &[],
            speed_bonus: 0,
            heal_mult: 1.0,
        },
        "ocean" | "ice_cave" | "marsh" | "wild_zone_water" => StageModifier {
            stage_id: norm,
            boosted_elements: &["water", "ice"],
            dampened_elements: &["fire"],
            element_boost_mult: 1.15,
            element_dampen_mult: 0.90,
            crit_bonus: 0.0,
            speed_bonus_elements: &[],
            speed_bonus: 0,
            heal_mult: 1.0,
        },
        "forest" | "ancient_ruins" | "meadow_glade" | "wild_zone_nature" => StageModifier {
            stage_id: norm,
            boosted_elements: &["nature", "earth"],
            dampened_elements: &[],
            element_boost_mult: 1.15,
            element_dampen_mult: 1.0,
            crit_bonus: 0.0,
            speed_bonus_elements: &[],
            speed_bonus: 0,
            heal_mult: 1.15,
        },
        "void" | "eclipse" | "shadow_arena" | "wild_zone_dark" => StageModifier {
            stage_id: norm,
            boosted_elements: &["dark", "light"],
            dampened_elements: &[],
            element_boost_mult: 1.15,
            element_dampen_mult: 1.0,
            crit_bonus: 0.08,
            speed_bonus_elements: &[],
            speed_bonus: 0,
            heal_mult: 1.0,
        },
        "sky_island" | "storm" | "storm_peak" | "wild_zone_lightning" => StageModifier {
            stage_id: norm,
            boosted_elements: &["lightning"],
            dampened_elements: &["earth"],
            element_boost_mult: 1.15,
            element_dampen_mult: 0.90,
            crit_bonus: 0.0,
            speed_bonus_elements: &["lightning"],
            speed_bonus: 10,
            heal_mult: 1.0,
        },
        _ => StageModifier {
            stage_id: if norm.is_empty() {
                "wild_zone_1".to_string()
            } else {
                norm
            },
            boosted_elements: &[],
            dampened_elements: &[],
            element_boost_mult: 1.0,
            element_dampen_mult: 1.0,
            crit_bonus: 0.0,
            speed_bonus_elements: &[],
            speed_bonus: 0,
            heal_mult: 1.0,
        },
    }
}

/// Deterministic damage breakdown returned by [`calc_damage_deterministic`].
#[derive(Debug, Clone, Copy)]
pub struct DamageBreakdown {
    pub damage: i32,
    pub is_crit: bool,
    pub elemental_multiplier: f64,
    pub stage_multiplier: f64,
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn deterministic_unit_float(seed: u64) -> f64 {
    let bits = splitmix64(seed) >> 11;
    (bits as f64) / ((1u64 << 53) as f64)
}

/// Deterministic damage formula used by server-authoritative PvP (and seeded tests).
#[allow(clippy::too_many_arguments)]
pub fn calc_damage_deterministic(
    attacker_atk: i32,
    attacker_elem: &str,
    attacker_crit_rate: f64,
    defender_def: i32,
    defender_elem: &str,
    skill_power: i32,
    stage_id: &str,
    seed: u64,
) -> DamageBreakdown {
    let atk = attacker_atk.max(1) as f64;
    let def = defender_def.max(0) as f64;
    let power = skill_power.max(10) as f64;

    let elem_mult = elemental_multiplier(attacker_elem, defender_elem);
    let stage = stage_modifier(stage_id);
    let stage_mult = stage.element_multiplier(attacker_elem);

    let effective_crit = (attacker_crit_rate + stage.crit_bonus).clamp(0.0, 0.75);
    let is_crit = deterministic_unit_float(seed) < effective_crit;
    let crit_mult = if is_crit { 1.5 } else { 1.0 };

    let variance = 0.95 + deterministic_unit_float(seed ^ 0xA5A5_5A5A_1234_5678) * 0.10;
    let raw_dmg = (atk * (power / 50.0)) * (100.0 / (100.0 + def));
    let damage = ((raw_dmg * elem_mult * stage_mult * crit_mult * variance).round() as i32).max(15);

    DamageBreakdown {
        damage,
        is_crit,
        elemental_multiplier: elem_mult,
        stage_multiplier: stage_mult,
    }
}

/// Compute a single hit's damage, crit flag, and elemental multiplier.
///
/// Shared by the PvE battle loop and the realtime PvP turn resolver so both
/// paths use one deterministic-ish damage formula.
pub fn calc_damage(
    attacker_atk: i32,
    attacker_elem: &str,
    defender_def: i32,
    defender_elem: &str,
    skill_power: i32,
) -> (i32, bool, f64) {
    let mut rng = rand::thread_rng();
    let elem_mult = elemental_multiplier(attacker_elem, defender_elem);
    let is_crit = rng.gen_bool(0.12);
    let crit_mult = if is_crit { 1.5 } else { 1.0 };

    let raw_dmg = (attacker_atk as f64 * (skill_power as f64 / 50.0))
        * (100.0 / (100.0 + defender_def as f64));
    let variance = rng.gen_range(0.9..1.1);
    let final_dmg = ((raw_dmg * elem_mult * crit_mult * variance) as i32).max(15);
    (final_dmg, is_crit, elem_mult)
}

/// Run a full turn-based PvE battle in a given `stage_id`.
pub fn simulate_full_pve_battle_in_stage(
    player: &Combatant,
    opponent: &Opponent,
    stage_id: &str,
) -> BattleOutcome {
    let mut p_hp = player.max_hp;
    let mut o_hp = opponent.hp;
    let p_elem = player.element.as_str();
    let stage = stage_modifier(stage_id);

    let mut logs = vec![format!(
        "âš”ï¸ BATTLE START: {} ({}) vs {} [{}]!",
        player.nickname, player.species_name, opponent.name, stage.stage_id
    )];

    let mut turn = 1;
    let max_turns = 12;
    let player_first = stage.effective_speed(p_elem, player.speed) >= 60;

    while p_hp > 0 && o_hp > 0 && turn <= max_turns {
        logs.push(format!("--- Turn {turn} ---"));

        if player_first {
            let (_, new_hp, _, msg) = simulate_attack_in_stage(
                &player.nickname,
                player.attack,
                p_elem,
                &opponent.name,
                o_hp,
                opponent.defense,
                &opponent.element,
                "Elemental Assault",
                60,
                stage_id,
            );
            o_hp = new_hp;
            logs.push(msg);
            if o_hp <= 0 {
                logs.push(format!("ðŸ† {} collapsed! Victory!", opponent.name));
                break;
            }

            let (_, new_hp, _, msg) = simulate_attack_in_stage(
                &opponent.name,
                opponent.attack,
                &opponent.element,
                &player.nickname,
                p_hp,
                player.defense,
                p_elem,
                "Dark Slash",
                50,
                stage_id,
            );
            p_hp = new_hp;
            logs.push(msg);
            if p_hp <= 0 {
                logs.push(format!("ðŸ’€ {} was knocked out! Defeat!", player.nickname));
                break;
            }
        } else {
            let (_, new_hp, _, msg) = simulate_attack_in_stage(
                &opponent.name,
                opponent.attack,
                &opponent.element,
                &player.nickname,
                p_hp,
                player.defense,
                p_elem,
                "Ambush Strike",
                50,
                stage_id,
            );
            p_hp = new_hp;
            logs.push(msg);
            if p_hp <= 0 {
                logs.push(format!("ðŸ’€ {} was defeated!", player.nickname));
                break;
            }

            let (_, new_hp, _, msg) = simulate_attack_in_stage(
                &player.nickname,
                player.attack,
                p_elem,
                &opponent.name,
                o_hp,
                opponent.defense,
                &opponent.element,
                "Counter Flare",
                60,
                stage_id,
            );
            o_hp = new_hp;
            logs.push(msg);
            if o_hp <= 0 {
                logs.push(format!("ðŸ† {} fainted! Victory!", opponent.name));
                break;
            }
        }

        turn += 1;
    }

    let is_victory = p_hp > 0 && o_hp <= 0;
    let coins = if is_victory { 60 } else { 15 };
    let xp = if is_victory { 40 } else { 10 };

    BattleOutcome {
        is_victory,
        logs,
        coins,
        xp,
    }
}

/// Run a full turn-based PvE battle. Returns the outcome + combat log.
pub fn simulate_full_pve_battle(player: &Combatant, opponent: &Opponent) -> BattleOutcome {
    simulate_full_pve_battle_in_stage(player, opponent, "wild_zone_1")
}

/// Wild PvE opponents (mirrors the Python `wild_opponents` list).
pub fn random_opponent() -> Opponent {
    const OPPONENTS: &[(&str, i32, i32, i32, &str)] = &[
        ("Wild Shadow Tiger", 480, 75, 42, "dark"),
        ("Rogue Flame Drake", 520, 80, 50, "fire"),
        ("Abyssal Reef Lurker", 500, 70, 55, "water"),
        ("Thunder Hornet Swarm", 420, 85, 38, "lightning"),
    ];
    let mut rng = rand::thread_rng();
    let idx = rng.gen_range(0..OPPONENTS.len());
    let (name, hp, attack, defense, element) = OPPONENTS[idx];
    Opponent {
        name: name.to_string(),
        hp,
        attack,
        defense,
        element: element.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elemental_advantage_matrix() {
        assert_eq!(elemental_multiplier("fire", "nature"), 1.3);
        assert_eq!(elemental_multiplier("water", "fire"), 1.3);
        assert_eq!(elemental_multiplier("nature", "fire"), 0.8);
        assert_eq!(elemental_multiplier("fire", "water"), 0.8);
        assert_eq!(elemental_multiplier("fire", "ice"), 0.8);
        assert_eq!(elemental_multiplier("dark", "light"), 1.3);
    }

    #[test]
    fn battle_always_produces_a_result() {
        let player = Combatant {
            nickname: "Ember".into(),
            species_name: "Ember Wolf".into(),
            attack: 92,
            defense: 48,
            speed: 75,
            element: "fire".into(),
            max_hp: 520,
        };
        let opponent = Opponent {
            name: "Wild Shadow Tiger".into(),
            hp: 480,
            attack: 75,
            defense: 42,
            element: "dark".into(),
        };
        let outcome = simulate_full_pve_battle(&player, &opponent);
        assert!(!outcome.logs.is_empty());
        assert!(outcome.logs[0].contains("BATTLE START"));
        assert!(outcome.coins == 60 || outcome.coins == 15);
        assert!(outcome.xp == 40 || outcome.xp == 10);
    }

    #[test]
    fn opponent_selection_is_valid() {
        let opp = random_opponent();
        assert!(!opp.name.is_empty());
        assert!(opp.hp > 0 && opp.attack > 0);
    }

    #[test]
    fn deterministic_damage_and_stage_modifiers_apply() {
        let neutral = calc_damage_deterministic(92, "fire", 0.0, 48, "dark", 50, "wild_zone_1", 42);
        let volcano = calc_damage_deterministic(92, "fire", 0.0, 48, "dark", 50, "volcano", 42);
        let ocean = calc_damage_deterministic(92, "fire", 0.0, 48, "dark", 50, "ocean", 42);
        assert_eq!(neutral.stage_multiplier, 1.0);
        assert_eq!(volcano.stage_multiplier, 1.15);
        assert_eq!(ocean.stage_multiplier, 0.90);
        assert!(volcano.damage > neutral.damage);
        assert!(neutral.damage > ocean.damage);

        // Same seed produces identical result
        let repeat = calc_damage_deterministic(92, "fire", 0.12, 48, "dark", 50, "volcano", 99);
        let repeat2 = calc_damage_deterministic(92, "fire", 0.12, 48, "dark", 50, "volcano", 99);
        assert_eq!(repeat.damage, repeat2.damage);
        assert_eq!(repeat.is_crit, repeat2.is_crit);
    }
}
