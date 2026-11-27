use bm_protocol::{BMGameMode, BMInputFlags, BMMapId, BMPlayerState, ClientInput};
use bm_sim::modes::MutatorConfig;
use bm_sim::weapons::{
    compute_projectile_velocity, projectile_arc_for_item, resolve_weapon_attack,
    sample_projectile_arc, weapon_moveset,
};
use bm_sim::{BMWorld, Vector3};
use uuid::Uuid;

fn make_input(player_id: Uuid, sequence: u32, flags: BMInputFlags) -> ClientInput {
    ClientInput {
        player_id,
        sequence,
        tick: sequence,
        move_x: 0.0,
        move_z: 0.0,
        look_yaw: 0.0,
        look_pitch: 0.0,
        flags,
        timestamp_ms: sequence as u64 * 16,
    }
}

#[test]
fn weapon_movesets_json_loads_and_resolves_combo_and_heavy() {
    let hammer =
        weapon_moveset("toy_hammer").expect("toy_hammer should exist in weapon_movesets.json");
    assert_eq!(hammer.display_name, "Toy Hammer");
    assert!(hammer.stats.range >= 2.0);
    assert_eq!(hammer.light_combo.len(), 3);

    let light1 = resolve_weapon_attack("toy_hammer", 0, false).expect("light combo step 0");
    let light3 = resolve_weapon_attack("toy_hammer", 2, false).expect("light combo step 2");
    let heavy = resolve_weapon_attack("toy_hammer", 0, true).expect("heavy attack");

    assert!(light3.damage_mult > light1.damage_mult);
    assert!(heavy.damage_mult > light1.damage_mult);
    assert!(heavy.stamina_cost > light1.stamina_cost);
    assert!(weapon_moveset("nonexistent_weapon_xyz").is_none());
}

#[test]
fn friendly_fire_mutator_controls_teammate_hits() {
    let mut world = BMWorld::new_with_mode(
        BMGameMode::GummyCandyRush,
        BMMapId::GummySpringBox,
        3,
        90.0,
        42,
        true,
    );
    let p1 = Uuid::new_v4();
    let p2 = Uuid::new_v4();
    world
        .add_player(
            p1,
            "Red1".into(),
            "bo".into(),
            false,
            Vector3::new(-2.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "Red2".into(),
            "miu".into(),
            false,
            Vector3::new(-2.0, 1.0, 1.1),
        )
        .unwrap();
    world.set_player_team(p1, Some(0)).unwrap();
    world.set_player_team(p2, Some(0)).unwrap();
    world.start_match().unwrap();
    world
        .teleport_player(p1, Vector3::new(-2.0, 1.0, 0.0))
        .unwrap();
    world
        .teleport_player(p2, Vector3::new(-2.0, 1.0, 1.1))
        .unwrap();

    // Default: friendly_fire = false -> teammate should NOT gain dizzy
    assert!(!world.mutators().friendly_fire);
    world
        .step(vec![make_input(p1, 1, BMInputFlags::LIGHT_ATTACK)])
        .unwrap();
    let snap_no_ff = world.snapshot();
    let p2_dizzy_no_ff = snap_no_ff.players.get(&p2).map(|p| p.dizzy).unwrap_or(0.0);
    assert_eq!(
        p2_dizzy_no_ff, 0.0,
        "teammate should not take dizzy when friendly_fire is false"
    );

    // Advance past slap cooldown
    for _ in 0..35 {
        world.step(vec![]).unwrap();
    }

    // Enable friendly_fire = true -> teammate SHOULD gain dizzy
    world.set_mutators(MutatorConfig {
        friendly_fire: true,
        ..Default::default()
    });
    world
        .teleport_player(p1, Vector3::new(-2.0, 1.0, 0.0))
        .unwrap();
    world
        .teleport_player(p2, Vector3::new(-2.0, 1.0, 1.1))
        .unwrap();
    world
        .step(vec![make_input(p1, 2, BMInputFlags::LIGHT_ATTACK)])
        .unwrap();
    let snap_ff = world.snapshot();
    let p2_dizzy_ff = snap_ff.players.get(&p2).map(|p| p.dizzy).unwrap_or(0.0);
    assert!(
        p2_dizzy_ff > 0.0,
        "teammate should take dizzy when friendly_fire is true"
    );
}

#[test]
fn one_hit_ko_and_insta_kill_mutators_affect_combat() {
    // Test one_hit_ko
    let mut world = BMWorld::new_with_mode(
        BMGameMode::PlushieKnockout,
        BMMapId::GummySpringBox,
        3,
        90.0,
        7,
        false,
    );
    world.set_mutators(MutatorConfig {
        one_hit_ko: true,
        ..Default::default()
    });
    let p1 = Uuid::new_v4();
    let p2 = Uuid::new_v4();
    world
        .add_player(
            p1,
            "Attacker".into(),
            "bo".into(),
            false,
            Vector3::new(0.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "Victim".into(),
            "miu".into(),
            false,
            Vector3::new(0.0, 1.0, 1.1),
        )
        .unwrap();
    world.start_match().unwrap();
    world
        .teleport_player(p1, Vector3::new(0.0, 1.0, 0.0))
        .unwrap();
    world
        .teleport_player(p2, Vector3::new(0.0, 1.0, 1.1))
        .unwrap();

    world
        .step(vec![make_input(p1, 1, BMInputFlags::LIGHT_ATTACK)])
        .unwrap();
    let snap = world.snapshot();
    let victim = snap.players.get(&p2).unwrap();
    assert!(
        victim.ko_remaining > 0.0 || victim.dizzy >= 100.0,
        "one_hit_ko should immediately KO victim on hit (state={:?}, dizzy={}, ko={})",
        victim.state,
        victim.dizzy,
        victim.ko_remaining
    );

    // Test insta_kill
    let mut world2 = BMWorld::new_with_mode(
        BMGameMode::PlushieKnockout,
        BMMapId::GummySpringBox,
        3,
        90.0,
        8,
        false,
    );
    world2.set_mutators(MutatorConfig {
        insta_kill: true,
        ..Default::default()
    });
    let a1 = Uuid::new_v4();
    let a2 = Uuid::new_v4();
    world2
        .add_player(
            a1,
            "Attacker".into(),
            "bo".into(),
            false,
            Vector3::new(0.0, 1.0, 0.0),
        )
        .unwrap();
    world2
        .add_player(
            a2,
            "Victim".into(),
            "miu".into(),
            false,
            Vector3::new(0.0, 1.0, 1.1),
        )
        .unwrap();
    world2.start_match().unwrap();
    world2
        .teleport_player(a1, Vector3::new(0.0, 1.0, 0.0))
        .unwrap();
    world2
        .teleport_player(a2, Vector3::new(0.0, 1.0, 1.1))
        .unwrap();
    world2
        .step(vec![make_input(a1, 1, BMInputFlags::LIGHT_ATTACK)])
        .unwrap();
    let snap2 = world2.snapshot();
    let victim2 = snap2.players.get(&a2).unwrap();
    assert_eq!(
        victim2.state,
        BMPlayerState::Eliminated,
        "insta_kill should immediately eliminate victim"
    );
}

#[test]
fn low_gravity_and_no_weapons_mutators_affect_world() {
    let mut world = BMWorld::new_with_mode(
        BMGameMode::PlushieKnockout,
        BMMapId::GummySpringBox,
        3,
        90.0,
        99,
        false,
    );
    let p1 = Uuid::new_v4();
    let p2 = Uuid::new_v4();
    world
        .add_player(
            p1,
            "P1".into(),
            "bo".into(),
            false,
            Vector3::new(-2.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "P2".into(),
            "miu".into(),
            false,
            Vector3::new(2.0, 1.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();
    world.set_mutators(MutatorConfig {
        no_weapons: true,
        low_gravity: true,
        ..Default::default()
    });
    assert!(world.mutators().no_weapons);
    assert!(world.mutators().low_gravity);

    // Step 15 seconds (900 ticks): no weapons should spawn
    for _ in 0..900 {
        world.step(vec![]).unwrap();
    }
    let snap = world.snapshot();
    assert!(
        snap.ground_items.is_empty(),
        "no_weapons mutator should prevent ground items from spawning"
    );
}

#[test]
fn projectile_arc_follows_ballistic_parabola() {
    let spec = projectile_arc_for_item("toy_hammer");
    let vel = compute_projectile_velocity(Vector3::new(0.0, 0.0, 1.0), spec);
    assert!(vel.z > 5.0, "forward velocity should be positive");
    assert!(vel.y > 2.0, "lofted weapon should have upward velocity");

    let origin = Vector3::new(0.0, 1.0, 0.0);
    let pts = sample_projectile_arc(origin, vel, spec.gravity, 20, 0.05);
    assert_eq!(pts.len(), 20);
    assert!((pts[0] - origin).magnitude() < 1e-5);
    // Mid-arc should rise above origin, then fall back down
    let peak_y = pts.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
    assert!(
        peak_y > origin.y + 0.5,
        "arc should rise above launch height"
    );
    assert!(pts[19].y < peak_y, "arc should descend after apex");
}

#[test]
fn throw_held_weapon_launches_projectile_and_hits_target() {
    let mut world = BMWorld::new_with_mode(
        BMGameMode::PlushieKnockout,
        BMMapId::GummySpringBox,
        3,
        90.0,
        123,
        false,
    );
    let p1 = Uuid::new_v4();
    let p2 = Uuid::new_v4();
    world
        .add_player(
            p1,
            "Thrower".into(),
            "bo".into(),
            false,
            Vector3::new(0.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "Target".into(),
            "miu".into(),
            false,
            Vector3::new(0.0, 1.0, 2.2),
        )
        .unwrap();
    world.start_match().unwrap();
    world
        .teleport_player(p1, Vector3::new(0.0, 1.0, 0.0))
        .unwrap();
    world
        .teleport_player(p2, Vector3::new(0.0, 1.0, 2.2))
        .unwrap();

    // Spawn a toy_hammer right in front of p1 and have p1 grab it
    let hammer_id = Uuid::new_v4();
    world.spawn_ground_item(hammer_id, "toy_hammer".into(), Vector3::new(0.0, 1.0, 0.4));
    world
        .step(vec![make_input(p1, 1, BMInputFlags::GRAB_LEFT)])
        .unwrap();

    // Throw the held weapon toward +Z (look_yaw = 0.0 -> forward = (0, 0, 1))
    let thrown = world.throw_held_weapon(p1).unwrap();
    assert_eq!(
        thrown,
        Some(hammer_id),
        "p1 should throw the held toy_hammer"
    );

    // Step physics so the thrown hammer flies along its arc and impacts p2
    let mut target_hit = false;
    for _ in 0..45 {
        world.step(vec![]).unwrap();
        let snap = world.snapshot();
        if snap.players.get(&p2).map(|p| p.dizzy).unwrap_or(0.0) > 0.0 {
            target_hit = true;
            break;
        }
    }
    assert!(
        target_hit,
        "thrown toy_hammer should arc into target and deal dizzy"
    );
}
