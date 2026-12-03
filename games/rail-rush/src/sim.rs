//! Core server-authoritative simulation for Rail Rush.
//!
//! Runs at 20 Hz (`dt = 0.05`). All gameplay (movement, tool use, track laying,
//! train physics, overheat, win/loss) is deterministic and computed here.

use crate::protocol::{
    GroundItem, ItemKind, MatchPhase, PlayerEntity, PlayerInput, RailRushSim, TileKind,
};

const PLAYER_RADIUS: f32 = 0.34;
const PLAYER_SPEED: f32 = 4.5; // tiles per second
const SWING_COOLDOWN_SEC: f32 = 0.45;
const HEAT_PER_SEC: f32 = 3.5;
const HEAT_OVERHEAT: f32 = 100.0;
const FIRE_SECONDS_TO_DEFEAT: f32 = 10.0;
const FIRE_SPEED_MULT: f32 = 1.4;
const CRAFT_INTERVAL_SEC: f32 = 1.5;
const STOCK_MAX: u8 = 4;
const BUCKET_EXTINGUISH_RANGE: f32 = 1.5;

impl RailRushSim {
    /// Index of a tile in the flat `tiles` buffer.
    fn tile_idx(&self, x: usize, y: usize) -> usize {
        y * self.width + x
    }

    /// Register / refresh the latest input for a player.
    pub fn apply_input(&mut self, id: &str, dx: f32, dy: f32, action: bool) {
        let input = self.inputs.entry(id.to_string()).or_default();
        input.dx = dx;
        input.dy = dy;
        input.action = action;
    }

    /// Advance the simulation by `dt` seconds.
    pub fn step(&mut self, dt: f32) {
        self.tick = self.tick.saturating_add(1);
        self.elapsed_secs += dt;

        if matches!(self.phase, MatchPhase::Playing) {
            self.apply_movements(dt);
            self.process_actions();
            self.auto_chop_and_mine(dt);
            self.update_train(dt);
        }
    }

    // ---- movement ---------------------------------------------------------

    fn apply_movements(&mut self, dt: f32) {
        let step = PLAYER_SPEED * dt;
        let ids: Vec<String> = self.players.iter().map(|p| p.id.clone()).collect();
        for id in ids {
            let input = self.inputs.get(&id).copied().unwrap_or_default();
            let Some(player) = self.player_by_id(&id) else {
                continue;
            };
            let (nx, ny, facing) = self.candidate_position(player, input, step);
            let facing_changed = facing != player.facing;
            let Some(player) = self.player_by_id_mut(&id) else {
                continue;
            };
            player.x = nx;
            player.y = ny;
            if facing_changed {
                player.facing = facing;
            }
            if player.swing_cooldown > 0.0 {
                player.swing_cooldown = (player.swing_cooldown - dt).max(0.0);
            }
        }
    }

    /// Compute the next position/facing without mutating anything.
    fn candidate_position(
        &self,
        player: &PlayerEntity,
        input: PlayerInput,
        step: f32,
    ) -> (f32, f32, (i8, i8)) {
        let (dx, dy) = normalize(input.dx, input.dy);
        let facing = if dx != 0.0 || dy != 0.0 {
            dominant_direction(dx, dy)
        } else {
            player.facing
        };
        let mut nx = player.x;
        let mut ny = player.y;
        if dx != 0.0 || dy != 0.0 {
            let cand_x = nx + dx * step;
            if self.can_move_to(player, cand_x, ny) {
                nx = cand_x;
            }
            let cand_y = ny + dy * step;
            if self.can_move_to(player, nx, cand_y) {
                ny = cand_y;
            }
        }
        (nx, ny, facing)
    }

    fn can_move_to(&self, player: &PlayerEntity, nx: f32, ny: f32) -> bool {
        // Keep the player circle inside the map bounds.
        if nx < PLAYER_RADIUS || nx > (self.width as f32) - PLAYER_RADIUS {
            return false;
        }
        if ny < PLAYER_RADIUS || ny > (self.height as f32) - PLAYER_RADIUS {
            return false;
        }
        // Solid tiles overlapping the player circle.
        if self.circle_overlaps_solid(nx, ny) {
            return false;
        }
        // Body blocking: other player circles may not overlap.
        for other in &self.players {
            if other.id == player.id {
                continue;
            }
            let dx = nx - other.x;
            let dy = ny - other.y;
            if dx * dx + dy * dy < (2.0 * PLAYER_RADIUS) * (2.0 * PLAYER_RADIUS) {
                return false;
            }
        }
        true
    }

    fn circle_overlaps_solid(&self, cx: f32, cy: f32) -> bool {
        let r = PLAYER_RADIUS;
        let x0 = (cx - r).floor().max(0.0) as usize;
        let x1 = (cx + r).floor().min(self.width as f32 - 1e-4) as usize;
        let y0 = (cy - r).floor().max(0.0) as usize;
        let y1 = (cy + r).floor().min(self.height as f32 - 1e-4) as usize;
        for y in y0..=y1 {
            for x in x0..=x1 {
                if x >= self.width || y >= self.height {
                    continue;
                }
                let kind = self.tiles[self.tile_idx(x, y)];
                if !kind.is_walkable() && circle_rect_overlap(cx, cy, r, x as f32, y as f32) {
                    return true;
                }
            }
        }
        false
    }

    // ---- actions ----------------------------------------------------------

    fn process_actions(&mut self) {
        let ids: Vec<String> = self.players.iter().map(|p| p.id.clone()).collect();
        for id in ids {
            let input = self.inputs.get(&id).copied().unwrap_or_default();
            if !input.action {
                continue;
            }
            let Some(player) = self.player_by_id(&id) else {
                continue;
            };
            let (tx, ty) = player.facing_tile();
            if !self.in_bounds(tx, ty) {
                continue;
            }
            let held = player.held;
            let (px, py) = (player.x, player.y);
            // Consume the action edge so a held press only fires once per tick.
            if let Some(input) = self.inputs.get_mut(&id) {
                input.action = false;
            }
            self.handle_interaction(&id, held, px, py, tx, ty);
        }
    }

    fn handle_interaction(
        &mut self,
        id: &str,
        held: Option<ItemKind>,
        px: f32,
        py: f32,
        tx: i32,
        ty: i32,
    ) {
        match held {
            Some(ItemKind::Rail) => self.try_place_rail_for(id, tx, ty),
            Some(ItemKind::Wood) | Some(ItemKind::Iron) => {
                self.try_deposit_material(id, tx, ty, held.expect("Wood or Iron"))
            }
            Some(ItemKind::BucketFull) => self.try_extinguish(id, px, py, tx, ty),
            Some(ItemKind::BucketEmpty) => self.try_fill_water(id, px, py, tx, ty),
            Some(ItemKind::Axe) | Some(ItemKind::Pickaxe) => self.drop_item(id, tx, ty),
            None => self.try_pickup(id, px, py, tx, ty),
        }
    }

    fn try_pickup(&mut self, id: &str, px: f32, py: f32, tx: i32, ty: i32) {
        let Some(player) = self.player_by_id(id) else {
            return;
        };
        if player.held.is_some() {
            return;
        }
        let target = (tx as usize, ty as usize);
        // Pick up a tool/item lying on the ground in front of the player.
        let ground_pos = self
            .ground_items
            .iter()
            .position(|gi| gi.x == target.0 && gi.y == target.1);
        let item = ground_pos.map(|pos| self.ground_items.remove(pos).kind);
        if let Some(item) = item {
            if let Some(p) = self.player_by_id_mut(id) {
                p.held = Some(item);
            }
            return;
        }
        // Pick up a crafted rail from the crafter carriage.
        if let Some(crafter) = self.crafter_tile() {
            if (tx, ty) == crafter && self.train.rail_stock > 0 {
                self.train.rail_stock -= 1;
                if let Some(p) = self.player_by_id_mut(id) {
                    p.held = Some(ItemKind::Rail);
                }
            }
        }
        let _ = (px, py);
    }

    fn drop_item(&mut self, id: &str, tx: i32, ty: i32) {
        let target = (tx as usize, ty as usize);
        let held = {
            let Some(player) = self.player_by_id(id) else {
                return;
            };
            match player.held {
                Some(h) => h,
                None => return,
            }
        };
        let tile_empty = self.tile_at(target.0, target.1) == Some(TileKind::Empty);
        let ground_pos = self
            .ground_items
            .iter()
            .position(|gi| gi.x == target.0 && gi.y == target.1);
        match ground_pos {
            Some(pos) => {
                // Swap with whatever lies on the facing tile.
                let ground = self.ground_items.remove(pos).kind;
                self.ground_items.push(GroundItem {
                    x: target.0,
                    y: target.1,
                    kind: held,
                });
                if let Some(p) = self.player_by_id_mut(id) {
                    p.held = Some(ground);
                }
            }
            None => {
                if tile_empty {
                    self.ground_items.push(GroundItem {
                        x: target.0,
                        y: target.1,
                        kind: held,
                    });
                    if let Some(p) = self.player_by_id_mut(id) {
                        p.held = None;
                    }
                } else if let Some(p) = self.player_by_id_mut(id) {
                    // Nothing there; put the held item back (no-op drop).
                    p.held = Some(held);
                }
            }
        }
    }

    fn try_place_rail(&mut self, tx: i32, ty: i32) {
        let target = (tx as usize, ty as usize);
        let Some(track_head) = self.train.path.last().copied() else {
            return;
        };
        // Must be an empty tile orthogonally adjacent to the track head.
        if !adjacent(target, track_head) {
            return;
        }
        if self.tile_at(target.0, target.1) != Some(TileKind::Empty) {
            return;
        }
        self.set_tile(target.0, target.1, TileKind::Track);
        self.train.path.push(target);
    }

    fn try_place_rail_for(&mut self, id: &str, tx: i32, ty: i32) {
        self.try_place_rail(tx, ty);
        if let Some(player) = self.player_by_id_mut(id) {
            player.held = None;
        }
    }

    fn try_deposit_material(&mut self, id: &str, tx: i32, ty: i32, held: ItemKind) {
        let Some(storage) = self.storage_tile() else {
            return;
        };
        if (tx, ty) != storage {
            return;
        }
        let can_store = match held {
            ItemKind::Wood => self.train.wood_stock < STOCK_MAX,
            ItemKind::Iron => self.train.iron_stock < STOCK_MAX,
            _ => false,
        };
        if !can_store {
            return;
        }
        if let Some(player) = self.player_by_id_mut(id) {
            player.held = None;
        }
        match held {
            ItemKind::Wood => self.train.wood_stock += 1,
            ItemKind::Iron => self.train.iron_stock += 1,
            _ => {}
        }
    }

    fn try_fill_water(&mut self, id: &str, px: f32, py: f32, tx: i32, ty: i32) {
        if self.tile_at(tx as usize, ty as usize) != Some(TileKind::Water) {
            return;
        }
        // Player must be adjacent to the water tile to scoop.
        let (ppx, ppy) = (px.round() as i32, py.round() as i32);
        if !adjacent((ppx as usize, ppy as usize), (tx as usize, ty as usize)) {
            return;
        }
        if let Some(p) = self.player_by_id_mut(id) {
            p.held = Some(ItemKind::BucketFull);
        }
    }

    fn try_extinguish(&mut self, id: &str, px: f32, py: f32, _tx: i32, _ty: i32) {
        if !self.train.on_fire {
            return;
        }
        let Some(engine) = self.train.head_tile() else {
            return;
        };
        // Splash range measured from the player to the engine.
        let dx = px - engine.0 as f32;
        let dy = py - engine.1 as f32;
        if (dx * dx + dy * dy).sqrt() > BUCKET_EXTINGUISH_RANGE {
            return;
        }
        if let Some(p) = self.player_by_id_mut(id) {
            p.held = Some(ItemKind::BucketEmpty);
        }
        self.train.on_fire = false;
        self.train.fire_timer = 0.0;
        self.train.heat = 0.0;
    }

    // ---- auto chop / mine -------------------------------------------------

    fn auto_chop_and_mine(&mut self, _dt: f32) {
        let ids: Vec<String> = self.players.iter().map(|p| p.id.clone()).collect();
        for id in ids {
            let (held, (tx, ty), swing_cooldown) = {
                let Some(player) = self.player_by_id(&id) else {
                    continue;
                };
                if player.swing_cooldown > 0.0 {
                    continue;
                }
                (player.held, player.facing_tile(), player.swing_cooldown)
            };
            if swing_cooldown > 0.0 {
                continue;
            }
            if !self.in_bounds(tx, ty) {
                continue;
            }
            match held {
                Some(ItemKind::Axe) => {
                    if let Some(TileKind::Tree { hp }) = self.tile_at(tx as usize, ty as usize) {
                        let new_hp = hp.saturating_sub(1);
                        if let Some(player) = self.player_by_id_mut(&id) {
                            player.swing_cooldown = SWING_COOLDOWN_SEC;
                        }
                        if new_hp == 0 {
                            self.set_tile(tx as usize, ty as usize, TileKind::Empty);
                            self.ground_items.push(GroundItem {
                                x: tx as usize,
                                y: ty as usize,
                                kind: ItemKind::Wood,
                            });
                        } else {
                            self.set_tile(tx as usize, ty as usize, TileKind::Tree { hp: new_hp });
                        }
                    }
                }
                Some(ItemKind::Pickaxe) => {
                    if let Some(TileKind::Rock { hp }) = self.tile_at(tx as usize, ty as usize) {
                        let new_hp = hp.saturating_sub(1);
                        if let Some(player) = self.player_by_id_mut(&id) {
                            player.swing_cooldown = SWING_COOLDOWN_SEC;
                        }
                        if new_hp == 0 {
                            self.set_tile(tx as usize, ty as usize, TileKind::Empty);
                            self.ground_items.push(GroundItem {
                                x: tx as usize,
                                y: ty as usize,
                                kind: ItemKind::Iron,
                            });
                        } else {
                            self.set_tile(tx as usize, ty as usize, TileKind::Rock { hp: new_hp });
                        }
                    }
                }
                _ => {}
            }
        }
    }

    // ---- train ------------------------------------------------------------

    fn update_train(&mut self, dt: f32) {
        let train = &mut self.train;

        // Crafting: 1 Wood + 1 Iron every 1.5s → 1 Rail (max 4 on the crafter).
        train.craft_progress += dt;
        if train.craft_progress >= CRAFT_INTERVAL_SEC {
            train.craft_progress = 0.0;
            if train.wood_stock >= 1 && train.iron_stock >= 1 && train.rail_stock < STOCK_MAX {
                train.wood_stock -= 1;
                train.iron_stock -= 1;
                train.rail_stock += 1;
            }
        }

        // Speed picks up in the second half of the laid track.
        let half = (train.path.len() as f32) / 2.0;
        train.speed_tiles_per_sec = if train.head_progress > half {
            0.65
        } else {
            0.45
        };
        if train.on_fire {
            train.speed_tiles_per_sec *= FIRE_SPEED_MULT;
        }

        // Heat builds continuously while moving.
        train.heat = (train.heat + HEAT_PER_SEC * dt).min(HEAT_OVERHEAT);
        if train.heat >= HEAT_OVERHEAT {
            train.on_fire = true;
        }

        if train.on_fire {
            train.fire_timer += dt;
            if train.fire_timer >= FIRE_SECONDS_TO_DEFEAT {
                self.phase = MatchPhase::Defeat {
                    reason: "overheated".to_string(),
                };
                return;
            }
        }

        // Advance along the laid track.
        let advance = train.speed_tiles_per_sec * dt;
        train.head_progress += advance;
        let head_idx = train.head_progress.floor() as usize;
        if head_idx >= train.path.len() {
            self.phase = MatchPhase::Defeat {
                reason: "derailed".to_string(),
            };
            return;
        }
        let head_tile = train.path[head_idx];

        // Station reached → victory.
        if self.tile_at(head_tile.0, head_tile.1) == Some(TileKind::Station) {
            self.phase = MatchPhase::Victory {
                elapsed_secs: self.elapsed_secs,
            };
            return;
        }
        if self.tile_at(head_tile.0, head_tile.1) != Some(TileKind::Track) {
            self.phase = MatchPhase::Defeat {
                reason: "derailed".to_string(),
            };
        }
    }

    // ---- helpers ----------------------------------------------------------

    fn in_bounds(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && (x as usize) < self.width && (y as usize) < self.height
    }

    fn set_tile(&mut self, x: usize, y: usize, kind: TileKind) {
        if x < self.width && y < self.height {
            let idx = self.tile_idx(x, y);
            self.tiles[idx] = kind;
        }
    }

    /// Tile of the storage carriage (one behind the engine).
    fn storage_tile(&self) -> Option<(i32, i32)> {
        let idx = self.train.head_progress.floor() as usize;
        if idx >= 1 {
            let t = self.train.path[idx - 1];
            Some((t.0 as i32, t.1 as i32))
        } else {
            None
        }
    }

    /// Tile of the crafter carriage (two behind the engine).
    fn crafter_tile(&self) -> Option<(i32, i32)> {
        let idx = self.train.head_progress.floor() as usize;
        if idx >= 2 {
            let t = self.train.path[idx - 2];
            Some((t.0 as i32, t.1 as i32))
        } else {
            None
        }
    }
}

fn normalize(dx: f32, dy: f32) -> (f32, f32) {
    let mag = (dx * dx + dy * dy).sqrt();
    if mag > 0.0 {
        (dx / mag, dy / mag)
    } else {
        (0.0, 0.0)
    }
}

fn dominant_direction(dx: f32, dy: f32) -> (i8, i8) {
    if dx.abs() >= dy.abs() {
        if dx > 0.0 {
            (1, 0)
        } else if dx < 0.0 {
            (-1, 0)
        } else {
            (0, 0)
        }
    } else if dy > 0.0 {
        (0, 1)
    } else if dy < 0.0 {
        (0, -1)
    } else {
        (0, 0)
    }
}

fn circle_rect_overlap(cx: f32, cy: f32, r: f32, rx: f32, ry: f32) -> bool {
    let closest_x = cx.clamp(rx, rx + 1.0);
    let closest_y = cy.clamp(ry, ry + 1.0);
    let dx = cx - closest_x;
    let dy = cy - closest_y;
    dx * dx + dy * dy < r * r
}

fn adjacent(a: (usize, usize), b: (usize, usize)) -> bool {
    (a.0 as i32 - b.0 as i32).abs() + (a.1 as i32 - b.1 as i32).abs() == 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::TrainState;

    fn empty_sim() -> RailRushSim {
        let tiles = vec![TileKind::Empty; 48 * 16];
        let path = vec![(0usize, 8), (1, 8), (2, 8), (3, 8), (4, 8)];
        RailRushSim::new(48, 16, tiles, TrainState::new(path))
    }

    fn player(id: &str, x: f32, y: f32, held: Option<ItemKind>) -> PlayerEntity {
        let mut p = PlayerEntity::new(id.to_string(), id.to_string(), 0, x, y);
        p.held = held;
        p
    }

    #[test]
    fn test_chop_tree_requires_axe_and_drops_wood() {
        let mut sim = empty_sim();
        sim.phase = MatchPhase::Playing;
        for x in 0..5 {
            sim.set_tile(x, 8, TileKind::Track);
        }
        sim.set_tile(11, 8, TileKind::Tree { hp: 3 });
        sim.players
            .push(player("p1", 9.5, 8.0, Some(ItemKind::Axe)));
        sim.players[0].facing = (1, 0);

        // Three swings to fell the tree.
        for _ in 0..3 {
            sim.apply_input("p1", 0.0, 0.0, false);
            sim.step(0.5);
        }
        assert_eq!(sim.tiles[sim.tile_idx(11, 8)], TileKind::Empty);
        assert!(sim
            .ground_items
            .iter()
            .any(|gi| gi.x == 11 && gi.y == 8 && gi.kind == ItemKind::Wood));
    }

    #[test]
    fn test_chop_tree_without_axe_does_nothing() {
        let mut sim = empty_sim();
        sim.phase = MatchPhase::Playing;
        for x in 0..5 {
            sim.set_tile(x, 8, TileKind::Track);
        }
        sim.set_tile(11, 8, TileKind::Tree { hp: 3 });
        sim.players.push(player("p1", 9.5, 8.0, None));
        sim.players[0].facing = (1, 0);

        for _ in 0..3 {
            sim.apply_input("p1", 0.0, 0.0, false);
            sim.step(0.5);
        }
        assert!(matches!(
            sim.tiles[sim.tile_idx(11, 8)],
            TileKind::Tree { hp: 3 }
        ));
        assert!(sim.ground_items.is_empty());
    }

    #[test]
    fn test_mine_rock_requires_pickaxe_and_drops_iron() {
        let mut sim = empty_sim();
        sim.phase = MatchPhase::Playing;
        for x in 0..5 {
            sim.set_tile(x, 8, TileKind::Track);
        }
        sim.set_tile(11, 8, TileKind::Rock { hp: 3 });
        sim.players
            .push(player("p1", 9.5, 8.0, Some(ItemKind::Pickaxe)));
        sim.players[0].facing = (1, 0);

        for _ in 0..3 {
            sim.apply_input("p1", 0.0, 0.0, false);
            sim.step(0.5);
        }
        assert_eq!(sim.tiles[sim.tile_idx(11, 8)], TileKind::Empty);
        assert!(sim
            .ground_items
            .iter()
            .any(|gi| gi.x == 11 && gi.y == 8 && gi.kind == ItemKind::Iron));
    }

    #[test]
    fn test_crafter_turns_wood_and_iron_into_rail() {
        let mut sim = empty_sim();
        sim.phase = MatchPhase::Playing;
        // Engine at (4,8), storage (3,8), crafter (2,8).
        sim.train.wood_stock = 1;
        sim.train.iron_stock = 1;
        sim.train.craft_progress = 1.4;
        sim.train.head_progress = 4.0;

        sim.step(0.2);
        assert_eq!(sim.train.rail_stock, 1);
        assert_eq!(sim.train.wood_stock, 0);
        assert_eq!(sim.train.iron_stock, 0);
    }

    #[test]
    fn test_place_rail_must_connect_to_track_head() {
        let mut sim = empty_sim();
        sim.phase = MatchPhase::Playing;
        // path ends at (4,8); track head is (4,8).
        for x in 0..5 {
            sim.set_tile(x, 8, TileKind::Track);
        }
        sim.players
            .push(player("p1", 4.0, 8.0, Some(ItemKind::Rail)));
        sim.players[0].facing = (1, 0); // facing (5,8)

        // (5,8) is empty and adjacent to track head (4,8) → placement allowed.
        sim.apply_input("p1", 0.0, 0.0, true);
        sim.step(0.05);
        assert!(sim.train.path.contains(&(5usize, 8)));
        assert!(sim.players[0].held.is_none());

        // Now try placing at (7,8) which is not adjacent to the new head (5,8).
        sim.players[0].x = 6.0;
        sim.players[0].facing = (1, 0); // facing (7,8)
        sim.apply_input("p1", 0.0, 0.0, true);
        sim.step(0.05);
        assert!(!sim.train.path.contains(&(7usize, 8)));
    }

    #[test]
    fn test_train_overheat_fire_and_bucket_extinguish() {
        let mut sim = empty_sim();
        sim.phase = MatchPhase::Playing;
        for x in 0..5 {
            sim.set_tile(x, 8, TileKind::Track);
        }
        sim.train.heat = 99.0;

        sim.step(1.0);
        assert!(sim.train.on_fire);

        // Once burning, the train runs faster on the next tick.
        sim.train.on_fire = true;
        sim.train.heat = 100.0;
        sim.step(0.05);
        assert!(sim.train.speed_tiles_per_sec > 0.45);

        // A player with a full bucket next to the engine puts the fire out.
        let engine = sim.train.head_tile().unwrap();
        sim.players.push(player(
            "p2",
            engine.0 as f32,
            engine.1 as f32,
            Some(ItemKind::BucketFull),
        ));
        sim.apply_input("p2", 0.0, 0.0, true);
        sim.step(0.05);
        assert!(!sim.train.on_fire);
        assert!(sim.train.heat < 1.0);
        assert!(matches!(sim.players[0].held, Some(ItemKind::BucketEmpty)));
    }

    #[test]
    fn test_train_derails_on_missing_track_and_wins_at_station() {
        // Derailed: path ends at (4,8); run past the end.
        let mut sim = empty_sim();
        sim.phase = MatchPhase::Playing;
        sim.train.head_progress = 4.5;
        sim.train.speed_tiles_per_sec = 1.0;
        sim.step(1.0);
        assert!(matches!(
            sim.phase,
            MatchPhase::Defeat { reason } if reason == "derailed"
        ));

        // Victory: extend path into the station.
        let mut sim2 = empty_sim();
        sim2.phase = MatchPhase::Playing;
        sim2.set_tile(45, 8, TileKind::Station);
        sim2.set_tile(46, 8, TileKind::Station);
        sim2.set_tile(47, 8, TileKind::Station);
        // Path laid all the way to the station.
        let path: Vec<(usize, usize)> = (0..=47).map(|x| (x, 8)).collect();
        let mut sim2 = RailRushSim::new(48, 16, sim2.tiles, TrainState::new(path));
        sim2.phase = MatchPhase::Playing;
        sim2.train.head_progress = 46.5;
        sim2.step(0.05);
        assert!(matches!(sim2.phase, MatchPhase::Victory { .. }));
    }
}
