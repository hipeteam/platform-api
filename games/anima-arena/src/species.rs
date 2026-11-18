//! Embedded battle species catalog (mirrors `scripts/seed_battle_species.py`).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const MAX_PLAYER_LEVEL: i32 = 65;
pub const TEMPLATE_MAX_LEVEL: i32 = 20;
pub const MAX_SQUAD_SIZE: usize = 4;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SkillSpec {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub skill_type: String,
    pub power: i32,
    pub cd: i32,
    pub heal_percent: i32,
    pub shield_percent: i32,
    pub is_aoe: bool,
}

#[derive(Debug, Clone)]
pub struct CanonicalCreature {
    pub species_id: String,
    pub name: String,
    pub element: String,
    pub role: String,
    pub level: i32,
    pub evolution_tier: i32,
    pub max_hp: i32,
    pub attack: i32,
    pub defense: i32,
    pub speed: i32,
    pub crit_rate: f64,
    pub skills: Vec<SkillSpec>,
}

pub struct SpeciesSeed {
    pub id: &'static str,
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub element: &'static str,
    pub role: &'static str,
    pub is_starter: bool,
    pub base_hp: i32,
    pub base_atk: i32,
    pub base_def: i32,
    pub base_spd: i32,
    pub base_crit_rate: f64,
    pub skills: Value,
    pub evolution_line: Value,
    pub asset_bundle_id: &'static str,
}

/// The 15 canonical species (5 starters + 10 additional).
pub fn species_seed() -> Vec<SpeciesSeed> {
    vec![
        SpeciesSeed {
            id: "ember_wolf",
            name: "Ember Wolf",
            title: "Crimson Blaze Predator",
            description: "A ferocious wolf enveloped in wild flames. Excels at swift physical lunges and burning strike assaults.",
            element: "fire",
            role: "attacker",
            is_starter: true,
            base_hp: 520,
            base_atk: 92,
            base_def: 48,
            base_spd: 75,
            base_crit_rate: 0.10,
            skills: json!([
                {"id": "flame_fang", "name": "Flame Fang", "type": "basic", "power": 45, "cd": 0, "desc": "Bites enemy with blazing teeth."},
                {"id": "inferno_burst", "name": "Inferno Burst", "type": "skill", "power": 85, "cd": 2, "desc": "Releases an explosive fiery blast."},
                {"id": "solar_howl", "name": "Solar Howl Ultimate", "type": "ultimate", "power": 140, "cd": 4, "desc": "Howls to scorch all foes with radiant sunfire."}
            ]),
            evolution_line: json!(["Ember Wolf", "Inferno Wolf", "Solar Fenrir"]),
            asset_bundle_id: "ember_wolf_v1",
        },
        SpeciesSeed {
            id: "moss_golem",
            name: "Moss Golem",
            title: "Ancient Granite Guardian",
            description: "A colossal earthen sentinel clad in living moss and vines. High endurance, absorbing blows for the team.",
            element: "earth",
            role: "tank",
            is_starter: true,
            base_hp: 750,
            base_atk: 65,
            base_def: 85,
            base_spd: 40,
            base_crit_rate: 0.03,
            skills: json!([
                {"id": "stone_slam", "name": "Stone Slam", "type": "basic", "power": 40, "cd": 0, "desc": "Slams fist into enemy."},
                {"id": "earthen_bastion", "name": "Earthen Bastion", "type": "skill", "power": 30, "cd": 3, "desc": "Grants high protective shield and fortifies armor."},
                {"id": "tectonic_cataclysm", "name": "Tectonic Cataclysm", "type": "ultimate", "power": 110, "cd": 4, "desc": "Shatters earth to stun and crush opponents."}
            ]),
            evolution_line: json!(["Moss Golem", "Ancient Guardian", "Earth Titan"]),
            asset_bundle_id: "moss_golem_v1",
        },
        SpeciesSeed {
            id: "storm_hawk",
            name: "Storm Hawk",
            title: "Lightning Gale Raider",
            description: "A raptor crowned with crackling thunder. Strikes with supersonic velocity and electrifying criticals.",
            element: "lightning",
            role: "assassin",
            is_starter: true,
            base_hp: 460,
            base_atk: 98,
            base_def: 42,
            base_spd: 95,
            base_crit_rate: 0.15,
            skills: json!([
                {"id": "volt_talons", "name": "Volt Talons", "type": "basic", "power": 50, "cd": 0, "desc": "Quick electrical slash."},
                {"id": "lightning_dive", "name": "Lightning Dive", "type": "skill", "power": 90, "cd": 2, "desc": "Dives from skies with shockwave impact."},
                {"id": "tempest_vortex", "name": "Tempest Vortex", "type": "ultimate", "power": 150, "cd": 4, "desc": "Summons lightning maelstrom."}
            ]),
            evolution_line: json!(["Storm Hawk", "Thunder Roc", "Tempest Phoenix"]),
            asset_bundle_id: "storm_hawk_v1",
        },
        SpeciesSeed {
            id: "frost_serpent",
            name: "Frost Serpent",
            title: "Glacial Coil Dominator",
            description: "Slithers from frozen abysses. Freezes targets in permafrost, slowing turn speeds and crippling attacks.",
            element: "ice",
            role: "controller",
            is_starter: true,
            base_hp: 540,
            base_atk: 80,
            base_def: 60,
            base_spd: 65,
            base_crit_rate: 0.08,
            skills: json!([
                {"id": "ice_shard", "name": "Ice Shard", "type": "basic", "power": 45, "cd": 0, "desc": "Hurls sharp icy needle."},
                {"id": "permafrost_prison", "name": "Permafrost Prison", "type": "skill", "power": 70, "cd": 3, "desc": "Freezes target to prevent next action."},
                {"id": "blizzard_wipeout", "name": "Blizzard Wipeout", "type": "ultimate", "power": 125, "cd": 4, "desc": "Sweeps field with absolute zero blizzard."}
            ]),
            evolution_line: json!(["Frost Serpent", "Glacier Wyrm", "Eternal Ice Dragon"]),
            asset_bundle_id: "frost_serpent_v1",
        },
        SpeciesSeed {
            id: "bloom_guardian",
            name: "Bloom Guardian",
            title: "Verdant Life Tender",
            description: "A mystical flora fairy. Heals allies, purifies negative debuffs and empowers team stats with natural essence.",
            element: "nature",
            role: "support",
            is_starter: true,
            base_hp: 580,
            base_atk: 60,
            base_def: 58,
            base_spd: 68,
            base_crit_rate: 0.05,
            skills: json!([
                {"id": "petal_strike", "name": "Petal Strike", "type": "basic", "power": 40, "cd": 0, "desc": "Throws sharp jade petals."},
                {"id": "spring_dew_heal", "name": "Spring Dew Heal", "type": "skill", "power": 0, "cd": 2, "desc": "Restores 35% HP to lowest ally."},
                {"id": "sanctuary_rebirth", "name": "Sanctuary Rebirth", "type": "ultimate", "power": 80, "cd": 4, "desc": "Heals whole team and grants regeneration aura."}
            ]),
            evolution_line: json!(["Bloom Guardian", "Lotus Archon", "World Tree Deity"]),
            asset_bundle_id: "bloom_guardian_v1",
        },
        SpeciesSeed {
            id: "shadow_abyss_tiger",
            name: "Shadow Tiger",
            title: "Nightfall Reaver",
            description: "Stalks the void shadows, striking with stealth claws and blinding dark matter.",
            element: "dark",
            role: "assassin",
            is_starter: false,
            base_hp: 490,
            base_atk: 96,
            base_def: 45,
            base_spd: 88,
            base_crit_rate: 0.18,
            skills: json!([{"id": "void_claw", "name": "Void Claw", "type": "basic", "power": 50}]),
            evolution_line: json!(["Shadow Tiger", "Nether Stalker"]),
            asset_bundle_id: "shadow_tiger_v1",
        },
        SpeciesSeed {
            id: "flame_drake",
            name: "Flame Drake",
            title: "Volcanic Wyvern",
            description: "A winged draconian spewing relentless rivers of magma.",
            element: "fire",
            role: "attacker",
            is_starter: false,
            base_hp: 600,
            base_atk: 94,
            base_def: 62,
            base_spd: 60,
            base_crit_rate: 0.10,
            skills: json!([{"id": "magma_breath", "name": "Magma Breath", "type": "basic", "power": 55}]),
            evolution_line: json!(["Flame Drake", "Pyroclastic Overlord"]),
            asset_bundle_id: "flame_drake_v1",
        },
        SpeciesSeed {
            id: "coral_leviathan",
            name: "Coral Leviathan",
            title: "Tidecaller Behemoth",
            description: "A colossal sea creature commanding whirlpools and tidal waves.",
            element: "water",
            role: "tank",
            is_starter: false,
            base_hp: 780,
            base_atk: 62,
            base_def: 80,
            base_spd: 45,
            base_crit_rate: 0.04,
            skills: json!([{"id": "tidal_surge", "name": "Tidal Surge", "type": "basic", "power": 45}]),
            evolution_line: json!(["Coral Leviathan", "Deep Ocean Sovereign"]),
            asset_bundle_id: "coral_leviathan_v1",
        },
        SpeciesSeed {
            id: "crystal_rhino",
            name: "Crystal Rhino",
            title: "Diamond Horn Fortress",
            description: "Armor forged from unbreakable diamond crystals. Reflects energy blasts.",
            element: "earth",
            role: "tank",
            is_starter: false,
            base_hp: 720,
            base_atk: 72,
            base_def: 88,
            base_spd: 38,
            base_crit_rate: 0.05,
            skills: json!([{"id": "quartz_ram", "name": "Quartz Ram", "type": "basic", "power": 50}]),
            evolution_line: json!(["Crystal Rhino", "Adamant Behemoth"]),
            asset_bundle_id: "crystal_rhino_v1",
        },
        SpeciesSeed {
            id: "thunder_panther",
            name: "Thunder Panther",
            title: "High Voltage Chaser",
            description: "Moves like blue lightning across jagged crags. High burst critical strikes.",
            element: "lightning",
            role: "assassin",
            is_starter: false,
            base_hp: 480,
            base_atk: 99,
            base_def: 44,
            base_spd: 92,
            base_crit_rate: 0.20,
            skills: json!([{"id": "spark_fang", "name": "Spark Fang", "type": "basic", "power": 52}]),
            evolution_line: json!(["Thunder Panther", "Apex Voltage Hunter"]),
            asset_bundle_id: "thunder_panther_v1",
        },
        SpeciesSeed {
            id: "lunar_stag",
            name: "Lunar Stag",
            title: "Starlight Healer",
            description: "Its antlers glow with soothing moonlight, curing poison and revitalizing spirits.",
            element: "light",
            role: "support",
            is_starter: false,
            base_hp: 560,
            base_atk: 64,
            base_def: 62,
            base_spd: 72,
            base_crit_rate: 0.06,
            skills: json!([{"id": "starlight_blessing", "name": "Starlight Blessing", "type": "basic", "power": 40}]),
            evolution_line: json!(["Lunar Stag", "Celestial Sovereign"]),
            asset_bundle_id: "lunar_stag_v1",
        },
        SpeciesSeed {
            id: "iron_beetle",
            name: "Iron Beetle",
            title: "Metallic Carapace Brute",
            description: "Armored insect that can pin down heavy opponents with razor-sharp mandibles.",
            element: "earth",
            role: "controller",
            is_starter: false,
            base_hp: 650,
            base_atk: 70,
            base_def: 78,
            base_spd: 50,
            base_crit_rate: 0.05,
            skills: json!([{"id": "iron_pincer", "name": "Iron Pincer", "type": "basic", "power": 48}]),
            evolution_line: json!(["Iron Beetle", "Steel Colossus"]),
            asset_bundle_id: "iron_beetle_v1",
        },
        SpeciesSeed {
            id: "venom_spider",
            name: "Venom Spider",
            title: "Noxious Webweaver",
            description: "Spins corrosive venom webs that steadily drain opponent vitality every turn.",
            element: "nature",
            role: "controller",
            is_starter: false,
            base_hp: 510,
            base_atk: 82,
            base_def: 52,
            base_spd: 74,
            base_crit_rate: 0.12,
            skills: json!([{"id": "toxic_bite", "name": "Toxic Bite", "type": "basic", "power": 46}]),
            evolution_line: json!(["Venom Spider", "Broodmother Queen"]),
            asset_bundle_id: "venom_spider_v1",
        },
        SpeciesSeed {
            id: "abyss_shark",
            name: "Abyss Shark",
            title: "Carnivorous Depth Terror",
            description: "Hunts in the deepest ocean trenches, smelling blood from nautical miles away.",
            element: "water",
            role: "attacker",
            is_starter: false,
            base_hp: 610,
            base_atk: 95,
            base_def: 55,
            base_spd: 70,
            base_crit_rate: 0.14,
            skills: json!([{"id": "hydro_chomp", "name": "Hydro Chomp", "type": "basic", "power": 54}]),
            evolution_line: json!(["Abyss Shark", "Megalodon Sovereign"]),
            asset_bundle_id: "abyss_shark_v1",
        },
        SpeciesSeed {
            id: "phoenix_wisp",
            name: "Phoenix Wisp",
            title: "Eternal Rebirth Spark",
            description: "A divine avian spirit that rises stronger each time it endures hardship in battle.",
            element: "light",
            role: "attacker",
            is_starter: false,
            base_hp: 580,
            base_atk: 90,
            base_def: 56,
            base_spd: 78,
            base_crit_rate: 0.11,
            skills: json!([{"id": "solar_flare", "name": "Solar Flare", "type": "basic", "power": 50}]),
            evolution_line: json!(["Phoenix Wisp", "Immortal Firebird"]),
            asset_bundle_id: "phoenix_wisp_v1",
        },
    ]
}

/// Find a canonical species in the embedded catalog by ID (case-insensitive).
pub fn find_species(species_id: &str) -> Option<SpeciesSeed> {
    let needle = species_id.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return None;
    }
    species_seed()
        .into_iter()
        .find(|s| s.id.eq_ignore_ascii_case(&needle))
}

/// Map an arbitrary or unowned element string onto a capped starter template.
pub fn starter_template_for_element(element: &str) -> SpeciesSeed {
    let target_id = match element.trim().to_ascii_lowercase().as_str() {
        "earth" => "moss_golem",
        "lightning" => "storm_hawk",
        "ice" | "water" => "frost_serpent",
        "nature" => "bloom_guardian",
        _ => "ember_wolf",
    };
    find_species(target_id).unwrap_or_else(|| species_seed().into_iter().next().unwrap())
}

/// Parse a catalog `skills` JSON array into typed [`SkillSpec`] entries.
pub fn parse_skills(raw: &Value) -> Vec<SkillSpec> {
    let mut out = Vec::new();
    if let Some(items) = raw.as_array() {
        for item in items {
            let id = item
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("basic")
                .to_string();
            let name = item
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(&id)
                .to_string();
            let skill_type = item
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("basic")
                .to_string();
            let power = item
                .get("power")
                .and_then(Value::as_i64)
                .unwrap_or(45)
                .clamp(0, 200) as i32;
            let cd = item
                .get("cd")
                .and_then(Value::as_i64)
                .unwrap_or(0)
                .clamp(0, 10) as i32;
            let heal_percent = match id.as_str() {
                "spring_dew_heal" => 35,
                "sanctuary_rebirth" => 20,
                _ => item
                    .get("healPercent")
                    .and_then(Value::as_i64)
                    .unwrap_or(0)
                    .clamp(0, 50) as i32,
            };
            let shield_percent = match id.as_str() {
                "earthen_bastion" => 25,
                _ => item
                    .get("shieldPercent")
                    .and_then(Value::as_i64)
                    .unwrap_or(0)
                    .clamp(0, 40) as i32,
            };
            let is_aoe = matches!(
                id.as_str(),
                "solar_howl" | "blizzard_wipeout" | "tempest_vortex" | "sanctuary_rebirth"
            );
            out.push(SkillSpec {
                id,
                name,
                skill_type,
                power,
                cd,
                heal_percent,
                shield_percent,
                is_aoe,
            });
        }
    }
    if out.is_empty() {
        out.push(SkillSpec {
            id: "basic".to_string(),
            name: "Basic Strike".to_string(),
            skill_type: "basic".to_string(),
            power: 45,
            cd: 0,
            heal_percent: 0,
            shield_percent: 0,
            is_aoe: false,
        });
    }
    out
}

/// Compute server-authoritative creature stats from a catalog [`SpeciesSeed`].
pub fn compute_canonical_stats(
    sp: &SpeciesSeed,
    level: i32,
    evolution_tier: i32,
    is_db_owned: bool,
) -> CanonicalCreature {
    compute_canonical_stats_from_parts(
        sp.id,
        sp.name,
        sp.element,
        sp.role,
        sp.base_hp,
        sp.base_atk,
        sp.base_def,
        sp.base_spd,
        sp.base_crit_rate,
        &sp.skills,
        level,
        evolution_tier,
        is_db_owned,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn compute_canonical_stats_from_parts(
    species_id: &str,
    name: &str,
    element: &str,
    role: &str,
    base_hp: i32,
    base_atk: i32,
    base_def: i32,
    base_spd: i32,
    base_crit_rate: f64,
    skills_val: &Value,
    level: i32,
    evolution_tier: i32,
    is_db_owned: bool,
) -> CanonicalCreature {
    let max_lvl = if is_db_owned {
        MAX_PLAYER_LEVEL
    } else {
        TEMPLATE_MAX_LEVEL
    };
    let lvl = level.clamp(1, max_lvl);
    let tier = if is_db_owned {
        evolution_tier.clamp(1, 3)
    } else {
        1
    };

    let lvl_steps = lvl - 1;
    let evo_steps = tier - 1;

    CanonicalCreature {
        species_id: species_id.to_string(),
        name: name.to_string(),
        element: element.to_ascii_lowercase(),
        role: role.to_ascii_lowercase(),
        level: lvl,
        evolution_tier: tier,
        max_hp: (base_hp + lvl_steps * 45 + evo_steps * 120).max(100),
        attack: (base_atk + lvl_steps * 8 + evo_steps * 25).max(10),
        defense: (base_def + lvl_steps * 6 + evo_steps * 20).max(5),
        speed: (base_spd + lvl_steps * 3 + evo_steps * 10).max(10),
        crit_rate: base_crit_rate.clamp(0.01, 0.5),
        skills: parse_skills(skills_val),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn seeds_fifteen_species_with_five_starters() {
        let all = species_seed();
        assert_eq!(all.len(), 15);
        let starters = all.iter().filter(|s| s.is_starter).count();
        assert_eq!(starters, 5);
    }

    #[test]
    fn species_ids_are_unique() {
        let ids: HashSet<&str> = species_seed().iter().map(|s| s.id).collect();
        assert_eq!(ids.len(), 15);
    }

    #[test]
    fn template_level_and_stats_are_clamped() {
        let sp = find_species("ember_wolf").unwrap();
        let capped = compute_canonical_stats(&sp, 9999, 99, false);
        assert_eq!(capped.level, TEMPLATE_MAX_LEVEL);
        assert_eq!(capped.evolution_tier, 1);
        assert_eq!(capped.attack, 92 + (TEMPLATE_MAX_LEVEL - 1) * 8);
        assert_eq!(capped.max_hp, 520 + (TEMPLATE_MAX_LEVEL - 1) * 45);
    }
}
