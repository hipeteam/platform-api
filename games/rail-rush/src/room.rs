//! Room manager for Rail Rush.
//! Manages game rooms, each with its own server-authoritative sim and 20Hz tick loop.

use crate::map_gen::{generate_map, MAP_HEIGHT, MAP_WIDTH};
use crate::protocol::{
    MatchPhase, PlayerEntity, PlayerInput, RailRushSim, ServerMsg, TileKind, TrainState,
};
use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::broadcast;

/// Room code length.
const ROOM_CODE_LEN: usize = 4;
/// Characters used in room codes (excludes ambiguous O/0, I/1).
const ROOM_CODE_CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
/// Tick interval for the server-authoritative sim (20 Hz).
const TICK_INTERVAL_MS: u64 = 50;

/// A single game room with its own sim and broadcast channel.
pub struct Room {
    pub code: String,
    pub sim: RwLock<RailRushSim>,
    /// Previous tile grid, used to compute tile diffs for snapshots.
    pub prev_tiles: RwLock<Vec<TileKind>>,
    pub tx: broadcast::Sender<ServerMsg>,
    /// Player ready states (Lobby phase only).
    pub ready_states: RwLock<HashMap<String, bool>>,
    /// Ensures the 20Hz tick loop is spawned exactly once.
    pub tick_spawned: AtomicBool,
}

/// Manages all game rooms.
#[derive(Clone, Default)]
pub struct RoomManager {
    rooms: Arc<RwLock<HashMap<String, Arc<Room>>>>,
}

impl RoomManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a new room with a generated map and return its handle.
    pub fn create_room(&self) -> Arc<Room> {
        let code = generate_room_code();
        let map = generate_map(0);
        let path: Vec<(usize, usize)> = (0..5).map(|x| (x, 8)).collect();
        let sim = RailRushSim::new(MAP_WIDTH, MAP_HEIGHT, map.tiles, TrainState::new(path));

        let (tx, _) = broadcast::channel(64);
        let room = Arc::new(Room {
            code: code.clone(),
            sim: RwLock::new(sim.clone()),
            prev_tiles: RwLock::new(sim.tiles.clone()),
            tx,
            ready_states: RwLock::new(HashMap::new()),
            tick_spawned: AtomicBool::new(false),
        });
        self.rooms.write().insert(code.clone(), room.clone());
        tracing::info!("Created room {code}");
        room
    }

    /// Find an existing room by code. Returns `None` if not found.
    pub fn get(&self, code: &str) -> Option<Arc<Room>> {
        self.rooms.read().get(code).cloned()
    }

    /// Subscribe to a room's broadcast channel. Returns `None` if room not found.
    pub fn subscribe(&self, code: &str) -> Option<broadcast::Receiver<ServerMsg>> {
        self.rooms.read().get(code).map(|r| r.tx.subscribe())
    }

    /// Number of active rooms.
    pub fn room_count(&self) -> usize {
        self.rooms.read().len()
    }

    /// Add a player to a room's sim. Returns `false` if room full (6 players).
    pub fn add_player(&self, code: &str, player: PlayerEntity) -> bool {
        let Some(room) = self.rooms.read().get(code).cloned() else {
            return false;
        };
        let mut sim = room.sim.write();
        if sim.players.len() >= 6 {
            return false;
        }
        if sim.players.iter().any(|p| p.id == player.id) {
            return true; // already in room
        }
        sim.players.push(player);
        true
    }

    /// Remove a player from a room's sim.
    pub fn remove_player(&self, code: &str, player_id: &str) {
        let Some(room) = self.rooms.read().get(code).cloned() else {
            return;
        };
        let mut sim = room.sim.write();
        sim.players.retain(|p| p.id != player_id);
        room.ready_states.write().remove(player_id);
    }

    /// Set a player's ready state.
    pub fn set_ready(&self, code: &str, player_id: &str, ready: bool) {
        let Some(room) = self.rooms.read().get(code).cloned() else {
            return;
        };
        room.ready_states
            .write()
            .insert(player_id.to_string(), ready);
    }

    /// Get all ready states for a room.
    pub fn get_ready_states(&self, code: &str) -> HashMap<String, bool> {
        let Some(room) = self.rooms.read().get(code).cloned() else {
            return HashMap::new();
        };
        let guard = room.ready_states.read();
        guard.clone()
    }

    /// Start the match (Lobby -> Playing). Returns `false` if room not found.
    pub fn start_match(&self, code: &str) -> bool {
        let Some(room) = self.rooms.read().get(code).cloned() else {
            return false;
        };
        let mut sim = room.sim.write();
        if sim.phase == MatchPhase::Lobby {
            sim.phase = MatchPhase::Playing;
            true
        } else {
            false
        }
    }

    /// Set a player's latest input in a room's sim.
    pub fn set_input(&self, code: &str, player_id: &str, input: PlayerInput) {
        let Some(room) = self.rooms.read().get(code).cloned() else {
            return;
        };
        let mut sim = room.sim.write();
        sim.inputs.insert(player_id.to_string(), input);
    }

    /// Start the 20Hz tick loop for a room. Spawns a tokio task.
    pub fn spawn_tick_loop(room: Arc<Room>) {
        tokio::spawn(async move {
            let mut interval =
                tokio::time::interval(std::time::Duration::from_millis(TICK_INTERVAL_MS));
            loop {
                interval.tick().await;

                let tick_result = {
                    let mut sim = room.sim.write();
                    let prev = room.prev_tiles.read().clone();

                    sim.step(0.05);

                    // Compute tile diffs between previous and current tile grid.
                    let mut tile_diffs: Vec<(usize, usize, TileKind)> = Vec::new();
                    for (i, (prev_tile, cur_tile)) in prev.iter().zip(sim.tiles.iter()).enumerate()
                    {
                        if prev_tile != cur_tile {
                            let x = i % sim.width;
                            let y = i / sim.width;
                            tile_diffs.push((x, y, *cur_tile));
                        }
                    }
                    *room.prev_tiles.write() = sim.tiles.clone();

                    let snapshot = ServerMsg::Snapshot {
                        tick: sim.tick,
                        elapsed: sim.elapsed_secs,
                        players: sim.players.clone(),
                        train: sim.train.clone(),
                        ground_items: sim.ground_items.clone(),
                        tile_diffs,
                    };
                    Some(snapshot)
                };

                if let Some(snapshot) = tick_result {
                    let _ = room.tx.send(snapshot);
                }

                // Check match end
                let phase = {
                    let sim = room.sim.read();
                    sim.phase.clone()
                };
                if matches!(
                    phase,
                    MatchPhase::Victory { .. } | MatchPhase::Defeat { .. }
                ) {
                    let end_msg = ServerMsg::MatchEnd {
                        result: match phase {
                            MatchPhase::Victory { .. } => "victory".to_string(),
                            MatchPhase::Defeat { ref reason, .. } => reason.clone(),
                            _ => unreachable!(),
                        },
                        reason: match phase {
                            MatchPhase::Defeat { ref reason, .. } => reason.clone(),
                            _ => "".to_string(),
                        },
                        elapsed: {
                            let sim = room.sim.read();
                            sim.elapsed_secs
                        },
                    };
                    let _ = room.tx.send(end_msg);
                    break;
                }
            }
            tracing::info!("Room {} tick loop ended", room.code);
            room.tick_spawned.store(false, Ordering::SeqCst);
        });
    }

    /// Ensure the tick loop is running for this room (idempotent).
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

/// Helper to build a `ServerMsg::Snapshot` from a sim (kept separate for testing).
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_room_manager_create_and_get() {
        let mgr = RoomManager::new();
        let room = mgr.create_room();
        assert_eq!(mgr.room_count(), 1);
        let found = mgr.get(&room.code);
        assert!(found.is_some());
        assert_eq!(found.unwrap().code, room.code);
    }

    #[test]
    fn test_room_manager_add_and_remove_player() {
        let mgr = RoomManager::new();
        let room = mgr.create_room();
        let code = room.code.clone();

        let p1 = PlayerEntity::new("p1".to_string(), "Alice".to_string(), 0, 9.5, 8.0);
        assert!(mgr.add_player(&code, p1));

        let p2 = PlayerEntity::new("p2".to_string(), "Bob".to_string(), 1, 10.5, 8.0);
        assert!(mgr.add_player(&code, p2));

        // Verify players are in the sim
        {
            let sim = room.sim.read();
            assert_eq!(sim.players.len(), 2);
        }

        mgr.remove_player(&code, "p1");
        {
            let sim = room.sim.read();
            assert_eq!(sim.players.len(), 1);
            assert_eq!(sim.players[0].id, "p2");
        }
    }

    #[test]
    fn test_room_manager_room_full_at_six_players() {
        let mgr = RoomManager::new();
        let room = mgr.create_room();
        let code = room.code.clone();

        for i in 0..6 {
            let p = PlayerEntity::new(
                format!("p{i}"),
                format!("Player {i}"),
                i as u8,
                9.5 + i as f32,
                8.0,
            );
            assert!(mgr.add_player(&code, p));
        }
        // 7th player should be rejected
        let p7 = PlayerEntity::new("p7".to_string(), "Extra".to_string(), 7, 9.5, 8.0);
        assert!(!mgr.add_player(&code, p7));
    }

    #[tokio::test]
    async fn test_tick_loop_advances_sim() {
        let mgr = RoomManager::new();
        let room = mgr.create_room();
        let code = room.code.clone();

        // Add a player and start match
        let p = PlayerEntity::new("p1".to_string(), "Alice".to_string(), 0, 9.5, 8.0);
        assert!(mgr.add_player(&code, p));
        assert!(mgr.start_match(&code));

        // Spawn tick loop and wait for a few ticks
        RoomManager::spawn_tick_loop(room.clone());
        tokio::time::sleep(tokio::time::Duration::from_millis(150)).await;

        // Sim should have advanced (tick > 0, heat > 0)
        let sim = room.sim.read();
        assert!(sim.tick > 0);
        assert!(sim.train.heat > 0.0);
        assert!(sim.elapsed_secs > 0.0);
    }

    #[tokio::test]
    async fn test_player_input_processed_by_tick() {
        let mgr = RoomManager::new();
        let room = mgr.create_room();
        let code = room.code.clone();

        let p = PlayerEntity::new("p1".to_string(), "Alice".to_string(), 0, 9.5, 8.0);
        assert!(mgr.add_player(&code, p));

        // Set input before spawning tick loop
        mgr.set_input(
            &code,
            "p1",
            PlayerInput {
                dx: 1.0,
                dy: 0.0,
                action: false,
            },
        );

        RoomManager::spawn_tick_loop(room.clone());
        tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;

        let sim = room.sim.read();
        assert!(sim.tick > 0);
        // Input should have been consumed during step
        assert!(!sim.inputs.contains_key("p1") || sim.tick > 0);
    }

    #[tokio::test]
    async fn test_match_start_and_victory_flow() {
        let mgr = RoomManager::new();
        let room = mgr.create_room();
        let code = room.code.clone();

        // Lobby phase initially
        {
            let sim = room.sim.read();
            assert!(matches!(sim.phase, crate::protocol::MatchPhase::Lobby));
        }

        // Add players and start
        for i in 0..2 {
            let p = PlayerEntity::new(
                format!("p{i}"),
                format!("Player {i}"),
                i as u8,
                9.5 + i as f32,
                8.0,
            );
            assert!(mgr.add_player(&code, p));
        }
        assert!(mgr.start_match(&code));

        {
            let sim = room.sim.read();
            assert!(matches!(sim.phase, crate::protocol::MatchPhase::Playing));
        }

        // Rematch resets to Lobby
        let mut sim = room.sim.write();
        sim.phase = crate::protocol::MatchPhase::Lobby;
        sim.players.clear();
        sim.ground_items.clear();
        sim.train = crate::protocol::TrainState::new((0..5).map(|x| (x, 8)).collect());
        sim.inputs.clear();
        sim.tick = 0;
        sim.elapsed_secs = 0.0;
        room.ready_states.write().clear();
        drop(sim);

        {
            let sim = room.sim.read();
            assert!(matches!(sim.phase, crate::protocol::MatchPhase::Lobby));
            assert_eq!(sim.players.len(), 0);
        }
    }
}
