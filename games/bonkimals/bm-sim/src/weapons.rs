use nalgebra::Vector3;
use rapier3d::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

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
