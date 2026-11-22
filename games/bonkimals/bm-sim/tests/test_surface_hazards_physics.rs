use bm_protocol::{BMInputFlags, BMMapId, ClientInput};
use bm_sim::{
    compute_inertial_velocity_with_surface, surface_profile_for_map_at, BMWorld,
    SurfacePhysicsProfile, Vector3, FIXED_TIMESTEP, MOVE_SPEED,
};
use uuid::Uuid;

#[test]
fn test_conveyor_surface_drifts_idle_player_along_belt() {
    let profile =
        surface_profile_for_map_at(BMMapId::BobaMilkTeaFactory, Vector3::new(0.0, 0.0, 0.0));
    assert!(
        profile.conveyor_vel.x > 1.0,
        "BobaMilkTeaFactory z=0 belt must have positive +X conveyor velocity, got {:?}",
        profile.conveyor_vel
    );

    let mut world = BMWorld::new(BMMapId::BobaMilkTeaFactory, 3, 120.0, 77);
    let pid = Uuid::from_u128(0x4001);
    let bystander = Uuid::from_u128(0x4002);
    world
        .add_player(
            pid,
            "Bo".into(),
            "bo".into(),
            true,
            Vector3::new(-3.8, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            bystander,
            "Miu".into(),
            "miu".into(),
            false,
            Vector3::new(-4.5, 1.0, -3.2),
        )
        .unwrap();

    // Let player settle onto the conveyor floor at z = 0.0.
    for _ in 0..35 {
        world.step(vec![]).unwrap();
    }
    assert!(
        world.is_player_grounded(pid).unwrap_or(false),
        "Idle player should be grounded on BobaMilkTeaFactory floor"
    );

    let start_x = world.snapshot().players[&pid].position[0];

    // Step 45 ticks with idle (empty) input while standing on z = 0.0 conveyor zone.
    for seq in 1..=45u32 {
        let idle = ClientInput::new(pid, seq, world.snapshot().tick + 1);
        world.step(vec![idle]).unwrap();
    }

    let end_x = world.snapshot().players[&pid].position[0];
    assert!(
        end_x - start_x > 0.45,
        "Idle grounded player on BobaMilkTeaFactory conveyor must drift in +X: start_x={:.3}, end_x={:.3}, delta={:.3}",
        start_x,
        end_x,
        end_x - start_x
    );
}

#[test]
fn test_sticky_slime_surface_reduces_top_speed_and_jump_height() {
    let slime_pos = Vector3::new(4.8, 0.0, 0.0);
    let slime_profile = surface_profile_for_map_at(BMMapId::SweetCanyon, slime_pos);
    let normal_profile = SurfacePhysicsProfile::default();

    assert!(
        slime_profile.speed_mult < 0.7,
        "SweetCanyon outer slime zone must reduce speed_mult < 0.7, got {}",
        slime_profile.speed_mult
    );
    assert!(
        slime_profile.jump_mult < 0.85,
        "SweetCanyon outer slime zone must reduce jump_mult < 0.85, got {}",
        slime_profile.jump_mult
    );

    // Run 60 ticks of acceleration on sticky slime vs normal surface.
    let desired = Vector3::new(MOVE_SPEED, 0.0, 0.0);
    let mut slime_vel = Vector3::zeros();
    let mut normal_vel = Vector3::zeros();
    for _ in 0..60 {
        slime_vel = compute_inertial_velocity_with_surface(
            slime_vel,
            desired,
            true,
            slime_profile,
            FIXED_TIMESTEP,
        );
        normal_vel = compute_inertial_velocity_with_surface(
            normal_vel,
            desired,
            true,
            normal_profile,
            FIXED_TIMESTEP,
        );
    }

    assert!(
        slime_vel.x <= MOVE_SPEED * slime_profile.speed_mult + 0.05,
        "Slime velocity must be capped by speed_mult: slime_vx={:.3}, cap={:.3}",
        slime_vel.x,
        MOVE_SPEED * slime_profile.speed_mult
    );
    assert!(
        slime_vel.x < normal_vel.x * 0.7,
        "Slime top speed ({:.3}) must be significantly lower than normal ({:.3})",
        slime_vel.x,
        normal_vel.x
    );

    // Verify in-world jump apex on sticky slime is lower than on normal inner floor.
    let mut normal_world = BMWorld::new(BMMapId::MarshmallowMaze, 3, 120.0, 55);
    let p_norm = Uuid::from_u128(0x5001);
    normal_world
        .add_player(
            p_norm,
            "Norm".into(),
            "bo".into(),
            true,
            Vector3::new(2.5, 1.0, 0.0),
        )
        .unwrap();
    for _ in 0..40 {
        normal_world.step(vec![]).unwrap();
    }
    assert!(normal_world.is_player_grounded(p_norm).unwrap_or(false));
    let norm_base_y = normal_world.snapshot().players[&p_norm].position[1];
    let mut norm_jump = ClientInput::new(p_norm, 1, normal_world.snapshot().tick + 1);
    norm_jump.flags = BMInputFlags::JUMP;
    normal_world.step(vec![norm_jump]).unwrap();
    let mut norm_peak_y = norm_base_y;
    for seq in 2..=35u32 {
        let idle = ClientInput::new(p_norm, seq, normal_world.snapshot().tick + 1);
        normal_world.step(vec![idle]).unwrap();
        norm_peak_y = norm_peak_y.max(normal_world.snapshot().players[&p_norm].position[1]);
    }

    let mut slime_world = BMWorld::new(BMMapId::MarshmallowMaze, 3, 120.0, 55);
    let p_slime = Uuid::from_u128(0x5002);
    slime_world
        .add_player(
            p_slime,
            "Slime".into(),
            "bo".into(),
            true,
            Vector3::new(5.0, 1.0, 0.0),
        )
        .unwrap();
    for _ in 0..40 {
        slime_world.step(vec![]).unwrap();
    }
    assert!(slime_world.is_player_grounded(p_slime).unwrap_or(false));
    let slime_base_y = slime_world.snapshot().players[&p_slime].position[1];
    let mut slime_jump = ClientInput::new(p_slime, 1, slime_world.snapshot().tick + 1);
    slime_jump.flags = BMInputFlags::JUMP;
    slime_world.step(vec![slime_jump]).unwrap();
    let mut slime_peak_y = slime_base_y;
    for seq in 2..=35u32 {
        let idle = ClientInput::new(p_slime, seq, slime_world.snapshot().tick + 1);
        slime_world.step(vec![idle]).unwrap();
        slime_peak_y = slime_peak_y.max(slime_world.snapshot().players[&p_slime].position[1]);
    }

    let norm_gain = norm_peak_y - norm_base_y;
    let slime_gain = slime_peak_y - slime_base_y;
    assert!(
        slime_gain < norm_gain * 0.88,
        "Jumping from sticky slime must have noticeably lower jump height: slime_gain={:.3}, norm_gain={:.3}",
        slime_gain,
        norm_gain
    );
}

#[test]
fn test_ice_surface_preserves_sliding_momentum() {
    let ice_profile = surface_profile_for_map_at(BMMapId::CottonPeaks, Vector3::zeros());
    let normal_profile = SurfacePhysicsProfile::default();

    assert!(
        ice_profile.friction < 0.1,
        "CottonPeaks ice surface must have low friction < 0.1, got {}",
        ice_profile.friction
    );

    // Measure stopping distance from full MOVE_SPEED when input is released.
    let mut ice_vel = Vector3::new(MOVE_SPEED, 0.0, 0.0);
    let mut normal_vel = Vector3::new(MOVE_SPEED, 0.0, 0.0);
    let mut ice_dist = 0.0f32;
    let mut normal_dist = 0.0f32;

    for _ in 0..90 {
        ice_vel = compute_inertial_velocity_with_surface(
            ice_vel,
            Vector3::zeros(),
            true,
            ice_profile,
            FIXED_TIMESTEP,
        );
        normal_vel = compute_inertial_velocity_with_surface(
            normal_vel,
            Vector3::zeros(),
            true,
            normal_profile,
            FIXED_TIMESTEP,
        );
        ice_dist += ice_vel.x * FIXED_TIMESTEP;
        normal_dist += normal_vel.x * FIXED_TIMESTEP;
    }

    assert!(
        ice_dist > normal_dist * 2.5,
        "Ice surface must slide significantly farther than normal floor: ice_dist={:.3}, normal_dist={:.3}",
        ice_dist,
        normal_dist
    );
}
