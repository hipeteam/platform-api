//! Deterministic Rail Rush map generation.
//!
//! Produces a 48×16 grid with:
//! - 5 starting `Track` tiles at the far left (train spawn),
//! - a `Station` goal at columns 45..47, row 8,
//! - narrow 1–2 tile corridors between tree/rock/water clusters,
//! - exactly 3 ground tools: 1 `Axe`, 1 `Pickaxe`, 1 `BucketEmpty`.

use crate::protocol::{ItemKind, TileKind};
use rand::rngs::SmallRng;
use rand::{RngCore, SeedableRng};

pub const MAP_WIDTH: usize = 48;
pub const MAP_HEIGHT: usize = 16;
pub const STATION_COL: usize = 45;
pub const STATION_ROW: usize = 8;

/// Generated map plus the initial tool spawn locations.
#[derive(Debug, Clone)]
pub struct GeneratedMap {
    pub tiles: Vec<TileKind>,
    pub tools: [((usize, usize), ItemKind); 3],
}

/// Tile at `(x, y)` or `None` out of bounds.
#[cfg(test)]
fn at(tiles: &[TileKind], width: usize, x: usize, y: usize) -> Option<TileKind> {
    if x < width && y < tiles.len() / width {
        Some(tiles[y * width + x])
    } else {
        None
    }
}

fn set(tiles: &mut [TileKind], width: usize, x: usize, y: usize, kind: TileKind) {
    if x < width && y < tiles.len() / width {
        tiles[y * width + x] = kind;
    }
}

/// Carve a straight horizontal corridor of `Empty` tiles.
fn carve_h(tiles: &mut [TileKind], width: usize, y: usize, x0: usize, x1: usize) {
    let (lo, hi) = if x0 <= x1 { (x0, x1) } else { (x1, x0) };
    for x in lo..=hi {
        set(tiles, width, x, y, TileKind::Empty);
    }
}

/// Carve a straight vertical corridor of `Empty` tiles.
fn carve_v(tiles: &mut [TileKind], width: usize, x: usize, y0: usize, y1: usize) {
    let (lo, hi) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
    for y in lo..=hi {
        set(tiles, width, x, y, TileKind::Empty);
    }
}

/// Generate a deterministic map from `seed`.
pub fn generate_map(seed: u64) -> GeneratedMap {
    let mut rng = SmallRng::seed_from_u64(seed);
    let width = MAP_WIDTH;
    let height = MAP_HEIGHT;
    let mut tiles = vec![TileKind::Empty; width * height];

    // --- Starting track (train spawn) at the far left ---
    for x in 0..5 {
        set(&mut tiles, width, x, STATION_ROW, TileKind::Track);
    }

    // --- Station goal at the far right ---
    for x in STATION_COL..(STATION_COL + 3) {
        set(&mut tiles, width, x, STATION_ROW, TileKind::Station);
    }

    // --- Obstacle clusters (trees, rocks, water) with narrow corridors ---
    let clusters: &[(usize, usize, TileKind)] = &[
        (10, 5, TileKind::Tree { hp: 3 }),
        (12, 4, TileKind::Tree { hp: 3 }),
        (11, 7, TileKind::Rock { hp: 3 }),
        (20, 3, TileKind::Rock { hp: 3 }),
        (22, 5, TileKind::Tree { hp: 3 }),
        (21, 8, TileKind::Water),
        (22, 9, TileKind::Water),
        (32, 2, TileKind::Tree { hp: 3 }),
        (33, 4, TileKind::Rock { hp: 3 }),
        (34, 7, TileKind::Tree { hp: 3 }),
        (35, 10, TileKind::Water),
        (40, 6, TileKind::Rock { hp: 3 }),
        (41, 9, TileKind::Tree { hp: 3 }),
    ];

    for &(cx, cy, kind) in clusters {
        // Place the cluster with a small jitter so seeds look slightly different.
        let jx = rng.next_u32() as usize % 2;
        let jy = rng.next_u32() as usize % 2;
        let x = cx.min(width - 1) + jx;
        let y = cy.min(height - 1) + jy;
        set(&mut tiles, width, x, y, kind);
    }

    // Ensure a connected corridor from track to station along STATION_ROW.
    // Start at 5 so the 5 starting track tiles (0..=4) are preserved.
    carve_h(&mut tiles, width, STATION_ROW, 5, STATION_COL - 2);

    // Connect clusters vertically/horizontally to the main corridor with narrow 1-wide cuts so
    // body-blocking situations arise naturally.
    for &(cx, cy, _) in clusters {
        let x = cx.min(width - 1);
        let y = cy.min(height - 1);
        if y != STATION_ROW {
            carve_v(&mut tiles, width, x, y.min(STATION_ROW), y.max(STATION_ROW));
        }
    }

    // --- Tool spawns: exactly 1 Axe, 1 Pickaxe, 1 BucketEmpty on empty ground ---
    let tool_spawns = [
        ((6, STATION_ROW), ItemKind::Axe),
        ((8, STATION_ROW), ItemKind::Pickaxe),
        ((10, STATION_ROW), ItemKind::BucketEmpty),
    ];
    for &(pos, _kind) in &tool_spawns {
        set(&mut tiles, width, pos.0, pos.1, TileKind::Empty);
    }

    GeneratedMap {
        tiles,
        tools: tool_spawns,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generate_map_has_expected_dimensions() {
        let map = generate_map(42);
        assert_eq!(map.tiles.len(), MAP_WIDTH * MAP_HEIGHT);
    }

    #[test]
    fn generate_map_has_five_starting_tracks() {
        let map = generate_map(42);
        let mut count = 0;
        for x in 0..5 {
            if let Some(TileKind::Track) = at(&map.tiles, MAP_WIDTH, x, STATION_ROW) {
                count += 1;
            }
        }
        assert_eq!(count, 5);
    }

    #[test]
    fn generate_map_has_station_at_right_side() {
        let map = generate_map(42);
        let mut found = 0;
        for x in STATION_COL..(STATION_COL + 3) {
            if let Some(TileKind::Station) = at(&map.tiles, MAP_WIDTH, x, STATION_ROW) {
                found += 1;
            }
        }
        assert_eq!(found, 3);
    }

    #[test]
    fn generate_map_spawns_exactly_three_tools() {
        let map = generate_map(42);
        let kinds: Vec<ItemKind> = map.tools.iter().map(|(_, k)| *k).collect();
        assert!(kinds.contains(&ItemKind::Axe));
        assert!(kinds.contains(&ItemKind::Pickaxe));
        assert!(kinds.contains(&ItemKind::BucketEmpty));
        assert_eq!(kinds.len(), 3);
    }

    #[test]
    fn generate_map_is_deterministic() {
        let a = generate_map(7);
        let b = generate_map(7);
        assert_eq!(a.tiles, b.tiles);
        assert_eq!(a.tools, b.tools);
    }

    #[test]
    fn generate_map_has_corridor_from_track_to_station() {
        let map = generate_map(99);
        // The station row between the track start and station must be walkable.
        for x in 4..STATION_COL - 1 {
            assert!(
                matches!(
                    at(&map.tiles, MAP_WIDTH, x, STATION_ROW),
                    Some(TileKind::Empty) | Some(TileKind::Track) | Some(TileKind::Station)
                ),
                "tile at ({x}, {}) not walkable",
                STATION_ROW
            );
        }
    }
}
