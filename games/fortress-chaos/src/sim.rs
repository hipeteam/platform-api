//! Core server-authoritative simulation for Fortress Chaos.
//!
//! Runs at 20 Hz (`dt = 0.05`). All gameplay (movement, cannon, enemies,
//! projectiles, revive, waves, win/loss) is deterministic and computed here.

use crate::protocol::{
    CarryItem, EnemyEntity, EnemyKind, FortressSim, MatchPhase, PlayerInput, Projectile, Side,
};
use crate::waves::generate_spawn_queue;

const PLAYER_SPEED: f32 = 150.0;
const PLAYER_RADIUS: f32 = 14.0;
const CORE_X: f32 = 600.0;
const CORE_Y: f32 = 450.0;
const AMMO_DEPOT_X: f32 = 510.0;
const AMMO_DEPOT_Y: f32 = 450.0;
const WOOD_DEPOT_X: f32 = 690.0;
const WOOD_DEPOT_Y: f32 = 450.0;
const CANNON_MAX_AMMO: u8 = 3;
const CANNON_COOLDOWN: f32 = 0.7;
const PROJECTILE_SPEED: f32 = 650.0;
const PROJECTILE_SPLASH_RADIUS: f32 = 65.0;
const PROJECTILE_DAMAGE: i32 = 50;
const PROJECTILE_TTL: f32 = 3.0;
const REVIVE_RADIUS: f32 = 56.0;
const REVIVE_TIME: f32 = 2.5;
const WAVE_BREAK_TIME: f32 = 8.0;
const REPAIR_AMOUNT: i32 = 35;
const ENEMY_ATTACK_RANGE: f32 = 30.0;
const ENEMY_PLAYER_ATTACK_RANGE: f32 = 120.0;
const CORE_ATTACK_RANGE: f32 = 40.0;

const GOBLIN_HP: i32 = 30;
const GOBLIN_SPEED: f32 = 85.0;
const GOBLIN_WALL_DMG: f32 = 8.0;
const ORC_HP: i32 = 90;
const ORC_SPEED: f32 = 50.0;
const ORC_WALL_DMG: f32 = 18.0;
const SAPPER_HP: i32 = 45;
const SAPPER_SPEED: f32 = 75.0;
const SAPPER_SUICIDE_DMG: i32 = 40;

impl FortressSim {
    pub fn apply_input(&mut self, id: &str, input: PlayerInput) {
        self.inputs.insert(id.to_string(), input);
    }

    pub fn step(&mut self, dt: f32) {
        self.tick = self.tick.saturating_add(1);
        self.elapsed_secs += dt;

        if matches!(self.phase, MatchPhase::Playing) {
            self.apply_movements(dt);
            self.process_actions(dt);
            self.update_projectiles(dt);
            self.update_enemies(dt);
            self.update_waves(dt);
            self.check_win_loss();
        }
    }

    fn apply_movements(&mut self, dt: f32) {
        let step = PLAYER_SPEED * dt;
        let ids: Vec<String> = self.players.iter().map(|p| p.id.clone()).collect();
        for id in ids {
            let input = self.inputs.get(&id).copied().unwrap_or_default();
            let Some(player) = self.player_by_id(&id) else {
                continue;
            };
            if player.downed {
                continue;
            }
            let (dx, dy) = normalize(input.dx, input.dy);
            let nx = (player.x + dx * step).clamp(320.0, 880.0);
            let ny = (player.y + dy * step).clamp(220.0, 680.0);
            // Avoid overlapping the Core
            let cdx = nx - CORE_X;
            let cdy = ny - CORE_Y;
            if cdx * cdx + cdy * cdy > (PLAYER_RADIUS + 20.0) * (PLAYER_RADIUS + 20.0) {
                if let Some(p) = self.player_by_id_mut(&id) {
                    p.x = nx;
                    p.y = ny;
                }
            }
        }
    }

    fn process_actions(&mut self, dt: f32) {
        let ids: Vec<String> = self.players.iter().map(|p| p.id.clone()).collect();
        for id in &ids {
            let input = self.inputs.get(id).copied().unwrap_or_default();
            let (px, py, downed, carrying) = {
                let Some(player) = self.player_by_id(id) else {
                    continue;
                };
                (player.x, player.y, player.downed, player.carrying)
            };
            if downed {
                // Check if being revived by nearby teammate
                let mut being_revived = false;
                for other_id in &ids {
                    if other_id == id {
                        continue;
                    }
                    let other_input = self.inputs.get(other_id).copied().unwrap_or_default();
                    if !other_input.action_held {
                        continue;
                    }
                    let Some(other) = self.player_by_id(other_id) else {
                        continue;
                    };
                    if other.downed {
                        continue;
                    }
                    let dx = other.x - px;
                    let dy = other.y - py;
                    if dx * dx + dy * dy <= REVIVE_RADIUS * REVIVE_RADIUS {
                        being_revived = true;
                        break;
                    }
                }
                if being_revived {
                    if let Some(p) = self.player_by_id_mut(id) {
                        p.revive_progress += dt;
                        if p.revive_progress >= REVIVE_TIME {
                            p.downed = false;
                            p.hp = p.max_hp;
                            p.revive_progress = 0.0;
                        }
                    }
                } else {
                    if let Some(p) = self.player_by_id_mut(id) {
                        p.revive_progress = 0.0;
                    }
                }
                continue;
            }

            // Drop item
            if input.drop_pressed {
                if let Some(item) = carrying {
                    if let Some(p) = self.player_by_id_mut(id) {
                        p.carrying = None;
                    }
                    self.ground_items.push((next_item_id(), item, px, py));
                }
            }

            // Action pressed
            if input.action_pressed {
                self.handle_action(id, px, py, carrying);
            }

            // Consume action_pressed edge
            if let Some(inp) = self.inputs.get_mut(id) {
                inp.action_pressed = false;
                inp.drop_pressed = false;
            }
        }
    }

    fn handle_action(&mut self, id: &str, px: f32, py: f32, carrying: Option<CarryItem>) {
        match carrying {
            None => {
                // Try pickup ammo from depot
                if dist(px, py, AMMO_DEPOT_X, AMMO_DEPOT_Y) < 40.0 {
                    if let Some(p) = self.player_by_id_mut(id) {
                        p.carrying = Some(CarryItem::Ammo);
                    }
                    return;
                }
                // Try pickup wood from depot
                if dist(px, py, WOOD_DEPOT_X, WOOD_DEPOT_Y) < 40.0 {
                    if let Some(p) = self.player_by_id_mut(id) {
                        p.carrying = Some(CarryItem::WoodPlank);
                    }
                    return;
                }
                // Try fire cannon
                for i in 0..4 {
                    let cannon = &self.cannons[i];
                    if dist(px, py, cannon.x, cannon.y) < 45.0
                        && cannon.ammo > 0
                        && cannon.cooldown <= 0.0
                    {
                        self.fire_cannon(i as u8);
                        return;
                    }
                }
                // Try pickup ground item
                let ground_pos = self
                    .ground_items
                    .iter()
                    .position(|(_, _, gx, gy)| dist(px, py, *gx, *gy) < 30.0);
                if let Some(pos) = ground_pos {
                    let (_, item, _, _) = self.ground_items.remove(pos);
                    if let Some(p) = self.player_by_id_mut(id) {
                        p.carrying = Some(item);
                    }
                }
            }
            Some(CarryItem::Ammo) => {
                // Load cannon
                for i in 0..4 {
                    let cannon = &self.cannons[i];
                    if dist(px, py, cannon.x, cannon.y) < 45.0 && cannon.ammo < CANNON_MAX_AMMO {
                        if let Some(p) = self.player_by_id_mut(id) {
                            p.carrying = None;
                        }
                        self.cannons[i].ammo += 1;
                        return;
                    }
                }
            }
            Some(CarryItem::WoodPlank) => {
                // Repair wall
                for i in 0..4 {
                    let wall = &self.walls[i];
                    let (wx, wy) = wall_center(i);
                    if dist(px, py, wx, wy) < 60.0 && wall.hp < wall.max_hp {
                        if let Some(p) = self.player_by_id_mut(id) {
                            p.carrying = None;
                        }
                        let wall = &mut self.walls[i];
                        wall.hp = (wall.hp + REPAIR_AMOUNT).min(wall.max_hp);
                        return;
                    }
                }
            }
        }
    }

    fn fire_cannon(&mut self, side_idx: u8) {
        let cannon = &mut self.cannons[side_idx as usize];
        cannon.ammo -= 1;
        cannon.cooldown = CANNON_COOLDOWN;
        let side = cannon.side;
        let (base_angle, offset) = side_base_angle(side);
        let angle = base_angle + cannon.aim_offset_rad;
        let vx = angle.cos() * PROJECTILE_SPEED;
        let vy = angle.sin() * PROJECTILE_SPEED;
        let pid = next_projectile_id();
        self.projectiles.push(Projectile {
            id: pid,
            x: cannon.x,
            y: cannon.y,
            vx,
            vy,
            ttl: PROJECTILE_TTL,
        });
        let _ = offset;
    }

    fn update_projectiles(&mut self, dt: f32) {
        let mut i = 0;
        while i < self.projectiles.len() {
            let p = &mut self.projectiles[i];
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.ttl -= dt;
            if p.ttl <= 0.0 || p.x < 0.0 || p.x > 1200.0 || p.y < 0.0 || p.y > 900.0 {
                self.projectiles.remove(i);
                continue;
            }
            // Check collision with enemies
            let mut hit = false;
            for enemy in &self.enemies {
                if dist(p.x, p.y, enemy.x, enemy.y) < 20.0 {
                    hit = true;
                    break;
                }
            }
            if hit {
                // Splash damage
                let px = p.x;
                let py = p.y;
                for enemy in &mut self.enemies {
                    if dist(px, py, enemy.x, enemy.y) <= PROJECTILE_SPLASH_RADIUS {
                        enemy.hp -= PROJECTILE_DAMAGE;
                    }
                }
                self.projectiles.remove(i);
                continue;
            }
            i += 1;
        }
        // Remove dead enemies
        self.enemies.retain(|e| e.hp > 0);
    }

    fn update_enemies(&mut self, dt: f32) {
        let mut i = 0;
        while i < self.enemies.len() {
            let enemy = &mut self.enemies[i];
            let (speed, wall_dmg, hp) = enemy_stats(enemy.kind);
            let _ = hp;

            // Find target wall for this enemy's side
            let side_idx = enemy.side as usize;
            let wall_breached = self.walls[side_idx].hp <= 0;

            if !wall_breached {
                // Move toward wall and attack it
                let (wx, wy) = wall_center(side_idx);
                let d = dist(enemy.x, enemy.y, wx, wy);
                if d > ENEMY_ATTACK_RANGE {
                    let (dx, dy) = normalize(wx - enemy.x, wy - enemy.y);
                    enemy.x += dx * speed * dt;
                    enemy.y += dy * speed * dt;
                } else {
                    // Attack wall
                    if enemy.kind == EnemyKind::Sapper {
                        // Sapper suicides
                        self.walls[side_idx].hp -= SAPPER_SUICIDE_DMG;
                        self.enemies.remove(i);
                        continue;
                    } else {
                        enemy.attack_cooldown -= dt;
                        if enemy.attack_cooldown <= 0.0 {
                            self.walls[side_idx].hp -= wall_dmg as i32;
                            enemy.attack_cooldown = 1.0;
                        }
                    }
                }
            } else {
                // Wall breached - attack players or core
                let mut target: Option<(f32, f32, bool)> = None; // (x, y, is_core)
                let mut closest_dist = ENEMY_PLAYER_ATTACK_RANGE;
                for player in &self.players {
                    if player.downed {
                        continue;
                    }
                    let d = dist(enemy.x, enemy.y, player.x, player.y);
                    if d < closest_dist {
                        closest_dist = d;
                        target = Some((player.x, player.y, false));
                    }
                }
                if target.is_none() {
                    target = Some((CORE_X, CORE_Y, true));
                }
                let (tx, ty, is_core) = target.unwrap();
                let d = dist(enemy.x, enemy.y, tx, ty);
                let attack_range = if is_core { CORE_ATTACK_RANGE } else { 25.0 };
                if d > attack_range {
                    let (dx, dy) = normalize(tx - enemy.x, ty - enemy.y);
                    enemy.x += dx * speed * dt;
                    enemy.y += dy * speed * dt;
                } else {
                    enemy.attack_cooldown -= dt;
                    if enemy.attack_cooldown <= 0.0 {
                        if is_core {
                            self.core_hp -= wall_dmg as i32;
                        } else {
                            // Damage nearest player
                            for player in &mut self.players {
                                if player.downed {
                                    continue;
                                }
                                if dist(enemy.x, enemy.y, player.x, player.y) < 30.0 {
                                    player.hp -= wall_dmg as i32;
                                    if player.hp <= 0 {
                                        player.hp = 0;
                                        player.downed = true;
                                        player.revive_progress = 0.0;
                                    }
                                    break;
                                }
                            }
                        }
                        enemy.attack_cooldown = 1.0;
                    }
                }
            }
            i += 1;
        }
    }

    fn update_waves(&mut self, dt: f32) {
        // Spawn from queue
        let mut spawned = Vec::new();
        for (i, (delay, kind, side_idx)) in self.spawn_queue.iter().enumerate() {
            if *delay <= self.elapsed_secs {
                spawned.push(i);
                let side = side_index_to_side(*side_idx);
                let (sx, sy) = spawn_position(side);
                let (_, _, hp) = enemy_stats(*kind);
                self.enemies.push(EnemyEntity {
                    id: next_enemy_id(),
                    kind: *kind,
                    side,
                    x: sx,
                    y: sy,
                    hp,
                    attack_cooldown: 0.0,
                });
            }
        }
        for i in spawned.into_iter().rev() {
            self.spawn_queue.remove(i);
        }

        // Check wave clear
        if self.spawn_queue.is_empty() && self.enemies.is_empty() {
            if self.wave >= 5 {
                self.phase = MatchPhase::Victory {
                    elapsed_secs: self.elapsed_secs,
                };
            } else if self.wave_break_timer <= 0.0 {
                self.wave_break_timer = WAVE_BREAK_TIME;
            } else {
                self.wave_break_timer -= dt;
                if self.wave_break_timer <= 0.0 {
                    self.wave += 1;
                    self.spawn_queue = generate_spawn_queue(self.wave, self.players.len().max(1));
                    self.elapsed_secs = 0.0;
                }
            }
        }
    }

    fn check_win_loss(&mut self) {
        if self.core_hp <= 0 {
            self.phase = MatchPhase::Defeat {
                reason: "core_destroyed".to_string(),
            };
            return;
        }
        if self.players.iter().all(|p| p.downed) {
            self.phase = MatchPhase::Defeat {
                reason: "all_downed".to_string(),
            };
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

fn dist(x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    ((x2 - x1).powi(2) + (y2 - y1).powi(2)).sqrt()
}

fn wall_center(side_idx: usize) -> (f32, f32) {
    match side_idx {
        0 => (600.0, 200.0), // North
        1 => (600.0, 700.0), // South
        2 => (900.0, 450.0), // East
        3 => (300.0, 450.0), // West
        _ => (600.0, 450.0),
    }
}

fn side_base_angle(side: Side) -> (f32, f32) {
    match side {
        Side::North => (-std::f32::consts::FRAC_PI_2, 0.0),
        Side::South => (std::f32::consts::FRAC_PI_2, 0.0),
        Side::East => (0.0, 0.0),
        Side::West => (std::f32::consts::PI, 0.0),
    }
}

fn side_index_to_side(idx: usize) -> Side {
    match idx {
        0 => Side::North,
        1 => Side::South,
        2 => Side::East,
        _ => Side::West,
    }
}

fn spawn_position(side: Side) -> (f32, f32) {
    match side {
        Side::North => (600.0, 50.0),
        Side::South => (600.0, 850.0),
        Side::East => (1150.0, 450.0),
        Side::West => (50.0, 450.0),
    }
}

fn enemy_stats(kind: EnemyKind) -> (f32, f32, i32) {
    match kind {
        EnemyKind::Goblin => (GOBLIN_SPEED, GOBLIN_WALL_DMG, GOBLIN_HP),
        EnemyKind::Orc => (ORC_SPEED, ORC_WALL_DMG, ORC_HP),
        EnemyKind::Sapper => (SAPPER_SPEED, 0.0, SAPPER_HP),
    }
}

use std::sync::atomic::{AtomicU32, Ordering};
static NEXT_ENTITY_ID: AtomicU32 = AtomicU32::new(1);

fn next_enemy_id() -> u32 {
    NEXT_ENTITY_ID.fetch_add(1, Ordering::SeqCst)
}

fn next_projectile_id() -> u32 {
    NEXT_ENTITY_ID.fetch_add(1, Ordering::SeqCst)
}

fn next_item_id() -> u32 {
    NEXT_ENTITY_ID.fetch_add(1, Ordering::SeqCst)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::PlayerEntity;

    fn empty_sim() -> FortressSim {
        let mut sim = FortressSim::new();
        sim.phase = MatchPhase::Playing;
        sim
    }

    fn player(id: &str, x: f32, y: f32) -> PlayerEntity {
        PlayerEntity::new(id.to_string(), id.to_string(), 0, x, y)
    }

    #[test]
    fn test_load_and_fire_cannon_spawns_projectile_and_consumes_ammo() {
        let mut sim = empty_sim();
        sim.players.push(player("p1", 600.0, 250.0));
        // Load ammo into North cannon
        sim.cannons[0].ammo = 0;
        sim.players[0].carrying = Some(CarryItem::Ammo);
        sim.apply_input(
            "p1",
            PlayerInput {
                dx: 0.0,
                dy: 0.0,
                action_pressed: true,
                action_held: false,
                drop_pressed: false,
            },
        );
        sim.step(0.05);
        assert_eq!(sim.cannons[0].ammo, 1);
        assert!(sim.players[0].carrying.is_none());

        // Fire cannon
        sim.apply_input(
            "p1",
            PlayerInput {
                dx: 0.0,
                dy: 0.0,
                action_pressed: true,
                action_held: false,
                drop_pressed: false,
            },
        );
        sim.step(0.05);
        assert_eq!(sim.cannons[0].ammo, 0);
        assert_eq!(sim.projectiles.len(), 1);
    }

    #[test]
    fn test_projectile_splash_damages_enemies() {
        let mut sim = empty_sim();
        sim.cannons[0].ammo = 1;
        // Place enemies near where projectile will travel
        sim.enemies.push(EnemyEntity {
            id: 1,
            kind: EnemyKind::Goblin,
            side: Side::North,
            x: 600.0,
            y: 150.0,
            hp: 30,
            attack_cooldown: 0.0,
        });
        sim.enemies.push(EnemyEntity {
            id: 2,
            kind: EnemyKind::Goblin,
            side: Side::North,
            x: 620.0,
            y: 150.0,
            hp: 30,
            attack_cooldown: 0.0,
        });
        sim.players.push(player("p1", 600.0, 250.0));
        sim.apply_input(
            "p1",
            PlayerInput {
                dx: 0.0,
                dy: 0.0,
                action_pressed: true,
                action_held: false,
                drop_pressed: false,
            },
        );
        sim.step(0.05);
        // Advance projectile to hit enemies
        for _ in 0..10 {
            sim.step(0.05);
        }
        // Both enemies should have taken splash damage
        assert!(sim.enemies.iter().all(|e| e.hp < 30));
    }

    #[test]
    fn test_repair_wall_with_wood_plank_restores_hp() {
        let mut sim = empty_sim();
        sim.walls[0].hp = 50;
        sim.players.push(player("p1", 600.0, 220.0));
        sim.players[0].carrying = Some(CarryItem::WoodPlank);
        sim.apply_input(
            "p1",
            PlayerInput {
                dx: 0.0,
                dy: 0.0,
                action_pressed: true,
                action_held: false,
                drop_pressed: false,
            },
        );
        sim.step(0.05);
        assert_eq!(sim.walls[0].hp, 85);
        assert!(sim.players[0].carrying.is_none());
    }

    #[test]
    fn test_breached_wall_lets_enemies_attack_core() {
        let mut sim = empty_sim();
        sim.walls[0].hp = 0; // North wall breached
        let initial_core_hp = sim.core_hp;
        sim.enemies.push(EnemyEntity {
            id: 1,
            kind: EnemyKind::Orc,
            side: Side::North,
            x: 600.0,
            y: 300.0,
            hp: 90,
            attack_cooldown: 0.0,
        });
        // Add a player far from enemy path so all_downed doesn't trigger defeat
        sim.players.push(player("p1", 850.0, 650.0));
        // Advance time for enemy to reach and attack core
        for _ in 0..200 {
            sim.step(0.05);
        }
        assert!(sim.core_hp < initial_core_hp);
    }

    #[test]
    fn test_revive_downed_teammate_after_2_5_seconds() {
        let mut sim = empty_sim();
        sim.players.push(player("p1", 500.0, 450.0));
        sim.players.push(player("p2", 520.0, 450.0));
        sim.players[1].downed = true;
        sim.players[1].hp = 0;

        // p1 holds action near p2
        sim.apply_input(
            "p1",
            PlayerInput {
                dx: 0.0,
                dy: 0.0,
                action_pressed: false,
                action_held: true,
                drop_pressed: false,
            },
        );
        // Need 2.5s = 50 ticks at 0.05s
        for _ in 0..55 {
            sim.step(0.05);
        }
        assert!(!sim.players[1].downed);
        assert_eq!(sim.players[1].hp, sim.players[1].max_hp);
    }

    #[test]
    fn test_all_players_downed_triggers_defeat_and_wave5_clear_triggers_victory() {
        // All downed → defeat
        let mut sim = empty_sim();
        sim.players.push(player("p1", 500.0, 450.0));
        sim.players[0].downed = true;
        sim.players[0].hp = 0;
        sim.step(0.05);
        assert!(matches!(sim.phase, MatchPhase::Defeat { .. }));

        // Wave 5 clear → victory
        let mut sim2 = empty_sim();
        sim2.wave = 5;
        sim2.spawn_queue.clear();
        sim2.enemies.clear();
        sim2.players.push(player("p1", 500.0, 450.0));
        sim2.step(0.05);
        assert!(matches!(sim2.phase, MatchPhase::Victory { .. }));
    }
}
