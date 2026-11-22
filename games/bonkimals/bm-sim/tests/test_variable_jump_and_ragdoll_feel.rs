use bm_protocol::{BMInputFlags, BMMapId, BMPlayerState, ClientInput};
use bm_sim::{bone_idx, BMWorld, Vector3, VARIABLE_JUMP_HOLD_ACCEL};
use uuid::Uuid;

fn setup_grounded_world() -> (BMWorld, Uuid) {
    let mut world = BMWorld::new(BMMapId::VelvetValley, 3, 120.0, 42);
    let pid = Uuid::from_u128(0x1001);
    let bystander = Uuid::from_u128(0x1002);
    world
        .add_player(
            pid,
            "Bo".into(),
            "bo".into(),
            true,
            Vector3::new(0.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            bystander,
            "Miu".into(),
            "miu".into(),
            false,
            Vector3::new(-3.5, 1.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();
    for _ in 0..40 {
        world.step(vec![]).unwrap();
    }
    assert!(
        world.is_player_grounded(pid).unwrap_or(false),
        "player should be grounded after settling"
    );
    (world, pid)
}

#[test]
fn test_holding_jump_flag_reaches_higher_apex_than_single_tap_jump() {
    assert!(
        VARIABLE_JUMP_HOLD_ACCEL > 0.0,
        "VARIABLE_JUMP_HOLD_ACCEL must be positive"
    );

    // Tap jumper: sends JUMP for 1 tick, then releases immediately.
    let (mut tap_world, tap_id) = setup_grounded_world();
    let mut tap_max_y = tap_world.snapshot().players[&tap_id].position[1];
    let mut seq = 1u32;
    let mut tap_in = ClientInput::new(tap_id, seq, tap_world.snapshot().tick + 1);
    tap_in.flags = BMInputFlags::JUMP;
    tap_world.step(vec![tap_in]).unwrap();
    tap_max_y = tap_max_y.max(tap_world.snapshot().players[&tap_id].position[1]);

    for _ in 0..45 {
        seq += 1;
        let release = ClientInput::new(tap_id, seq, tap_world.snapshot().tick + 1);
        tap_world.step(vec![release]).unwrap();
        tap_max_y = tap_max_y.max(tap_world.snapshot().players[&tap_id].position[1]);
    }

    // Hold jumper: sends JUMP on takeoff + continuously for 10 ticks after takeoff.
    let (mut hold_world, hold_id) = setup_grounded_world();
    let mut hold_max_y = hold_world.snapshot().players[&hold_id].position[1];
    let mut hold_seq = 1u32;
    for _ in 0..11 {
        let mut hold_in = ClientInput::new(hold_id, hold_seq, hold_world.snapshot().tick + 1);
        hold_in.flags = BMInputFlags::JUMP;
        hold_world.step(vec![hold_in]).unwrap();
        hold_max_y = hold_max_y.max(hold_world.snapshot().players[&hold_id].position[1]);
        hold_seq += 1;
    }

    for _ in 0..45 {
        let release = ClientInput::new(hold_id, hold_seq, hold_world.snapshot().tick + 1);
        hold_world.step(vec![release]).unwrap();
        hold_max_y = hold_max_y.max(hold_world.snapshot().players[&hold_id].position[1]);
        hold_seq += 1;
    }

    assert!(
        hold_max_y >= tap_max_y * 1.18,
        "sustained JUMP hold must reach at least 18% higher peak Y apex: tap={:.3}, hold={:.3} (ratio={:.3})",
        tap_max_y,
        hold_max_y,
        hold_max_y / tap_max_y.max(0.001)
    );
}

#[test]
fn test_stunned_and_ko_states_enable_limb_self_collision_and_restore_on_recovery() {
    let mut world = BMWorld::new(BMMapId::VelvetValley, 3, 120.0, 99);
    let attacker_id = Uuid::from_u128(0x2001);
    let victim_id = Uuid::from_u128(0x2002);
    world
        .add_player(
            attacker_id,
            "Attacker".into(),
            "bo".into(),
            true,
            Vector3::new(-0.9, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            victim_id,
            "Victim".into(),
            "miu".into(),
            false,
            Vector3::new(0.4, 1.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    for _ in 0..35 {
        world.step(vec![]).unwrap();
    }

    // While Idle/active, self-collision should be OFF so limbs don't snag during PD motor movement.
    assert!(
        !world.is_player_self_collision_active(victim_id),
        "Idle player should start with self-collision disabled"
    );

    // Land a heavy charged punch so victim enters Ragdoll / Stunned / KO state.
    let mut seq = 1u32;
    for _ in 0..35 {
        let mut charge = ClientInput::new(attacker_id, seq, world.snapshot().tick + 1);
        charge.flags = BMInputFlags::SLAP | BMInputFlags::CHARGED_SLAP;
        charge.look_yaw = std::f32::consts::FRAC_PI_2;
        world.step(vec![charge]).unwrap();
        seq += 1;
    }
    let mut release = ClientInput::new(attacker_id, seq, world.snapshot().tick + 1);
    release.flags = BMInputFlags::NONE;
    release.look_yaw = std::f32::consts::FRAC_PI_2;
    world.step(vec![release]).unwrap();

    let victim_state = world.snapshot().players[&victim_id].state;
    assert!(
        matches!(
            victim_state,
            BMPlayerState::Stunned | BMPlayerState::Ragdoll | BMPlayerState::Tumbling
        ),
        "Victim should be knocked into a ragdoll/stunned state, got {:?}",
        victim_state
    );
    assert!(
        world.is_player_self_collision_active(victim_id),
        "Self-collision must automatically activate when player is stunned/ragdolled/KO"
    );

    // Step forward until recovery completes and victim returns to Idle/Running.
    for _ in 0..240 {
        world.step(vec![]).unwrap();
        let st = world.snapshot().players[&victim_id].state;
        if matches!(st, BMPlayerState::Idle | BMPlayerState::Running) {
            break;
        }
    }

    let recovered_state = world.snapshot().players[&victim_id].state;
    assert!(
        matches!(
            recovered_state,
            BMPlayerState::Idle | BMPlayerState::Running
        ),
        "Victim should recover to Idle/Running, got {:?}",
        recovered_state
    );
    assert!(
        !world.is_player_self_collision_active(victim_id),
        "Self-collision must automatically turn back OFF after recovery to Idle/Running"
    );
}

#[test]
fn test_heavy_punch_applies_head_flinch_impulse_along_hit_direction() {
    let mut world = BMWorld::new(BMMapId::VelvetValley, 3, 120.0, 123);
    let attacker_id = Uuid::from_u128(0x3001);
    let victim_id = Uuid::from_u128(0x3002);
    world
        .add_player(
            attacker_id,
            "Attacker".into(),
            "bo".into(),
            true,
            Vector3::new(-0.9, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            victim_id,
            "Victim".into(),
            "miu".into(),
            false,
            Vector3::new(0.4, 1.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    for _ in 0..35 {
        world.step(vec![]).unwrap();
    }

    // Charge and release heavy punch along +X toward victim.
    let mut seq = 1u32;
    for _ in 0..35 {
        let mut charge = ClientInput::new(attacker_id, seq, world.snapshot().tick + 1);
        charge.flags = BMInputFlags::SLAP | BMInputFlags::CHARGED_SLAP;
        charge.look_yaw = std::f32::consts::FRAC_PI_2;
        world.step(vec![charge]).unwrap();
        seq += 1;
    }

    let mut release = ClientInput::new(attacker_id, seq, world.snapshot().tick + 1);
    release.flags = BMInputFlags::NONE;
    release.look_yaw = std::f32::consts::FRAC_PI_2;
    world.step(vec![release]).unwrap();

    let (victim_head_linvel, victim_head_angvel) = world
        .player_bone_velocities(victim_id, bone_idx::HEAD)
        .expect("victim head bone velocities");
    let (_, attacker_spine_angvel) = world
        .player_bone_velocities(attacker_id, bone_idx::SPINE_02)
        .expect("attacker spine_02 bone velocities");

    assert!(
        victim_head_linvel.x > 1.5,
        "Victim head must receive directional flinch linear velocity along +X hit direction: {:?}",
        victim_head_linvel
    );
    assert!(
        victim_head_angvel.magnitude() > 0.5,
        "Victim head must receive whip-back flinch angular velocity: {:?}",
        victim_head_angvel
    );
    assert!(
        attacker_spine_angvel.y.abs() > 0.5,
        "Attacker spine_02 must receive torso twist angular velocity during punch swing: {:?}",
        attacker_spine_angvel
    );
}
