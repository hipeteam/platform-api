//! 30 Hz broadcast payload tests (`bm-realtime/src/server.rs::tick_simulation`).
//!
//! The realtime loop broadcasts `RoomSnapshot` payloads at 30 Hz by calling
//! `RoomSimulation::get_snapshot` (env `BONKIMALS_BROADCAST_HZ`, default 30,
//! clamped 20..=60). Every `PlayerSnapshot` in that payload must carry the
//! player's latest `look_yaw` so remote clients can orient the avatar. These
//! tests drive the exact same `RoomManager` -> `RoomSimulation` path the
//! broadcast loop uses and pin down that contract.

use bm_protocol::{BMPhase, ClientInput, PlayerSnapshot};
use bm_realtime::{RoomManager, RoomManagerConfig};
use uuid::Uuid;

fn start_two_player_match() -> (RoomManager, String, Uuid, Uuid) {
    let mgr = RoomManager::new(RoomManagerConfig::default());
    let host = Uuid::new_v4();
    let guest = Uuid::new_v4();

    let (code, _) = mgr
        .create_room(host, "Host".into(), "bo".into(), None, false)
        .unwrap();
    mgr.join_room(&code, guest, "Guest".into(), "miu".into(), None, false)
        .unwrap();
    mgr.set_ready(host, true).unwrap();
    mgr.set_ready(guest, true).unwrap();
    mgr.start_game(host).unwrap();

    (mgr, code, host, guest)
}

fn player_in(snapshot: &bm_protocol::RoomSnapshot, id: Uuid) -> PlayerSnapshot {
    snapshot
        .players
        .iter()
        .find(|p| p.id == id)
        .unwrap_or_else(|| panic!("player {id} missing from snapshot"))
        .clone()
}

#[test]
fn broadcast_snapshot_carries_look_yaw() {
    let (mgr, code, host, guest) = start_two_player_match();

    {
        let room = mgr.get_room(&code).unwrap();
        let mut room = room.write();
        let sim = room
            .simulation
            .as_mut()
            .expect("start_game must attach a simulation");

        let mut input = ClientInput::new(host, 0, 0);
        input.look_yaw = 1.234;
        sim.queue_input(input);

        // One tick is exactly what the 60 Hz sim loop does before every 30 Hz
        // broadcast; get_snapshot is the broadcast payload builder.
        sim.tick().unwrap();
        let snapshot = sim.get_snapshot(&code);

        assert_eq!(snapshot.phase, BMPhase::Countdown);
        let host_snap = player_in(&snapshot, host);
        assert!(
            (host_snap.look_yaw - 1.234).abs() < 1e-4,
            "broadcast snapshot must echo the client look_yaw (got {})",
            host_snap.look_yaw
        );

        // The guest never sent input: its yaw stays at the default.
        let guest_snap = player_in(&snapshot, guest);
        assert!(guest_snap.look_yaw.abs() < 1e-4);
    }

    // Multiple ticks must keep the last known yaw (idle clients keep facing
    // their last direction across broadcasts).
    {
        let room = mgr.get_room(&code).unwrap();
        let mut room = room.write();
        let sim = room.simulation.as_mut().unwrap();
        for _ in 0..5 {
            sim.tick().unwrap();
        }
        let snapshot = sim.get_snapshot(&code);
        assert!((player_in(&snapshot, host).look_yaw - 1.234).abs() < 1e-4);
    }
}

#[test]
fn serialized_broadcast_json_exposes_look_yaw() {
    let (mgr, code, host, _guest) = start_two_player_match();

    let snapshot = {
        let room = mgr.get_room(&code).unwrap();
        let mut room = room.write();
        let sim = room.simulation.as_mut().unwrap();
        let mut input = ClientInput::new(host, 0, 0);
        input.look_yaw = -2.5;
        sim.queue_input(input);
        sim.tick().unwrap();
        sim.get_snapshot(&code)
    };

    // The WS broadcast serializes the snapshot with serde_json; look_yaw must
    // survive the round-trip that every client actually receives.
    let json = serde_json::to_value(&snapshot).unwrap();
    let players = json["players"].as_array().unwrap();
    let host_json = players
        .iter()
        .find(|p| p["id"] == host.to_string())
        .expect("host must appear in serialized players");
    let yaw = host_json["look_yaw"]
        .as_f64()
        .expect("look_yaw must be serialized on the wire");
    assert!(
        (yaw + 2.5).abs() < 1e-3,
        "serialized look_yaw mismatch (got {yaw})"
    );
}
