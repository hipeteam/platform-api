use std::collections::BTreeMap;
use std::sync::OnceLock;

use nalgebra::Vector3;
use rapier3d::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

const WEAPON_MOVESETS_JSON: &str = include_str!("../data/weapon_movesets.json");

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WeaponMovesetCatalog {
    pub version: u32,
    pub weapons: BTreeMap<String, WeaponMoveset>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WeaponMoveset {
    pub display_name: String,
    pub kind: String,
    pub stats: WeaponStats,
    #[serde(default)]
    pub light_combo: Vec<WeaponAttackFrame>,
    pub heavy_attack: Option<WeaponAttackFrame>,
    pub special: Option<WeaponSpecialMove>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WeaponStats {
    pub damage: f32,
    pub knockback: f32,
    pub attack_speed: f32,
    pub range: f32,
    pub stamina_cost_light: f32,
    pub stamina_cost_heavy: f32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WeaponAttackFrame {
    #[serde(rename = "move")]
    pub move_name: String,
    pub windup_ms: u32,
    pub active_ms: u32,
    pub recovery_ms: u32,
    pub damage_mult: f32,
    pub knockback_mult: f32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WeaponSpecialMove {
    pub name: String,
    #[serde(rename = "move")]
    pub move_name: String,
    pub windup_ms: u32,
    pub active_ms: u32,
    pub recovery_ms: u32,
    pub damage_mult: f32,
    pub knockback_mult: f32,
    pub stamina_cost: f32,
    pub cooldown_sec: f32,
    #[serde(default)]
    pub effects: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedWeaponAttack {
    pub range: f32,
    pub damage_mult: f32,
    pub knockback_mult: f32,
    pub stamina_cost: f32,
}

pub fn weapon_moveset_catalog() -> &'static WeaponMovesetCatalog {
    static CATALOG: OnceLock<WeaponMovesetCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str(WEAPON_MOVESETS_JSON)
            .expect("embedded weapon_movesets.json must be valid JSON")
    })
}

pub fn weapon_moveset(item_type: &str) -> Option<&'static WeaponMoveset> {
    weapon_moveset_catalog().weapons.get(item_type)
}

pub fn resolve_weapon_attack(
    item_type: &str,
    combo_step: usize,
    is_heavy: bool,
) -> Option<ResolvedWeaponAttack> {
    let moveset = weapon_moveset(item_type)?;
    let frame = if is_heavy {
        moveset
            .heavy_attack
            .as_ref()
            .or_else(|| moveset.light_combo.last())?
    } else if !moveset.light_combo.is_empty() {
        let idx = combo_step.min(moveset.light_combo.len() - 1);
        &moveset.light_combo[idx]
    } else {
        moveset.heavy_attack.as_ref()?
    };
    Some(ResolvedWeaponAttack {
        range: moveset.stats.range,
        damage_mult: frame.damage_mult,
        knockback_mult: frame.knockback_mult,
        stamina_cost: if is_heavy {
            moveset.stats.stamina_cost_heavy
        } else {
            moveset.stats.stamina_cost_light
        },
    })
}

pub const ALL_SPAWNABLE_WEAPONS: &[&str] = &[
    "toy_hammer",
    "lollipop_bat",
    "plastic_shovel",
    "frying_pan",
    "racket",
    "sticky_plunger",
    "freeze_gun",
    "taser_gun",
    "plunger_crossbow",
    "water_blaster",
    "bomb",
    "banana",
    "water_balloon",
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WeaponKind {
    Melee(MeleeSpec),
    Gadget(GadgetKind),
    Throwable,
    Trap,
    Candy,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeleeSpec {
    pub range: f32,
    pub force_mult: f32,
    pub lift_y: f32,
    pub dizzy: f32,
    pub pull_force: f32,
    pub deflects_projectiles: bool,
    pub default_durability: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GadgetKind {
    FreezeGun,
    TaserGun,
    PlungerCrossbow,
    WaterBlaster,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TetherPull {
    pub shooter_id: Uuid,
    pub target_id: Uuid,
    pub remaining: f32,
    pub joint_handle: Option<ImpulseJointHandle>,
}

pub fn classify_weapon(item_type: &str) -> WeaponKind {
    match item_type {
        "toy_hammer" => WeaponKind::Melee(MeleeSpec {
            range: 2.5,
            force_mult: 1.65,
            lift_y: 3.4,
            dizzy: 38.0,
            pull_force: 0.0,
            deflects_projectiles: false,
            default_durability: 6,
        }),
        "lollipop_bat" => WeaponKind::Melee(MeleeSpec {
            range: 2.4,
            force_mult: 1.55,
            lift_y: 3.8,
            dizzy: 32.0,
            pull_force: 0.0,
            deflects_projectiles: false,
            default_durability: 6,
        }),
        "plastic_shovel" => WeaponKind::Melee(MeleeSpec {
            range: 2.3,
            force_mult: 1.35,
            lift_y: 4.2,
            dizzy: 24.0,
            pull_force: 0.0,
            deflects_projectiles: false,
            default_durability: 6,
        }),
        "frying_pan" => WeaponKind::Melee(MeleeSpec {
            range: 2.2,
            force_mult: 1.50,
            lift_y: 2.5,
            dizzy: 55.0,
            pull_force: 0.0,
            deflects_projectiles: false,
            default_durability: 5,
        }),
        "racket" => WeaponKind::Melee(MeleeSpec {
            range: 2.35,
            force_mult: 1.60,
            lift_y: 2.2,
            dizzy: 26.0,
            pull_force: 0.0,
            deflects_projectiles: true,
            default_durability: 6,
        }),
        "sticky_plunger" => WeaponKind::Melee(MeleeSpec {
            range: 2.4,
            force_mult: 1.15,
            lift_y: 1.2,
            dizzy: 22.0,
            pull_force: 9.5,
            deflects_projectiles: false,
            default_durability: 5,
        }),
        "freeze_gun" => WeaponKind::Gadget(GadgetKind::FreezeGun),
        "taser_gun" => WeaponKind::Gadget(GadgetKind::TaserGun),
        "plunger_crossbow" => WeaponKind::Gadget(GadgetKind::PlungerCrossbow),
        "water_blaster" => WeaponKind::Gadget(GadgetKind::WaterBlaster),
        "banana" => WeaponKind::Trap,
        "small_candy" | "giant_candy" => WeaponKind::Candy,
        _ => WeaponKind::Throwable,
    }
}

pub fn default_durability_for_item(item_type: &str) -> u32 {
    match classify_weapon(item_type) {
        WeaponKind::Melee(spec) => spec.default_durability,
        WeaponKind::Gadget(GadgetKind::WaterBlaster) => 12,
        WeaponKind::Gadget(_) => 3,
        _ => 1,
    }
}

pub fn collider_for_item(item_type: &str) -> Collider {
    let builder = match item_type {
        "toy_hammer" | "lollipop_bat" | "plastic_shovel" | "frying_pan" | "racket" => {
            ColliderBuilder::cuboid(0.2, 0.45, 0.1)
        }
        "sticky_plunger" => ColliderBuilder::cuboid(0.16, 0.4, 0.16),
        "freeze_gun" | "taser_gun" | "plunger_crossbow" | "water_blaster" => {
            ColliderBuilder::cuboid(0.15, 0.18, 0.35)
        }
        "plunger_bolt" => ColliderBuilder::ball(0.16),
        "bomb" => ColliderBuilder::ball(0.3),
        "banana" => ColliderBuilder::cuboid(0.15, 0.05, 0.4),
        "water_balloon" => ColliderBuilder::ball(0.2),
        "small_candy" => ColliderBuilder::ball(0.24),
        "giant_candy" => ColliderBuilder::ball(0.42),
        _ => ColliderBuilder::ball(0.2),
    };

    let density = match item_type {
        "giant_candy" => 3.5,
        "plunger_bolt" => 0.25,
        _ => 0.5,
    };

    let friction = match item_type {
        "giant_candy" => 0.7,
        _ => 0.4,
    };

    builder
        .friction(friction)
        .restitution(if item_type == "giant_candy" {
            0.25
        } else {
            0.6
        })
        .density(density)
        .collision_groups(crate::ragdoll::item_collision_groups())
        .build()
}

pub fn forward_vec_from_yaw(yaw: f32) -> Vector3<f32> {
    let f = Vector3::new(yaw.sin(), 0.0, yaw.cos());
    if f.magnitude_squared() > 1e-4 {
        f.normalize()
    } else {
        Vector3::new(0.0, 0.0, 1.0)
    }
}

/// Phase 4.6: Ballistic projectile arc specification for thrown weapons & gadgets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProjectileArcSpec {
    pub launch_speed: f32,
    pub loft_angle_rad: f32,
    pub gravity: f32,
    pub impact_dizzy: f32,
    pub impact_impulse: f32,
    pub spin_rad_s: f32,
}

pub fn projectile_arc_for_item(item_type: &str) -> ProjectileArcSpec {
    match item_type {
        "toy_hammer" => ProjectileArcSpec {
            launch_speed: 11.5,
            loft_angle_rad: 0.42,
            gravity: -9.81,
            impact_dizzy: 34.0,
            impact_impulse: 12.0,
            spin_rad_s: 10.0,
        },
        "frying_pan" | "lollipop_bat" | "plastic_shovel" | "racket" => ProjectileArcSpec {
            launch_speed: 12.5,
            loft_angle_rad: 0.36,
            gravity: -9.81,
            impact_dizzy: 28.0,
            impact_impulse: 10.5,
            spin_rad_s: 12.0,
        },
        "bomb" => ProjectileArcSpec {
            launch_speed: 10.5,
            loft_angle_rad: 0.52,
            gravity: -9.81,
            impact_dizzy: 45.0,
            impact_impulse: 14.0,
            spin_rad_s: 6.0,
        },
        "water_balloon" => ProjectileArcSpec {
            launch_speed: 11.0,
            loft_angle_rad: 0.58,
            gravity: -9.81,
            impact_dizzy: 20.0,
            impact_impulse: 8.5,
            spin_rad_s: 5.0,
        },
        "plunger_bolt" => ProjectileArcSpec {
            launch_speed: 19.0,
            loft_angle_rad: 0.08,
            gravity: -9.81,
            impact_dizzy: 16.0,
            impact_impulse: 7.0,
            spin_rad_s: 2.0,
        },
        _ => ProjectileArcSpec {
            launch_speed: 12.0,
            loft_angle_rad: 0.40,
            gravity: -9.81,
            impact_dizzy: 22.0,
            impact_impulse: 9.0,
            spin_rad_s: 8.0,
        },
    }
}

pub fn compute_projectile_velocity(forward: Vector3<f32>, spec: ProjectileArcSpec) -> Vector3<f32> {
    let horiz = Vector3::new(forward.x, 0.0, forward.z);
    let dir = if horiz.magnitude_squared() > 1e-4 {
        horiz.normalize()
    } else {
        Vector3::new(0.0, 0.0, 1.0)
    };
    let (sin_a, cos_a) = spec.loft_angle_rad.sin_cos();
    Vector3::new(
        dir.x * spec.launch_speed * cos_a,
        spec.launch_speed * sin_a,
        dir.z * spec.launch_speed * cos_a,
    )
}

pub fn sample_projectile_arc(
    origin: Vector3<f32>,
    velocity: Vector3<f32>,
    gravity: f32,
    steps: usize,
    dt: f32,
) -> Vec<Vector3<f32>> {
    (0..steps)
        .map(|i| {
            let t = i as f32 * dt;
            Vector3::new(
                origin.x + velocity.x * t,
                origin.y + velocity.y * t + 0.5 * gravity * t * t,
                origin.z + velocity.z * t,
            )
        })
        .collect()
}
