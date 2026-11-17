//! Server-authoritative turn-based PvE combat (port of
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
fn simulate_attack(
    attacker_name: &str,
    attacker_atk: i32,
    attacker_elem: &str,
    defender_name: &str,
    defender_hp: i32,
    defender_def: i32,
    defender_elem: &str,
    skill_name: &str,
    skill_power: i32,
) -> (i32, i32, bool, String) {
    let (final_dmg, is_crit, elem_mult) = calc_damage(
        attacker_atk,
        attacker_elem,
        defender_def,
        defender_elem,
        skill_power,
    );
    let new_hp = (defender_hp - final_dmg).max(0);

    let crit_text = if is_crit { " 💥 CRITICAL HIT!" } else { "" };
    let elem_text = if elem_mult > 1.0 {
        " (Elemental Boost! 🔥)"
    } else {
        ""
    };
    let log = format!(
        "{attacker_name} used [{skill_name}] dealing {final_dmg} damage to {defender_name}!{crit_text}{elem_text}"
    );
    (final_dmg, new_hp, is_crit, log)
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

/// Run a full turn-based PvE battle. Returns the outcome + combat log.
pub fn simulate_full_pve_battle(player: &Combatant, opponent: &Opponent) -> BattleOutcome {
    let mut p_hp = player.max_hp;
    let mut o_hp = opponent.hp;
    let p_elem = player.element.as_str();

    let mut logs = vec![format!(
        "⚔️ BATTLE START: {} ({}) vs {}!",
        player.nickname, player.species_name, opponent.name
    )];

    let mut turn = 1;
    let max_turns = 12;
    let player_first = player.speed >= 60;

    while p_hp > 0 && o_hp > 0 && turn <= max_turns {
        logs.push(format!("--- Turn {turn} ---"));

        if player_first {
            let (_, new_hp, _, msg) = simulate_attack(
                &player.nickname,
                player.attack,
                p_elem,
                &opponent.name,
                o_hp,
                opponent.defense,
                &opponent.element,
                "Elemental Assault",
                60,
            );
            o_hp = new_hp;
            logs.push(msg);
            if o_hp <= 0 {
                logs.push(format!("🏆 {} collapsed! Victory!", opponent.name));
                break;
            }

            let (_, new_hp, _, msg) = simulate_attack(
                &opponent.name,
                opponent.attack,
                &opponent.element,
                &player.nickname,
                p_hp,
                player.defense,
                p_elem,
                "Dark Slash",
                50,
            );
            p_hp = new_hp;
            logs.push(msg);
            if p_hp <= 0 {
                logs.push(format!("💀 {} was knocked out! Defeat!", player.nickname));
                break;
            }
        } else {
            let (_, new_hp, _, msg) = simulate_attack(
                &opponent.name,
                opponent.attack,
                &opponent.element,
                &player.nickname,
                p_hp,
                player.defense,
                p_elem,
                "Ambush Strike",
                50,
            );
            p_hp = new_hp;
            logs.push(msg);
            if p_hp <= 0 {
                logs.push(format!("💀 {} was defeated!", player.nickname));
                break;
            }

            let (_, new_hp, _, msg) = simulate_attack(
                &player.nickname,
                player.attack,
                p_elem,
                &opponent.name,
                o_hp,
                opponent.defense,
                &opponent.element,
                "Counter Flare",
                60,
            );
            o_hp = new_hp;
            logs.push(msg);
            if o_hp <= 0 {
                logs.push(format!("🏆 {} fainted! Victory!", opponent.name));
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
}
