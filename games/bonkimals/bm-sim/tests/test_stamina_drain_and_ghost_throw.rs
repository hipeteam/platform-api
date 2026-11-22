use bm_protocol::{BMInputFlags, BMMapId, ClientInput};
use bm_sim::{BMWorld, LedgeGrabState, Vector3, WorldSnapshot};
use uuid::Uuid;

fn make_world(seed: u64) -> BMWorld {
    BMWorld::new(BMMapId::VelvetValley, 3, 90.0, seed)
}

#[test]
fn test_holding_grab_drains_stamina_and_auto_releases_at_zero() {
    let mut world = make_world(501);
    let grabber = Uuid::new_v4();
    let victim = Uuid::new_v4();
    world
        .add_player(
            grabber,
            "Grabber".into(),
            "bo".into(),
            true,
            Vector3::new(0.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            victim,
            "Victim".into(),
            "miu".into(),
            false,
            Vector3::new(0.55, 1.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    // Advance past 3s countdown into Scramble, then place grabber & victim adjacent
    for _ in 0..200 {
        world.step(vec![]).unwrap();
    }
    {
        let bytes = world.serialize_world().unwrap();
        let mut ws: WorldSnapshot = bincode::deserialize(&bytes).unwrap();
        let g_rig = ws.players[&grabber].rig.clone();
        let v_rig = ws.players[&victim].rig.clone();
        g_rig.translate_cohesively(
            &mut ws.rigid_body_set,
            Vector3::new(0.0, 1.0, 0.0),
            true,
            1.0,
        );
        v_rig.translate_cohesively(
            &mut ws.rigid_body_set,
            Vector3::new(0.65, 1.0, 0.0),
            true,
            1.0,
        );
        world = BMWorld::restore_world(&bincode::serialize(&ws).unwrap()).unwrap();
    }

    // Grab victim with left hand
    let mut grab_in = ClientInput::new(grabber, 1, 201);
    grab_in.flags = BMInputFlags::GRAB_LEFT;
    grab_in.look_yaw = std::f32::consts::FRAC_PI_2;
    world.step(vec![grab_in]).unwrap();

    // Verify grab latched
    let snap_after_latch = world.snapshot();
    assert!(
        snap_after_latch.players[&grabber].grab_left_active,
        "Grabber must latch onto nearby victim"
    );

    // Lower grabber stamina via snapshot restore to test exhaustion auto-release cleanly
    let bytes = world.serialize_world().unwrap();
    let mut ws: WorldSnapshot = bincode::deserialize(&bytes).unwrap();
    ws.players.get_mut(&grabber).unwrap().stamina = 4.0;
    let mut world = BMWorld::restore_world(&bincode::serialize(&ws).unwrap()).unwrap();

    // Hold grab for 0.5s (30 ticks) -> 14/s drain depletes 4.0 stamina to 0 and releases grab
    for seq in 2..=32 {
        let mut hold = ClientInput::new(grabber, seq, 25 + seq);
        hold.flags = BMInputFlags::GRAB_LEFT;
        hold.look_yaw = std::f32::consts::FRAC_PI_2;
        world.step(vec![hold]).unwrap();
    }

    let snap_end = world.snapshot();
    assert!(
        snap_end.players[&grabber].stamina <= 0.1,
        "Holding grab must drain stamina to 0, got {}",
        snap_end.players[&grabber].stamina
    );
    assert!(
        !snap_end.players[&grabber].grab_left_active,
        "Grab must automatically release when stamina hits 0"
    );
}

#[test]
fn test_ledge_hanging_drains_stamina_and_drops_to_fall_at_zero() {
    let mut world = make_world(502);
    let pid = Uuid::new_v4();
    let other = Uuid::new_v4();
    world
        .add_player(
            pid,
            "Climber".into(),
            "bo".into(),
            true,
            Vector3::new(0.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            other,
            "Other".into(),
            "miu".into(),
            false,
            Vector3::new(3.0, 1.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    // Put player in LedgeGrabState::Hang with low stamina (2.0)
    let bytes = world.serialize_world().unwrap();
    let mut ws: WorldSnapshot = bincode::deserialize(&bytes).unwrap();
    {
        let p = ws.players.get_mut(&pid).unwrap();
        p.ledge_grab_state = LedgeGrabState::Hang;
        p.ledge_hang_timer = 0.0;
        p.wants_climb = false;
        p.stamina = 2.0;
    }
    let mut world = BMWorld::restore_world(&bincode::serialize(&ws).unwrap()).unwrap();

    // Step 10 ticks (~0.167s): 20.0/s * 0.167s = 3.33 drain > 2.0 stamina -> drops from ledge
    for _ in 0..10 {
        world.step(vec![]).unwrap();
    }

    let final_ledge = world.player_ledge_state(pid).unwrap();
    assert_eq!(
        final_ledge,
        LedgeGrabState::None,
        "Hanging with 0 stamina must transition through Fall to None (dropped)"
    );
}

#[test]
fn test_ghost_haunt_launches_parabolic_throwable_toward_arena() {
    let mut world = make_world(503);
    let ghost_pid = Uuid::new_v4();
    let survivor = Uuid::new_v4();
    let survivor2 = Uuid::new_v4();
    world
        .add_player(
            ghost_pid,
            "Ghosty".into(),
            "bo".into(),
            true,
            Vector3::new(8.0, -15.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            survivor,
            "Survivor".into(),
            "miu".into(),
            false,
            Vector3::new(0.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            survivor2,
            "Survivor2".into(),
            "mochi".into(),
            false,
            Vector3::new(2.0, 1.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();
    world.step(vec![]).unwrap();

    // Trigger ghost haunt
    let mut haunt_in = ClientInput::new(ghost_pid, 1, 2);
    haunt_in.flags = BMInputFlags::HAUNT;
    world.step(vec![haunt_in]).unwrap();

    let snap_after = world.snapshot();
    let banana = snap_after
        .ground_items
        .iter()
        .find(|it| it.item_type == "banana")
        .expect("Ghost haunt should spawn a parabolic banana throwable");
    let start_pos = banana.position;

    // Step 10 more ticks and confirm the banana travels inward along a parabolic arc (moves significantly)
    for _ in 0..10 {
        world.step(vec![]).unwrap();
    }
    let snap_later = world.snapshot();
    let banana_later = snap_later
        .ground_items
        .iter()
        .find(|it| it.id == banana.id)
        .expect("Banana should still exist in flight");

    let horiz_travel = ((banana_later.position[0] - start_pos[0]).powi(2)
        + (banana_later.position[2] - start_pos[2]).powi(2))
    .sqrt();
    assert!(
        horiz_travel > 0.5,
        "Ghost banana must launch along a parabolic arc toward the arena (horiz_travel={horiz_travel})"
    );
}
