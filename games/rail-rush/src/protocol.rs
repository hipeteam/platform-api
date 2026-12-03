//! Shared client↔server protocol for Rail Rush.
//!
//! All messages are JSON envelopes with a discriminated `type` field so the
//! WebSocket fan-out can route them without a schema registry.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Latest input for one player, refreshed every tick by the room loop.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct PlayerInput {
    pub dx: f32,
    pub dy: f32,
    pub action: bool,
}

/// Kinds of items a player can hold or that can lie on the ground.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ItemKind {
    Axe,
    Pickaxe,
    BucketEmpty,
    BucketFull,
    Wood,
    Iron,
    Rail,
}

/// Terrain tile kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TileKind {
    Empty,
    Tree { hp: u8 },
    Rock { hp: u8 },
    Water,
    Track,
    Station,
}

impl TileKind {
    /// Whether players and the train may pass through this tile.
    pub fn is_walkable(self) -> bool {
        matches!(self, TileKind::Empty | TileKind::Track | TileKind::Station)
    }

    /// Whether this tile is a solid obstacle for movement/collision.
    pub fn is_solid(self) -> bool {
        !self.is_walkable()
    }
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

/// A connected player's in-game entity.
#[derive(Debug, Clone, Serialize)]
pub struct PlayerEntity {
    pub id: String,
    pub name: String,
    pub color_idx: u8,
    pub x: f32,
    pub y: f32,
    pub facing: (i8, i8),
    pub held: Option<ItemKind>,
    pub swing_cooldown: f32,
}

impl PlayerEntity {
    pub fn new(id: String, name: String, color_idx: u8, x: f32, y: f32) -> Self {
        Self {
            id,
            name,
            color_idx,
            x,
            y,
            facing: (1, 0),
            held: None,
            swing_cooldown: 0.0,
        }
    }

    /// Tile the player is facing (used to decide the interaction target).
    pub fn facing_tile(&self) -> (i32, i32) {
        (
            self.x.round() as i32 + self.facing.0 as i32,
            self.y.round() as i32 + self.facing.1 as i32,
        )
    }
}

/// The server-authoritative train.
#[derive(Debug, Clone, Serialize)]
pub struct TrainState {
    /// Ordered list of track tiles from left to right.
    pub path: Vec<(usize, usize)>,
    /// Real index along `path` (e.g. `4.35` means between path[4] and path[5]).
    pub head_progress: f32,
    pub speed_tiles_per_sec: f32,
    pub heat: f32,
    pub on_fire: bool,
    pub fire_timer: f32,
    pub wood_stock: u8,
    pub iron_stock: u8,
    pub rail_stock: u8,
    pub craft_progress: f32,
}

impl TrainState {
    pub fn new(path: Vec<(usize, usize)>) -> Self {
        Self {
            path,
            head_progress: 0.0,
            speed_tiles_per_sec: 0.45,
            heat: 0.0,
            on_fire: false,
            fire_timer: 0.0,
            wood_stock: 0,
            iron_stock: 0,
            rail_stock: 0,
            craft_progress: 0.0,
        }
    }

    /// Tile currently under the train head (for derail / station checks).
    pub fn head_tile(&self) -> Option<(usize, usize)> {
        let idx = self.head_progress.floor() as usize;
        self.path.get(idx).copied()
    }
}

/// A ground item with a serializable position for WS snapshots.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroundItem {
    pub x: usize,
    pub y: usize,
    pub kind: ItemKind,
}

/// The full deterministic game state of one room.
#[derive(Debug, Clone, Serialize)]
pub struct RailRushSim {
    pub width: usize,
    pub height: usize,
    pub tiles: Vec<TileKind>, // width * height
    pub ground_items: Vec<GroundItem>,
    pub players: Vec<PlayerEntity>,
    pub train: TrainState,
    pub inputs: HashMap<String, PlayerInput>, // latest input per connected player
    pub tick: u64,
    pub elapsed_secs: f32,
    pub phase: MatchPhase,
}

impl RailRushSim {
    pub fn new(width: usize, height: usize, tiles: Vec<TileKind>, train: TrainState) -> Self {
        Self {
            width,
            height,
            tiles,
            ground_items: Vec::new(),
            players: Vec::new(),
            train,
            inputs: HashMap::new(),
            tick: 0,
            elapsed_secs: 0.0,
            phase: MatchPhase::Lobby,
        }
    }

    pub fn tile_at(&self, x: usize, y: usize) -> Option<TileKind> {
        if x < self.width && y < self.height {
            Some(self.tiles[y * self.width + x])
        } else {
            None
        }
    }

    pub fn player_by_id(&self, id: &str) -> Option<&PlayerEntity> {
        self.players.iter().find(|p| p.id == id)
    }

    pub fn player_by_id_mut(&mut self, id: &str) -> Option<&mut PlayerEntity> {
        self.players.iter_mut().find(|p| p.id == id)
    }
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
        action: bool,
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
    MapInit {
        width: usize,
        height: usize,
        tiles: Vec<TileKind>,
    },
    Snapshot {
        tick: u64,
        elapsed: f32,
        players: Vec<PlayerEntity>,
        train: TrainState,
        ground_items: Vec<GroundItem>,
        tile_diffs: Vec<(usize, usize, TileKind)>,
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
