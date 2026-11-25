use std::collections::BTreeMap;

use bm_protocol::{
    BMGameMode, BMMapId, GiantCandySnapshot, KnockoutZoneSnapshot, PartyCupStanding,
};
use nalgebra::Vector3;
use rapier3d::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::ragdoll::PlayerPhysics;

pub const COLOR_RUSH_ROWS: usize = 8;
pub const COLOR_RUSH_COLS: usize = 12;
pub const COLOR_RUSH_CYCLE_SECS: f32 = 6.0;
pub const COLOR_RUSH_DROP_AT_SECS: f32 = 3.5;

pub const COLOR_RUSH_PALETTE: [(&str, &str); 6] = [
    ("red", "heart"),
    ("blue", "diamond"),
    ("green", "leaf"),
    ("yellow", "star"),
    ("purple", "moon"),
    ("orange", "cloud"),
];

pub fn icon_for_color(color: &str) -> &'static str {
    for (c, icon) in COLOR_RUSH_PALETTE {
        if c == color {
            return icon;
        }
    }
    "star"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColorTile {
    pub row: usize,
    pub col: usize,
    pub body_handle: RigidBodyHandle,
    pub collider_handle: ColliderHandle,
    pub color: String,
    pub origin: Vector3<f32>,
    pub dropped: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ColorRushState {
    pub tiles: BTreeMap<(usize, usize), ColorTile>,
    pub safe_color: Option<String>,
    pub safe_icon: Option<String>,
    pub cycle_timer: f32,
    pub is_dropped: bool,
}

impl ColorRushState {
    pub fn to_grid(&self) -> Option<Vec<Vec<String>>> {
        if self.tiles.is_empty() {
            return None;
        }
        let mut grid = vec![vec!["blue".to_string(); COLOR_RUSH_COLS]; COLOR_RUSH_ROWS];
        for ((r, c), tile) in &self.tiles {
            if *r < COLOR_RUSH_ROWS && *c < COLOR_RUSH_COLS {
                grid[*r][*c] = tile.color.clone();
            }
        }
        Some(grid)
    }

    pub fn nearest_safe_tile_center(&self, pos: Vector3<f32>) -> Option<Vector3<f32>> {
        let safe = self.safe_color.as_deref()?;
        let mut best: Option<(f32, Vector3<f32>)> = None;
        for tile in self.tiles.values() {
            if tile.color == safe && !tile.dropped {
                let dx = tile.origin.x - pos.x;
                let dz = tile.origin.z - pos.z;
                let dist_sq = dx * dx + dz * dz;
                if best.as_ref().is_none_or(|(b, _)| dist_sq < *b) {
                    best = Some((dist_sq, tile.origin));
                }
            }
        }
        best.map(|(_, p)| p)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CandyRushState {
    pub giant_candy_id: Option<Uuid>,
    pub small_candy_timer: f32,
    pub team_scores: [u32; 2],
    pub red_basket: Vector3<f32>,
    pub blue_basket: Vector3<f32>,
    pub last_giant_candy_snapshot: Option<GiantCandySnapshot>,
}

impl Default for CandyRushState {
    fn default() -> Self {
        Self {
            giant_candy_id: None,
            small_candy_timer: 2.0,
            team_scores: [0, 0],
            red_basket: Vector3::new(-4.8, 0.0, 0.0),
            blue_basket: Vector3::new(4.8, 0.0, 0.0),
            last_giant_candy_snapshot: None,
        }
    }
}

impl CandyRushState {
    pub fn configure_baskets(&mut self, half_x: f32, floor_y: f32) {
        let bx = (half_x * 0.78).max(2.5);
        self.red_basket = Vector3::new(-bx, floor_y, 0.0);
        self.blue_basket = Vector3::new(bx, floor_y, 0.0);
    }

    pub fn basket_for_team(&self, team_id: u8) -> Vector3<f32> {
        if team_id == 0 {
            self.red_basket
        } else {
            self.blue_basket
        }
    }
}

pub const PARTY_CUP_ROTATION: [(BMGameMode, BMMapId); 6] = [
    (BMGameMode::ColorRush, BMMapId::GummySpringBox),
    (BMGameMode::PlushieKnockout, BMMapId::SteamingDimsumTable),
    (BMGameMode::GummyCandyRush, BMMapId::BobaMilkTeaFactory),
    (BMGameMode::ColorRush, BMMapId::TetCandyTray),
    (BMGameMode::PlushieKnockout, BMMapId::FloatingDuckyTub),
    (BMGameMode::GummyCandyRush, BMMapId::ToyTrainStation),
];

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PartyCupState {
    pub stage_index: usize,
    pub crowns: BTreeMap<Uuid, u32>,
    pub total_scores: BTreeMap<Uuid, u32>,
}

impl PartyCupState {
    pub fn stage_mode_and_map(stage_index: usize) -> (BMGameMode, BMMapId) {
        PARTY_CUP_ROTATION[stage_index % PARTY_CUP_ROTATION.len()]
    }

    pub fn record_round_result(
        &mut self,
        winner_ids: &[Uuid],
        players: &BTreeMap<Uuid, PlayerPhysics>,
    ) {
        for &wid in winner_ids {
            *self.crowns.entry(wid).or_insert(0) += 1;
        }
        for (pid, player) in players {
            self.total_scores.insert(*pid, player.score);
        }
    }

    pub fn standings(&self, players: &BTreeMap<Uuid, PlayerPhysics>) -> Vec<PartyCupStanding> {
        let mut rows: Vec<(Uuid, String, String, u32, u32)> = players
            .iter()
            .map(|(pid, p)| {
                let crowns = self.crowns.get(pid).copied().unwrap_or(p.round_wins);
                let total_score = self
                    .total_scores
                    .get(pid)
                    .copied()
                    .unwrap_or(p.score)
                    .max(p.score);
                (
                    *pid,
                    p.name.clone(),
                    p.plushie_type.clone(),
                    crowns,
                    total_score,
                )
            })
            .collect();

        rows.sort_by(|a, b| b.3.cmp(&a.3).then(b.4.cmp(&a.4)).then(a.0.cmp(&b.0)));

        rows.into_iter()
            .enumerate()
            .map(
                |(idx, (player_id, name, plushie_type, crowns, total_score))| PartyCupStanding {
                    player_id,
                    name,
                    plushie_type,
                    crowns,
                    total_score,
                    placement: (idx + 1) as u32,
                },
            )
            .collect()
    }
}

pub fn is_cylindrical_knockout_map(map_id: BMMapId) -> bool {
    matches!(
        map_id,
        BMMapId::SteamingDimsumTable
            | BMMapId::CottonPeaks
            | BMMapId::FloatingDuckyTub
            | BMMapId::BouncyArena
    )
}

pub fn initial_knockout_zone(half_extents: [f32; 3], floor_y: f32) -> KnockoutZoneSnapshot {
    KnockoutZoneSnapshot {
        min_x: -half_extents[0],
        max_x: half_extents[0],
        min_z: -half_extents[2],
        max_z: half_extents[2],
        water_level: floor_y - 3.5,
    }
}

pub fn compute_knockout_zone(
    map_id: BMMapId,
    half_extents: [f32; 3],
    floor_y: f32,
    round_duration: f32,
    round_time_remaining: f32,
) -> KnockoutZoneSnapshot {
    let dur = round_duration.max(1.0);
    let elapsed_ratio = ((dur - round_time_remaining) / dur).clamp(0.0, 1.0);

    // Sudden Death: shrink begins smoothly after 60s elapsed (final 30s of a 90s round,
    // or final 1/3 for shorter rounds).
    let sudden_death_window = (dur - 60.0).max(dur / 3.0).min(dur);
    let shrink_t = if round_time_remaining <= sudden_death_window {
        ((sudden_death_window - round_time_remaining) / sudden_death_window).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let (cur_half_x, cur_half_z) = if is_cylindrical_knockout_map(map_id) {
        let initial_r = half_extents[0].max(half_extents[2]);
        let min_r = 2.2f32.min(initial_r);
        let cur_r = initial_r - (initial_r - min_r) * shrink_t;
        (cur_r, cur_r)
    } else {
        let min_half_x = (half_extents[0] * 0.38).max(2.2);
        let min_half_z = (half_extents[2] * 0.38).max(2.0);
        (
            half_extents[0] - (half_extents[0] - min_half_x) * shrink_t,
            half_extents[2] - (half_extents[2] - min_half_z) * shrink_t,
        )
    };

    let base_water = floor_y - 3.5;
    let peak_water = if map_id == BMMapId::FloatingDuckyTub {
        floor_y - 0.10
    } else {
        floor_y - 0.55
    };
    let water_t = if map_id == BMMapId::FloatingDuckyTub {
        elapsed_ratio
    } else {
        ((elapsed_ratio - 0.65) / 0.35).clamp(0.0, 1.0)
    };

    KnockoutZoneSnapshot {
        min_x: -cur_half_x,
        max_x: cur_half_x,
        min_z: -cur_half_z,
        max_z: cur_half_z,
        water_level: base_water + (peak_water - base_water) * water_t,
    }
}

/// Phase 6.4 Custom Mutator System (plus Phase 4.7 Friendly Fire toggle).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MutatorConfig {
    pub no_weapons: bool,
    pub one_hit_ko: bool,
    pub drunk_mode: bool,
    pub reverse_controls: bool,
    pub insta_kill: bool,
    pub low_gravity: bool,
    pub friendly_fire: bool,
}

impl MutatorConfig {
    pub fn dizzy_multiplier(&self) -> f32 {
        if self.one_hit_ko {
            10.0
        } else {
            1.0
        }
    }

    pub fn gravity_scale(&self) -> f32 {
        if self.low_gravity {
            0.45
        } else {
            1.0
        }
    }

    pub fn apply_input_transform(&self, move_x: f32, move_z: f32, tick: u32) -> (f32, f32) {
        let mut x = if self.reverse_controls {
            -move_x
        } else {
            move_x
        };
        let mut z = if self.reverse_controls {
            -move_z
        } else {
            move_z
        };
        if self.drunk_mode {
            let wobble = (tick as f32 * 0.08).sin() * 0.35;
            let (s, c) = wobble.sin_cos();
            let rx = x * c - z * s;
            let rz = x * s + z * c;
            x = rx;
            z = rz;
        }
        (x.clamp(-1.0, 1.0), z.clamp(-1.0, 1.0))
    }
}
