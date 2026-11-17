use bm_realtime::{RoomManager, RoomManagerConfig, RoomState};
use uuid::Uuid;

#[test]
fn test_create_room_duplicate_player_fails() {
    let mgr = RoomManager::new(RoomManagerConfig::default());
    let p = Uuid::new_v4();
    mgr.create_room(p, "Alice".into(), "bo".into(), None, false)
        .unwrap();
    let result = mgr.create_room(p, "Alice2".into(), "miu".into(), None, false);
    assert!(result.is_err(), "player already in room should fail");
}

#[test]
fn test_room_join_leave_flow() {
    let mgr = RoomManager::new(RoomManagerConfig::default());
    let host = Uuid::new_v4();
    let (code, _) = mgr
        .create_room(host, "Alice".into(), "bo".into(), None, false)
        .unwrap();
    let p2 = Uuid::new_v4();
    mgr.join_room(&code, p2, "Bob".into(), "miu".into(), None, false)
        .unwrap();
    let code_left = mgr.leave_room(p2).unwrap();
    assert_eq!(code_left, code);
}

#[test]
fn test_host_migration_on_leave() {
    let config = RoomManagerConfig {
        host_migration_grace_seconds: 0,
        ..Default::default()
    };
    let mgr = RoomManager::new(config);
    let host = Uuid::new_v4();
    let guest = Uuid::new_v4();
    let (code, _) = mgr
        .create_room(host, "Host".into(), "bo".into(), None, false)
        .unwrap();
    mgr.join_room(&code, guest, "Guest".into(), "miu".into(), None, false)
        .unwrap();

    mgr.leave_room(host).unwrap();
    mgr.try_migrate_host(&code).unwrap();

    {
        let room = mgr.get_room(&code).unwrap();
        let room = room.read();
        assert_eq!(room.host_id, Some(guest), "guest should be new host");
        assert_eq!(room.state, RoomState::Waiting);
    }
}

#[test]
fn test_rematch_requires_finished_and_host() {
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

    // Not finished yet -> rematch rejected.
    assert!(
        mgr.rematch(host).is_err(),
        "rematch before the match is finished should fail"
    );

    // Force the room into the Finished state (as the tick loop would).
    {
        let room = mgr.get_room(&code).unwrap();
        room.write().state = RoomState::Finished;
    }

    // Only the host may rematch.
    assert!(
        mgr.rematch(guest).is_err(),
        "non-host rematch should be rejected"
    );

    // Host rematch succeeds and re-enters Countdown.
    mgr.rematch(host).unwrap();
    let room = mgr.get_room(&code).unwrap();
    let room = room.read();
    assert_eq!(
        room.state,
        RoomState::Countdown,
        "rematch should re-enter countdown"
    );
}
