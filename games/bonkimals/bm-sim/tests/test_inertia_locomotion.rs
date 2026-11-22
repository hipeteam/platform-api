use bm_protocol::{BMInputFlags, BMMapId, ClientInput};
use bm_sim::{compute_inertial_velocity, BMWorld, Vector3, FIXED_TIMESTEP, MOVE_SPEED};
use uuid::Uuid;

#[test]
fn test_acceleration_ramps_smoothly_instead_of_instant_teleport() {
    let cur = Vector3::zeros();
    let desired = Vector3::new(MOVE_SPEED, 0.0, 0.0);
    let next = compute_inertial_velocity(cur, desired, true, 0.6, FIXED_TIMESTEP);
    assert!(next.x > 0.1, "must accelerate forward");
    assert!(
        next.x < MOVE_SPEED * 0.5,
        "must not snap to full speed in 1 tick: {}",
        next.x
    );
}

#[test]
fn test_braking_preserves_momentum_and_slides_on_ice() {
    let cur = Vector3::new(MOVE_SPEED, 0.0, 0.0);
    let desired = Vector3::zeros();
    let normal_stop = compute_inertial_velocity(cur, desired, true, 0.6, FIXED_TIMESTEP);
    let ice_stop = compute_inertial_velocity(cur, desired, true, 0.02, FIXED_TIMESTEP);
    assert!(normal_stop.x > 0.0 && normal_stop.x < cur.x);
    assert!(
        ice_stop.x > normal_stop.x,
        "ice must retain more momentum than normal floor"
    );
}

#[test]
fn test_air_control_does_not_cancel_high_knockback_in_one_tick() {
    let cur = Vector3::new(12.0, 3.0, 0.0);
    let desired = Vector3::new(-MOVE_SPEED, 0.0, 0.0);
    let next = compute_inertial_velocity(cur, desired, false, 0.6, FIXED_TIMESTEP);
    assert!(
        next.x > 10.0,
        "airborne knockback must not be instantly reversed: {}",
        next.x
    );
    assert!(
        (next.y - 3.0).abs() < 1e-4,
        "vertical velocity must be untouched"
    );
}

#[test]
fn test_world_running_builds_speed_over_multiple_ticks() {
    let mut world = BMWorld::new(BMMapId::BouncyArena, 3, 60.0, 42);
    let pid = Uuid::new_v4();
    let pid2 = Uuid::new_v4();
    world
        .add_player(
            pid,
            "Bo".into(),
            "bo".into(),
            true,
            Vector3::new(0.0, 1.2, 0.0),
        )
        .unwrap();
    world
        .add_player(
            pid2,
            "Miu".into(),
            "miu".into(),
            false,
            Vector3::new(-3.0, 1.2, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();
    // Settle onto ground
    for _ in 0..30 {
        world.step(vec![]).unwrap();
    }

    let mut inp = ClientInput::new(pid, 1, 31);
    inp.move_x = 1.0;
    inp.flags = BMInputFlags::MOVE_RIGHT;
    world.step(vec![inp]).unwrap();
    let vx_tick1 = world.snapshot().players[&pid].linear_velocity[0];

    for seq in 2..=20 {
        let mut i = ClientInput::new(pid, seq, 30 + seq);
        i.move_x = 1.0;
        i.flags = BMInputFlags::MOVE_RIGHT;
        world.step(vec![i]).unwrap();
    }
    let vx_tick20 = world.snapshot().players[&pid].linear_velocity[0];
    assert!(
        vx_tick1 < MOVE_SPEED * 0.6,
        "tick 1 should still be accelerating (vx_tick1={})",
        vx_tick1
    );
    assert!(
        vx_tick20 > vx_tick1 + 1.5,
        "speed must build up smoothly across ticks (vx_tick1={}, vx_tick20={})",
        vx_tick1,
        vx_tick20
    );
}
