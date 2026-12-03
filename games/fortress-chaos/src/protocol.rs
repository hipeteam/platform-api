//! Shared client↔server protocol for Fortress Chaos.
//!
//! All messages are JSON envelopes with a discriminated `type` field.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Which wall side of the fortress.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Side {
    North,
    South,
    East,
    West,
}

/// Item a player can carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CarryItem {
    Ammo,
    WoodPlank,
}

/// Enemy types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EnemyKind {
    Goblin,
    Orc,
    Sapper,
}

/// A wall segment on one side of the fortress.
#[derive(Debug, Clone, Serialize)]
pub struct WallSegment {
    pub side: Side,
    pub hp: i32,
    pub max_hp: i32,
}

impl WallSegment {
    pub fn new(side: Side) -> Self {
        Self {
            side,
            hp: 100,
            max_hp: 100,
        }
    }

    pub fn is_breached(&self) -> bool {
        self.hp <= 0
    }
}

/// A cannon on one side of the fortress.
#[derive(Debug, Clone, Serialize)]
pub struct Cannon {
    pub side: Side,
    pub x: f32,
    pub y: f32,
    pub aim_offset_rad: f32,
    pub ammo: u8,
    pub cooldown: f32,
}

impl Cannon {
    pub fn new(side: Side, x: f32, y: f32) -> Self {
        Self {
            side,
            x,
            y,
            aim_offset_rad: 0.0,
            ammo: 0,
            cooldown: 0.0,
        }
    }
}

/// A connected player's in-game entity.
#[derive(Debug, Clone, Serialize)]
pub struct PlayerEntity {
    pub id: String,
    pub name: String,
    pub color_idx: u8,
    pub x: f32,
    pub y: f32,
    pub hp: i32,
    pub max_hp: i32,
    pub downed: bool,
    pub revive_progress: f32,
    pub carrying: Option<CarryItem>,
}

impl PlayerEntity {
    pub fn new(id: String, name: String, color_idx: u8, x: f32, y: f32) -> Self {
        Self {
            id,
            name,
            color_idx,
            x,
            y,
            hp: 100,
            max_hp: 100,
            downed: false,
            revive_progress: 0.0,
            carrying: None,
        }
    }
}

/// An enemy entity.
#[derive(Debug, Clone, Serialize)]
pub struct EnemyEntity {
    pub id: u32,
    pub kind: EnemyKind,
    pub side: Side,
    pub x: f32,
    pub y: f32,
    pub hp: i32,
    pub attack_cooldown: f32,
}

/// A cannon projectile.
#[derive(Debug, Clone, Serialize)]
pub struct Projectile {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub ttl: f32,
}

/// Match lifecycle phase.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "phase", content = "reason")]
pub enum MatchPhase {
    Lobby,
    Playing,
    Victory { elapsed_secs: f32 },
    Defeat { reason: String },
}

/// The full deterministic game state of one room.
#[derive(Debug, Clone, Serialize)]
pub struct FortressSim {
    pub core_hp: i32,
    pub core_max_hp: i32,
    pub wave: u8,
    pub wave_break_timer: f32,
    pub spawn_queue: Vec<(f32, EnemyKind, usize)>,
    pub walls: [WallSegment; 4],
    pub cannons: [Cannon; 4],
    pub players: Vec<PlayerEntity>,
    pub enemies: Vec<EnemyEntity>,
    pub projectiles: Vec<Projectile>,
    pub ground_items: Vec<(u32, CarryItem, f32, f32)>,
    pub inputs: HashMap<String, PlayerInput>,
    pub phase: MatchPhase,
    pub tick: u64,
    pub elapsed_secs: f32,
}

impl FortressSim {
    pub fn new() -> Self {
        Self {
            core_hp: 200,
            core_max_hp: 200,
            wave: 1,
            wave_break_timer: 0.0,
            spawn_queue: Vec::new(),
            walls: [
                WallSegment::new(Side::North),
                WallSegment::new(Side::South),
                WallSegment::new(Side::East),
                WallSegment::new(Side::West),
            ],
            cannons: [
                Cannon::new(Side::North, 600.0, 220.0),
                Cannon::new(Side::South, 600.0, 680.0),
                Cannon::new(Side::East, 880.0, 450.0),
                Cannon::new(Side::West, 320.0, 450.0),
            ],
            players: Vec::new(),
            enemies: Vec::new(),
            projectiles: Vec::new(),
            ground_items: Vec::new(),
            inputs: HashMap::new(),
            phase: MatchPhase::Lobby,
            tick: 0,
            elapsed_secs: 0.0,
        }
    }

    pub fn player_by_id(&self, id: &str) -> Option<&PlayerEntity> {
        self.players.iter().find(|p| p.id == id)
    }

    pub fn player_by_id_mut(&mut self, id: &str) -> Option<&mut PlayerEntity> {
        self.players.iter_mut().find(|p| p.id == id)
    }

    pub fn wall_by_side(&self, side: Side) -> &WallSegment {
        &self.walls[side as usize]
    }

    pub fn wall_by_side_mut(&mut self, side: Side) -> &mut WallSegment {
        &mut self.walls[side as usize]
    }

    pub fn cannon_by_side(&self, side: Side) -> &Cannon {
        &self.cannons[side as usize]
    }

    pub fn cannon_by_side_mut(&mut self, side: Side) -> &mut Cannon {
        &mut self.cannons[side as usize]
    }
}

impl Default for FortressSim {
    fn default() -> Self {
        Self::new()
    }
}

/// Latest input for one player.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct PlayerInput {
    pub dx: f32,
    pub dy: f32,
    pub action_pressed: bool,
    pub action_held: bool,
    pub drop_pressed: bool,
}

/// Client → Server messages.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum ClientMsg {
    Ready {
        ready: bool,
    },
    Start,
    Input {
        seq: u64,
        dx: f32,
        dy: f32,
        action_pressed: bool,
        action_held: bool,
        drop_pressed: bool,
    },
    Rematch,
}

/// Server → Client messages.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", content = "data")]
pub enum ServerMsg {
    RoomState {
        room_code: String,
        host_id: String,
        players: Vec<PlayerEntry>,
        phase: MatchPhase,
    },
    Snapshot {
        tick: u64,
        elapsed: f32,
        core_hp: i32,
        core_max_hp: i32,
        wave: u8,
        wave_break_timer: f32,
        walls: Vec<WallSegment>,
        cannons: Vec<Cannon>,
        players: Vec<PlayerEntity>,
        enemies: Vec<EnemyEntity>,
        projectiles: Vec<Projectile>,
        ground_items: Vec<(u32, CarryItem, f32, f32)>,
    },
    MatchEnd {
        result: String,
        reason: String,
        elapsed: f32,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct PlayerEntry {
    pub id: String,
    pub name: String,
    pub color_idx: u8,
    pub ready: bool,
}
