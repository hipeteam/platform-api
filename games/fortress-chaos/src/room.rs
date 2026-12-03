//! Room manager for Fortress Chaos.

use crate::protocol::{FortressSim, PlayerEntity, PlayerInput, ServerMsg};
use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::broadcast;

const ROOM_CODE_LEN: usize = 4;
const ROOM_CODE_CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const TICK_INTERVAL_MS: u64 = 50;

pub struct Room {
    pub code: String,
    pub sim: RwLock<FortressSim>,
    pub tx: broadcast::Sender<ServerMsg>,
    pub ready_states: RwLock<HashMap<String, bool>>,
    pub tick_spawned: AtomicBool,
}

#[derive(Clone, Default)]
pub struct RoomManager {
    rooms: Arc<RwLock<HashMap<String, Arc<Room>>>>,
}

impl RoomManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn create_room(&self) -> Arc<Room> {
        let code = generate_room_code();
        let sim = FortressSim::new();
        let (tx, _) = broadcast::channel(64);
        let room = Arc::new(Room {
            code: code.clone(),
            sim: RwLock::new(sim),
            tx,
            ready_states: RwLock::new(HashMap::new()),
            tick_spawned: AtomicBool::new(false),
        });
        self.rooms.write().insert(code.clone(), room.clone());
        room
    }

    pub fn get(&self, code: &str) -> Option<Arc<Room>> {
        self.rooms.read().get(code).cloned()
    }

    pub fn add_player(&self, code: &str, player: PlayerEntity) -> bool {
        let Some(room) = self.rooms.read().get(code).cloned() else {
            return false;
        };
        let mut sim = room.sim.write();
        if sim.players.len() >= 6 {
            return false;
        }
        if sim.players.iter().any(|p| p.id == player.id) {
            return true;
        }
        sim.players.push(player);
        true
    }

    pub fn remove_player(&self, code: &str, player_id: &str) {
        let Some(room) = self.rooms.read().get(code).cloned() else {
            return;
        };
        let mut sim = room.sim.write();
        sim.players.retain(|p| p.id != player_id);
        room.ready_states.write().remove(player_id);
    }

    pub fn set_input(&self, code: &str, player_id: &str, input: PlayerInput) {
        let Some(room) = self.rooms.read().get(code).cloned() else {
            return;
        };
        let mut sim = room.sim.write();
        sim.inputs.insert(player_id.to_string(), input);
    }

    pub fn ensure_tick_loop(&self, code: &str) {
        let Some(room) = self.rooms.read().get(code).cloned() else {
            return;
        };
        if room
            .tick_spawned
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            Self::spawn_tick_loop(room);
        }
    }

    fn spawn_tick_loop(room: Arc<Room>) {
        tokio::spawn(async move {
            let mut interval =
                tokio::time::interval(std::time::Duration::from_millis(TICK_INTERVAL_MS));
            loop {
                interval.tick().await;
                let snapshot = {
                    let mut sim = room.sim.write();
                    sim.step(0.05);
                    ServerMsg::Snapshot {
                        tick: sim.tick,
                        elapsed: sim.elapsed_secs,
                        core_hp: sim.core_hp,
                        core_max_hp: sim.core_max_hp,
                        wave: sim.wave,
                        wave_break_timer: sim.wave_break_timer,
                        walls: sim.walls.to_vec(),
                        cannons: sim.cannons.to_vec(),
                        players: sim.players.clone(),
                        enemies: sim.enemies.clone(),
                        projectiles: sim.projectiles.clone(),
                        ground_items: sim.ground_items.clone(),
                    }
                };
                let _ = room.tx.send(snapshot);
            }
        });
    }
}

fn generate_room_code() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    (0..ROOM_CODE_LEN)
        .map(|_| {
            let idx = rng.gen_range(0..ROOM_CODE_CHARS.len());
            ROOM_CODE_CHARS[idx] as char
        })
        .collect()
}
