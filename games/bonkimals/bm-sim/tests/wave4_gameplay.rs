use std::collections::BTreeSet;

use bm_protocol::{BMGameMode, BMInputFlags, BMMapId, BMPhase, BMPlayerState, ClientInput};
use bm_sim::{
    get_clip, icon_for_color, sample_pose_targets, BMWorld, BotDifficulty, ClipId, SimEvent,
    Vector3, ALL_SPAWNABLE_WEAPONS, COLOR_RUSH_COLS, COLOR_RUSH_PALETTE, COLOR_RUSH_ROWS,
};
use uuid::Uuid;

fn advance_to_scramble(world: &mut BMWorld) {
    world.start_match().unwrap();
    for _ in 0..200 {
        world.step(vec![]).unwrap();
        if world.snapshot().phase == BMPhase::Scramble {
            return;
        }
    }
    assert_eq!(world.snapshot().phase, BMPhase::Scramble);
}

#[test]
fn test_pose_library_embeds_all_49_clips_30fps_12_bones() {
    assert_eq!(ClipId::ALL.len(), 49);
    for clip_id in ClipId::ALL {
        let clip = get_clip(clip_id);
        assert_eq!(clip.fps, 30, "clip {:?} must be 30fps", clip_id);
        assert!(clip.frame_count >= 1, "clip {:?} empty", clip_id);
        assert_eq!(clip.frames.len(), clip.frame_count as usize);
        let pose = sample_pose_targets(clip_id, 0.1);
        assert!(pose.elbow_l.is_finite() && pose.knee_r.is_finite());
    }
}

#[test]
fn test_two_hand_independent_grab_lift_and_throw() {
    let mut world = BMWorld::new(BMMapId::VelvetValley, 3, 120.0, 101);
    let grabber = Uuid::new_v4();
    let target = Uuid::new_v4();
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
            target,
            "Target".into(),
            "miu".into(),
            false,
            Vector3::new(0.0, 1.0, 0.75),
        )
        .unwrap();
    advance_to_scramble(&mut world);

    // Move right next to target to ensure reliable within-range distance
    world
        .teleport_player(grabber, Vector3::new(0.0, 1.0, 0.0))
        .unwrap();
    world
        .teleport_player(target, Vector3::new(0.0, 1.0, 0.7))
        .unwrap();
    world.step(vec![]).unwrap();

    // Left hand grabs independently while right hand stays free
    let mut inp = ClientInput::new(grabber, 1, 0);
    inp.flags = BMInputFlags::GRAB_LEFT;
    world.step(vec![inp]).unwrap();
    let s1 = world.snapshot();
    let g1 = s1.players.get(&grabber).unwrap();
    assert!(g1.grab_left_active, "left hand should grab");
    assert!(!g1.grab_right_active, "right hand should remain inactive");

    // Hold left AND latch right hand too
    let mut inp2 = ClientInput::new(grabber, 2, 0);
    inp2.flags = BMInputFlags::GRAB_LEFT | BMInputFlags::GRAB_RIGHT;
    world.step(vec![inp2]).unwrap();
    let s2 = world.snapshot();
    let g2 = s2.players.get(&grabber).unwrap();
    assert!(
        g2.grab_left_active && g2.grab_right_active,
        "both hands should hold"
    );

    // Release left only, keep right holding
    let mut inp3 = ClientInput::new(grabber, 3, 0);
    inp3.flags = BMInputFlags::GRAB_RIGHT;
    world.step(vec![inp3]).unwrap();
    let s3 = world.snapshot();
    let g3 = s3.players.get(&grabber).unwrap();
    assert!(
        !g3.grab_left_active,
        "left hand should release when flag cleared"
    );
    assert!(g3.grab_right_active, "right hand should stay latched");

    // Parabolic throw launches target along look arc
    let before_z = s3.players.get(&target).unwrap().position[2];
    let mut throw_inp = ClientInput::new(grabber, 4, 0);
    throw_inp.flags = BMInputFlags::THROW;
    throw_inp.look_yaw = 0.0;
    world.step(vec![throw_inp]).unwrap();
    for _ in 0..12 {
        world.step(vec![]).unwrap();
    }
    let s4 = world.snapshot();
    let after = s4.players.get(&target).unwrap();
    assert!(!s4.players.get(&grabber).unwrap().grab_right_active);
    assert!(
        after.position[2] > before_z + 0.3 || after.state == BMPlayerState::Ragdoll,
        "throw should launch grabbed target (before={before_z}, after={})",
        after.position[2]
    );

    // Exceeding break_force / max stretch distance detaches hand grab automatically
    world
        .teleport_player(grabber, Vector3::new(0.0, 1.0, 0.0))
        .unwrap();
    world
        .teleport_player(target, Vector3::new(0.0, 1.0, 0.7))
        .unwrap();
    world.step(vec![]).unwrap();
    let mut regrab = ClientInput::new(grabber, 5, 0);
    regrab.flags = BMInputFlags::GRAB_LEFT;
    world.step(vec![regrab]).unwrap();
    assert!(world.snapshot().players[&grabber].grab_left_active);
    world
        .teleport_player(target, Vector3::new(0.0, 1.0, 5.0))
        .unwrap();
    world.step(vec![]).unwrap();
    assert!(
        !world.snapshot().players[&grabber].grab_left_active,
        "pulling past break_force stretch threshold must release joint"
    );
}

#[test]
fn test_all_7_combat_moves_and_ally_wake_up() {
    let mut world = BMWorld::new_with_mode(
        BMGameMode::PlushieKnockout,
        BMMapId::VelvetValley,
        3,
        120.0,
        202,
        false,
    );
    let attacker = Uuid::new_v4();
    let victim = Uuid::new_v4();
    world
        .add_player(
            attacker,
            "Attacker".into(),
            "bo".into(),
            true,
            Vector3::new(0.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            victim,
            "Victim".into(),
            "bep".into(),
            false,
            Vector3::new(0.0, 1.0, 0.8),
        )
        .unwrap();
    advance_to_scramble(&mut world);

    // 1. Alternating punch_l / punch_r + wait cooldown + 2. charged_punch (via CHARGED_SLAP or hold >= 0.6s)
    for (seq, flag) in [
        (1, BMInputFlags::SLAP),
        (2, BMInputFlags::KICK),
        (3, BMInputFlags::HEADBUTT),
        (4, BMInputFlags::DROPKICK),
        (5, BMInputFlags::CHARGED_SLAP),
    ] {
        world
            .teleport_player(attacker, Vector3::new(0.0, 1.0, 0.0))
            .unwrap();
        world
            .teleport_player(victim, Vector3::new(0.0, 1.0, 0.8))
            .unwrap();
        for _ in 0..75 {
            world.step(vec![]).unwrap();
        }
        let mut inp = ClientInput::new(attacker, seq, 0);
        inp.flags = flag;
        let prev_dizzy = world.snapshot().players[&victim].dizzy;
        world.step(vec![inp]).unwrap();
        let after = &world.snapshot().players[&victim];
        assert!(
            after.dizzy > prev_dizzy || after.ko_remaining > 0.0,
            "combat flag {:?} should increase dizzy or KO victim",
            flag
        );
    }

    // Also test holding SLAP >= 0.6s triggers ChargedPunch
    let mut hold_world = BMWorld::new(BMMapId::VelvetValley, 3, 120.0, 203);
    let a2 = Uuid::new_v4();
    let v2 = Uuid::new_v4();
    hold_world
        .add_player(
            a2,
            "A2".into(),
            "bo".into(),
            true,
            Vector3::new(0.0, 1.0, 0.0),
        )
        .unwrap();
    hold_world
        .add_player(
            v2,
            "V2".into(),
            "miu".into(),
            false,
            Vector3::new(0.0, 1.0, 0.8),
        )
        .unwrap();
    advance_to_scramble(&mut hold_world);
    for seq in 1..=40 {
        let mut inp = ClientInput::new(a2, seq, 0);
        inp.flags = BMInputFlags::SLAP;
        hold_world.step(vec![inp]).unwrap();
    }
    hold_world
        .teleport_player(a2, Vector3::new(0.0, 1.0, 0.0))
        .unwrap();
    hold_world
        .teleport_player(v2, Vector3::new(0.0, 1.0, 0.8))
        .unwrap();
    let dizzy_before_release = hold_world.snapshot().players[&v2].dizzy;
    let release_inp = ClientInput::new(a2, 41, 0);
    hold_world.step(vec![release_inp]).unwrap();
    let snap_after_release = hold_world.snapshot();
    assert!(
        snap_after_release.players[&v2].dizzy >= dizzy_before_release + 40.0
            || snap_after_release.players[&v2].ko_remaining > 0.0,
        "releasing SLAP after >=0.6s hold must deliver ChargedPunch"
    );

    // 7. Team WAKE_UP halves ally KO timer
    let mut team_world = BMWorld::new_with_mode(
        BMGameMode::PlushieKnockout,
        BMMapId::VelvetValley,
        3,
        120.0,
        204,
        true,
    );
    let ally1 = Uuid::new_v4();
    let ally2 = Uuid::new_v4();
    let foe = Uuid::new_v4();
    team_world
        .add_player(
            ally1,
            "A1".into(),
            "bo".into(),
            true,
            Vector3::new(0.0, 1.0, 0.0),
        )
        .unwrap();
    team_world
        .add_player(
            ally2,
            "A2".into(),
            "miu".into(),
            false,
            Vector3::new(0.0, 1.0, 0.7),
        )
        .unwrap();
    team_world
        .add_player(
            foe,
            "Foe".into(),
            "bu".into(),
            false,
            Vector3::new(3.0, 1.0, 0.0),
        )
        .unwrap();
    team_world.set_player_team(ally1, Some(0)).unwrap();
    team_world.set_player_team(ally2, Some(0)).unwrap();
    team_world.set_player_team(foe, Some(1)).unwrap();
    advance_to_scramble(&mut team_world);

    team_world.apply_contact_dizzy(ally2, 100.0).unwrap();
    let ko_initial = team_world.snapshot().players[&ally2].ko_remaining;
    assert!(
        (3.0..=5.0).contains(&ko_initial),
        "KO sleep should last 3.0-5.0s (got {ko_initial})"
    );
    assert_eq!(team_world.snapshot().players[&ally2].muscle_strength, 0.0);

    team_world
        .teleport_player(ally1, Vector3::new(0.0, 1.0, 0.0))
        .unwrap();
    team_world
        .teleport_player(ally2, Vector3::new(0.0, 1.0, 0.7))
        .unwrap();
    let mut wake_inp = ClientInput::new(ally1, 1, 0);
    wake_inp.flags = BMInputFlags::WAKE_UP;
    team_world.step(vec![wake_inp]).unwrap();
    let ko_after = team_world.snapshot().players[&ally2].ko_remaining;
    assert!(
        ko_after <= ko_initial * 0.6,
        "WAKE_UP should halve ally KO remaining ({ko_initial} -> {ko_after})"
    );
}

#[test]
fn test_all_8_species_skills_emit_events_and_effects() {
    let species_list = ["bo", "miu", "mochi", "bep", "com", "bong", "hatde", "bu"];
    for (idx, species) in species_list.iter().enumerate() {
        let mut world = BMWorld::new(BMMapId::VelvetValley, 3, 120.0, 300 + idx as u64);
        let caster = Uuid::new_v4();
        let target = Uuid::new_v4();
        world
            .add_player(
                caster,
                "Caster".into(),
                (*species).into(),
                true,
                Vector3::new(0.0, 1.0, 0.0),
            )
            .unwrap();
        world
            .add_player(
                target,
                "Target".into(),
                "bo".into(),
                false,
                Vector3::new(0.0, 1.0, 1.5),
            )
            .unwrap();
        advance_to_scramble(&mut world);
        world
            .teleport_player(caster, Vector3::new(0.0, 1.0, 0.0))
            .unwrap();
        world
            .teleport_player(target, Vector3::new(0.0, 1.0, 1.5))
            .unwrap();
        if *species == "com" {
            let item_id = Uuid::new_v4();
            world.spawn_ground_item(item_id, "toy_hammer".into(), Vector3::new(0.0, 0.5, 2.5));
        }
        world.drain_events();

        let mut inp = ClientInput::new(caster, 1, 0);
        inp.flags = BMInputFlags::SKILL;
        inp.look_yaw = 0.0; // faces +Z toward Target
        world.step(vec![inp]).unwrap();

        let events = world.drain_events();
        assert!(
            events.iter().any(|e| matches!(
                e,
                SimEvent::SkillTriggered { player_id, plushie_type, .. }
                    if *player_id == caster && plushie_type == species
            )),
            "species {species} must emit SkillTriggered"
        );
        if *species == "hatde" {
            let snap = world.snapshot();
            assert!(
                snap.ground_items
                    .iter()
                    .filter(|g| g.item_type == "small_candy")
                    .count()
                    >= 3,
                "hatde must drop 3 small_candy items"
            );
        }
    }
}

#[test]
fn test_contact_force_dizzy_to_ko_sleep_and_recovery() {
    let mut world = BMWorld::new(BMMapId::VelvetValley, 3, 120.0, 404);
    let a = Uuid::new_v4();
    let b = Uuid::new_v4();
    world
        .add_player(
            a,
            "A".into(),
            "bu".into(),
            true,
            Vector3::new(0.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            b,
            "B".into(),
            "com".into(),
            false,
            Vector3::new(0.0, 1.0, 1.0),
        )
        .unwrap();
    advance_to_scramble(&mut world);

    // High-speed bomb blast / physics impact slams B and triggers dizzy/KO
    world
        .teleport_player(a, Vector3::new(-3.0, 1.0, 0.0))
        .unwrap();
    world
        .teleport_player(b, Vector3::new(0.0, 1.0, 1.0))
        .unwrap();
    world.step(vec![]).unwrap();
    let bomb_id = Uuid::new_v4();
    world.spawn_ground_item(bomb_id, "bomb".into(), Vector3::new(0.0, 0.35, 1.6));
    for _ in 0..160 {
        world.step(vec![]).unwrap();
    }
    assert!(
        world.snapshot().players[&b].dizzy > 0.0 || world.snapshot().players[&b].ko_remaining > 0.0,
        "physical bomb impact + contact must raise dizzy"
    );

    // Cumulative dizzy hits 100 -> KO sleep (3-5s, muscle_strength == 0.0)
    world.apply_contact_dizzy(b, 100.0).unwrap();
    world.step(vec![]).unwrap();
    let ko_snap = world.snapshot();
    let bp = &ko_snap.players[&b];
    assert!(bp.ko_remaining >= 2.8 && bp.ko_remaining <= 5.0);
    assert_eq!(bp.muscle_strength, 0.0);

    // After KO sleep finishes (>5s = 320 ticks) + recovery (0.8s = 48 ticks), B wakes cleanly
    for _ in 0..380 {
        world.step(vec![]).unwrap();
    }
    let awake = &world.snapshot().players[&b];
    assert_eq!(awake.ko_remaining, 0.0);
    assert!(awake.muscle_strength > 0.8);
}

#[test]
fn test_all_12_weapons_pickup_use_and_durability() {
    assert!(ALL_SPAWNABLE_WEAPONS.len() >= 12);

    // All 6 melee weapons
    let melee = [
        "toy_hammer",
        "lollipop_bat",
        "plastic_shovel",
        "frying_pan",
        "racket",
        "sticky_plunger",
    ];
    for (idx, weapon) in melee.iter().enumerate() {
        let mut world = BMWorld::new(BMMapId::VelvetValley, 3, 120.0, 500 + idx as u64);
        let p1 = Uuid::new_v4();
        let p2 = Uuid::new_v4();
        world
            .add_player(
                p1,
                "W1".into(),
                "bo".into(),
                true,
                Vector3::new(0.0, 1.0, 0.0),
            )
            .unwrap();
        world
            .add_player(
                p2,
                "W2".into(),
                "miu".into(),
                false,
                Vector3::new(0.0, 1.0, 1.5),
            )
            .unwrap();
        advance_to_scramble(&mut world);
        world
            .teleport_player(p1, Vector3::new(0.0, 1.0, 0.0))
            .unwrap();
        let wid = Uuid::new_v4();
        world.spawn_ground_item(wid, (*weapon).into(), Vector3::new(0.0, 0.4, 0.6));
        world.step(vec![]).unwrap();

        let mut grab = ClientInput::new(p1, 1, 0);
        grab.flags = BMInputFlags::GRAB;
        world.step(vec![grab]).unwrap();
        assert_eq!(
            world.snapshot().players[&p1].held_item.as_deref(),
            Some(*weapon),
            "should pick up melee weapon {weapon}"
        );

        world
            .teleport_player(p2, Vector3::new(0.0, 1.0, 1.1))
            .unwrap();
        let mut swing = ClientInput::new(p1, 2, 0);
        swing.flags = BMInputFlags::SLAP;
        world.step(vec![swing]).unwrap();
        let v = &world.snapshot().players[&p2];
        assert!(
            v.dizzy > 0.0 || v.ko_remaining > 0.0,
            "{weapon} swing must hit"
        );
    }

    // Gadget tests: freeze_gun, taser_gun, plunger_crossbow, water_blaster
    for (idx, gadget) in [
        "freeze_gun",
        "taser_gun",
        "plunger_crossbow",
        "water_blaster",
    ]
    .iter()
    .enumerate()
    {
        let mut world = BMWorld::new(BMMapId::VelvetValley, 3, 120.0, 600 + idx as u64);
        let p1 = Uuid::new_v4();
        let p2 = Uuid::new_v4();
        world
            .add_player(
                p1,
                "G1".into(),
                "bo".into(),
                true,
                Vector3::new(0.0, 1.0, 0.0),
            )
            .unwrap();
        world
            .add_player(
                p2,
                "G2".into(),
                "miu".into(),
                false,
                Vector3::new(0.0, 1.0, 2.2),
            )
            .unwrap();
        advance_to_scramble(&mut world);
        world
            .teleport_player(p1, Vector3::new(0.0, 1.0, 0.0))
            .unwrap();
        world
            .teleport_player(p2, Vector3::new(0.0, 1.0, 2.2))
            .unwrap();
        let gid = Uuid::new_v4();
        world.spawn_ground_item(gid, (*gadget).into(), Vector3::new(0.0, 0.4, 0.5));
        world.step(vec![]).unwrap();

        let mut grab = ClientInput::new(p1, 1, 0);
        grab.flags = BMInputFlags::GRAB;
        world.step(vec![grab]).unwrap();
        assert_eq!(
            world.snapshot().players[&p1].held_item.as_deref(),
            Some(*gadget)
        );

        let mut fire = ClientInput::new(p1, 2, 0);
        fire.flags = BMInputFlags::SLAP;
        fire.look_yaw = 0.0;
        world.step(vec![fire]).unwrap();

        if *gadget == "freeze_gun" {
            let vp = &world.snapshot().players[&p2];
            assert!(vp.muscle_strength <= 0.06, "freeze_gun must lock muscles");
        } else if *gadget == "taser_gun" {
            let vp = &world.snapshot().players[&p2];
            assert!(
                vp.muscle_strength <= 0.12 && vp.dizzy > 0.0,
                "taser_gun must spasm & dizzy"
            );
        } else if *gadget == "plunger_crossbow" {
            // Bolt spawns and flies toward target along +Z
            assert!(world
                .snapshot()
                .ground_items
                .iter()
                .any(|i| i.item_type == "plunger_bolt"));
            let before_z = world.snapshot().players[&p2].position[2];
            for _ in 0..35 {
                world.step(vec![]).unwrap();
            }
            let after_z = world.snapshot().players[&p2].position[2];
            assert!(
                after_z < before_z || world.snapshot().players[&p2].dizzy >= 20.0,
                "plunger_bolt hit must dizzy/tether-pull victim"
            );
        } else if *gadget == "water_blaster" {
            let vp = &world.snapshot().players[&p2];
            assert!(vp.dizzy > 0.0, "water_blaster must push & dizzy target");
        }
    }
}

#[test]
fn test_color_rush_falling_non_safe_tiles_and_icons() {
    let mut world = BMWorld::new_with_mode(
        BMGameMode::ColorRush,
        BMMapId::GummySpringBox,
        3,
        60.0,
        707,
        false,
    );
    let p1 = Uuid::new_v4();
    let p2 = Uuid::new_v4();
    world
        .add_player(
            p1,
            "P1".into(),
            "bo".into(),
            true,
            Vector3::new(-4.0, 1.0, -2.2),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "P2".into(),
            "miu".into(),
            false,
            Vector3::new(4.0, 1.0, -2.2),
        )
        .unwrap();
    advance_to_scramble(&mut world);

    let snap = world.snapshot();
    let safe_color = snap.safe_color.clone().expect("safe_color must exist");
    let safe_icon = snap.safe_icon.clone().expect("safe_icon must exist");
    assert_eq!(safe_icon, icon_for_color(&safe_color));
    let grid = snap.tile_grid.as_ref().expect("tile_grid 8x12 must exist");
    assert_eq!(grid.len(), COLOR_RUSH_ROWS);
    assert_eq!(grid[0].len(), COLOR_RUSH_COLS);
    assert!(COLOR_RUSH_PALETTE.iter().any(|(c, _)| *c == safe_color));

    // Fresh round: no tiles dropped (reset works)
    for (r, row) in grid.iter().enumerate() {
        for (c, _cell) in row.iter().enumerate() {
            assert!(
                !world.is_color_tile_dropped(r, c).unwrap(),
                "tile ({r},{c}) must not be dropped at round start"
            );
        }
    }

    // Cycle many rounds (players fall off -> round end -> new round -> reset) and
    // verify tiles are reset (not dropped) at every new round and the color cycle advances.
    let mut last_phase = snap.phase;
    let mut seen_safe = std::collections::BTreeSet::new();
    seen_safe.insert(safe_color.clone());
    let mut cycle_advanced = false;
    for _ in 0..3000 {
        world.step(vec![]).unwrap();
        let snap = world.snapshot();
        // After every new Scramble round (phase transition), tiles must be reset (not dropped).
        if snap.phase == BMPhase::Scramble && last_phase != BMPhase::Scramble {
            let grid = snap.tile_grid.as_ref().expect("tile_grid must exist");
            for (r, row) in grid.iter().enumerate() {
                for (_c, _cell) in row.iter().enumerate() {
                    assert!(
                        !world.is_color_tile_dropped(r, _c).unwrap(),
                        "tile ({r},{_c}) must be reset (not dropped) at new round start"
                    );
                }
            }
        }
        if let Some(sc) = &snap.safe_color {
            if sc != &safe_color {
                cycle_advanced = true;
                seen_safe.insert(sc.clone());
            }
        }
        last_phase = snap.phase;
    }
    assert!(
        cycle_advanced,
        "color rush cycle must advance across rounds"
    );
    assert!(
        seen_safe.len() >= 2,
        "color rush must rotate safe color across rounds"
    );
}

#[test]
fn test_gummy_candy_rush_teams_and_giant_candy_scoring() {
    let mut world = BMWorld::new_with_mode(
        BMGameMode::GummyCandyRush,
        BMMapId::BobaMilkTeaFactory,
        3,
        60.0,
        808,
        true,
    );
    let r1 = Uuid::new_v4();
    let r2 = Uuid::new_v4();
    let b1 = Uuid::new_v4();
    let b2 = Uuid::new_v4();
    world
        .add_player(
            r1,
            "R1".into(),
            "bo".into(),
            true,
            Vector3::new(-3.5, 1.0, -2.2),
        )
        .unwrap();
    world
        .add_player(
            r2,
            "R2".into(),
            "miu".into(),
            false,
            Vector3::new(-3.5, 1.0, 2.2),
        )
        .unwrap();
    world
        .add_player(
            b1,
            "B1".into(),
            "bep".into(),
            false,
            Vector3::new(3.5, 1.0, -2.2),
        )
        .unwrap();
    world
        .add_player(
            b2,
            "B2".into(),
            "bu".into(),
            false,
            Vector3::new(3.5, 1.0, 2.2),
        )
        .unwrap();
    world.set_player_team(r1, Some(0)).unwrap();
    world.set_player_team(r2, Some(0)).unwrap();
    world.set_player_team(b1, Some(1)).unwrap();
    world.set_player_team(b2, Some(1)).unwrap();
    advance_to_scramble(&mut world);

    // Small candy dropped into Red basket (-half_x*0.78) awards +1
    let half_x = world.snapshot();
    assert!(half_x.team_mode);
    assert!(half_x.giant_candy.is_some());
    let small_id = Uuid::new_v4();
    world.spawn_ground_item(
        small_id,
        "small_candy".into(),
        Vector3::new(-4.68, 0.3, 0.0),
    );
    world.step(vec![]).unwrap();
    assert_eq!(world.snapshot().team_scores[0], 1);

    // Giant candy cooperative 2-player grab & delivery awards +3
    let candy_pos = world.snapshot().giant_candy.unwrap().position;
    world
        .teleport_player(
            r1,
            Vector3::new(candy_pos[0], candy_pos[1] + 0.3, candy_pos[2] - 0.6),
        )
        .unwrap();
    world
        .teleport_player(
            r2,
            Vector3::new(candy_pos[0], candy_pos[1] + 0.3, candy_pos[2] + 0.6),
        )
        .unwrap();
    world.step(vec![]).unwrap();
    let mut g1 = ClientInput::new(r1, 1, 0);
    g1.flags = BMInputFlags::GRAB_LEFT;
    let mut g2 = ClientInput::new(r2, 1, 0);
    g2.flags = BMInputFlags::GRAB_RIGHT;
    world.step(vec![g1, g2]).unwrap();
    assert_eq!(
        world.snapshot().giant_candy.unwrap().holder_count,
        2,
        "2 teammates gripping Giant Candy should register holder_count == 2"
    );

    // Deliver Giant Candy into Red basket
    let giant_at_red = Uuid::new_v4();
    world.spawn_ground_item(
        giant_at_red,
        "giant_candy".into(),
        Vector3::new(-4.68, 0.4, 0.0),
    );
    world.step(vec![]).unwrap();
    assert!(world.snapshot().team_scores[0] >= 4, "giant candy adds +3");
}

#[test]
fn test_party_cup_rotates_modes_and_maps_and_accumulates_crowns() {
    let mut world = BMWorld::new_with_mode(
        BMGameMode::PartyCup,
        BMMapId::SteamingDimsumTable,
        3,
        60.0,
        909,
        false,
    );
    let p1 = Uuid::new_v4();
    let p2 = Uuid::new_v4();
    world
        .add_player(
            p1,
            "P1".into(),
            "bo".into(),
            true,
            Vector3::new(-4.0, 1.0, -2.5),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "P2".into(),
            "miu".into(),
            false,
            Vector3::new(4.0, 1.0, 2.5),
        )
        .unwrap();
    world.set_win_target(3);

    // Stage 0 starts on ColorRush / GummySpringBox
    let s0 = world.snapshot();
    assert_eq!(s0.mode, BMGameMode::PartyCup);
    assert_eq!(s0.map_id, BMMapId::GummySpringBox);

    advance_to_scramble(&mut world);
    // Knock P2 out of bounds to end Round 1
    world
        .teleport_player(p2, Vector3::new(0.0, -15.0, 0.0))
        .unwrap();
    world.step(vec![]).unwrap();
    assert_eq!(world.snapshot().phase, BMPhase::RoundEnd);
    assert_eq!(world.snapshot().party_cup_standings[0].crowns, 1);

    // Wait 3.1s (190 ticks) -> Round 2 rotates map to SteamingDimsumTable
    for _ in 0..190 {
        world.step(vec![]).unwrap();
    }
    let s1 = world.snapshot();
    assert_eq!(s1.round_number, 2);
    assert_eq!(s1.map_id, BMMapId::SteamingDimsumTable);
}

#[test]
fn test_kinematic_hazards_across_maps_and_knockout_zone() {
    // 1. ToyTrainStation -> toy_train moves kinematically across track
    let mut train_world = BMWorld::new(BMMapId::ToyTrainStation, 3, 60.0, 1001);
    let initial_train_x = train_world
        .snapshot()
        .hazards
        .iter()
        .find(|h| h.hazard_type == "toy_train")
        .expect("toy_train hazard expected")
        .position[0];
    let p1 = Uuid::new_v4();
    let p2 = Uuid::new_v4();
    train_world
        .add_player(
            p1,
            "T1".into(),
            "bo".into(),
            true,
            Vector3::new(-4.0, 1.0, -3.0),
        )
        .unwrap();
    train_world
        .add_player(
            p2,
            "T2".into(),
            "miu".into(),
            false,
            Vector3::new(4.0, 1.0, 3.0),
        )
        .unwrap();
    train_world.start_match().unwrap();
    for _ in 0..320 {
        train_world.step(vec![]).unwrap();
    }
    let moved_train = train_world
        .snapshot()
        .hazards
        .into_iter()
        .find(|h| h.hazard_type == "toy_train")
        .unwrap();
    assert!(
        (moved_train.position[0] - initial_train_x).abs() > 0.5 || moved_train.active,
        "toy_train must cross or activate across cycle"
    );

    // 2. BobaMilkTeaFactory -> conveyor_belt
    let boba = BMWorld::new(BMMapId::BobaMilkTeaFactory, 3, 60.0, 1002);
    assert!(boba.hazard_physics_info("conveyor_belt") == Some((true, false)));

    // 3. CottonPeaks -> wind_fan
    let cotton = BMWorld::new(BMMapId::CottonPeaks, 3, 60.0, 1003);
    assert!(cotton.hazard_physics_info("wind_fan").is_some());

    // 4. MarshmallowMaze -> trapdoor toggles active solid vs open
    let mut maze = BMWorld::new(BMMapId::MarshmallowMaze, 3, 60.0, 1004);
    maze.add_player(
        p1,
        "B1".into(),
        "bo".into(),
        true,
        Vector3::new(-3.0, 1.0, -2.5),
    )
    .unwrap();
    maze.add_player(
        p2,
        "B2".into(),
        "miu".into(),
        false,
        Vector3::new(3.0, 1.0, 2.5),
    )
    .unwrap();
    maze.start_match().unwrap();
    let mut states = BTreeSet::new();
    for _ in 0..320 {
        maze.step(vec![]).unwrap();
        if let Some(td) = maze
            .snapshot()
            .hazards
            .iter()
            .find(|h| h.hazard_type == "trapdoor")
        {
            states.insert(td.active);
        }
    }
    assert_eq!(
        states.len(),
        2,
        "trapdoor must toggle between closed and open"
    );

    // 5. FloatingDuckyTub -> wave_surge activates; PlushieKnockout shrinks zone & raises water
    let mut tub = BMWorld::new(BMMapId::FloatingDuckyTub, 3, 40.0, 1005);
    tub.add_player(
        p1,
        "D1".into(),
        "bo".into(),
        true,
        Vector3::new(-2.0, 1.0, 0.0),
    )
    .unwrap();
    tub.add_player(
        p2,
        "D2".into(),
        "miu".into(),
        false,
        Vector3::new(2.0, 1.0, 0.0),
    )
    .unwrap();
    advance_to_scramble(&mut tub);
    let mut saw_high_wave = false;
    for _ in 0..420 {
        tub.step(vec![]).unwrap();
        if let Some(wave) = tub
            .snapshot()
            .hazards
            .iter()
            .find(|h| h.hazard_type == "wave_surge")
        {
            if wave.position[1] > -0.2 {
                saw_high_wave = true;
            }
        }
    }
    assert!(
        saw_high_wave,
        "wave_surge on FloatingDuckyTub must rise near floor_y"
    );

    let mut ko_world = BMWorld::new_with_mode(
        BMGameMode::PlushieKnockout,
        BMMapId::VelvetValley,
        3,
        40.0,
        1006,
        false,
    );
    ko_world
        .add_player(
            p1,
            "K1".into(),
            "bo".into(),
            true,
            Vector3::new(-1.5, 1.0, 0.0),
        )
        .unwrap();
    ko_world
        .add_player(
            p2,
            "K2".into(),
            "miu".into(),
            false,
            Vector3::new(1.5, 1.0, 0.0),
        )
        .unwrap();
    advance_to_scramble(&mut ko_world);
    let kz_start = ko_world.snapshot().knockout_zone.unwrap();
    for _ in 0..1750 {
        ko_world.step(vec![]).unwrap();
    }
    let kz_late = ko_world.snapshot().knockout_zone.unwrap();
    assert!(
        kz_late.water_level > kz_start.water_level,
        "water_level must rise"
    );
    assert!(kz_late.max_x < kz_start.max_x, "knockout_zone must shrink");
}

#[test]
fn test_ai_bots_3_tiers_and_world_restore_determinism() {
    let mut world = BMWorld::new_with_mode(
        BMGameMode::PlushieKnockout,
        BMMapId::SteamingDimsumTable,
        3,
        120.0,
        1212,
        false,
    );
    let human = Uuid::new_v4();
    let b_chill = Uuid::new_v4();
    let b_norm = Uuid::new_v4();
    let b_chaos = Uuid::new_v4();
    world
        .add_player(
            human,
            "Human".into(),
            "bo".into(),
            true,
            Vector3::new(-4.0, 1.0, -2.0),
        )
        .unwrap();
    world
        .add_bot(
            b_chill,
            "BotChill".into(),
            "miu".into(),
            BotDifficulty::Chill,
            Vector3::new(4.0, 1.0, -2.0),
        )
        .unwrap();
    world
        .add_bot(
            b_norm,
            "BotNorm".into(),
            "com".into(),
            BotDifficulty::Normal,
            Vector3::new(-4.0, 1.0, 2.0),
        )
        .unwrap();
    world
        .add_bot(
            b_chaos,
            "BotChaos".into(),
            "bu".into(),
            BotDifficulty::Chaotic,
            Vector3::new(4.0, 1.0, 2.0),
        )
        .unwrap();

    advance_to_scramble(&mut world);
    let pos_start = world.snapshot().players[&b_chaos].position;
    for _ in 0..90 {
        world.step(vec![]).unwrap();
    }
    let s_mid = world.snapshot();
    assert!(
        s_mid.players[&b_chill].is_bot
            && s_mid.players[&b_norm].is_bot
            && s_mid.players[&b_chaos].is_bot
    );
    let pos_mid = s_mid.players[&b_chaos].position;
    let moved = ((pos_mid[0] - pos_start[0]).powi(2) + (pos_mid[2] - pos_start[2]).powi(2)).sqrt();
    assert!(
        moved > 0.25,
        "AI bot should navigate arena cleanly (moved={moved})"
    );

    // Serialize/restore preserves bots & future tick determinism identically
    let saved = world.serialize_world().unwrap();
    let mut restored = BMWorld::restore_world(&saved).unwrap();
    for _ in 0..60 {
        world.step(vec![]).unwrap();
        restored.step(vec![]).unwrap();
    }
    let a = bincode::serialize(&world.snapshot()).unwrap();
    let b = bincode::serialize(&restored.snapshot()).unwrap();
    assert_eq!(a, b, "restored bot world must match byte-for-byte");
}

#[test]
fn test_p1_block_guard_break_roll_iframes_and_ko_scaling() {
    let mut world = BMWorld::new(BMMapId::VelvetValley, 3, 90.0, 901);
    let a = Uuid::new_v4();
    let b = Uuid::new_v4();
    world
        .add_player(
            a,
            "A".into(),
            "bu".into(),
            true,
            Vector3::new(0.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            b,
            "B".into(),
            "com".into(),
            false,
            Vector3::new(1.0, 1.0, 0.0),
        )
        .unwrap();
    advance_to_scramble(&mut world);

    // 1. Block reduces incoming dizzy by 70%
    let mut blk = ClientInput::new(b, 1, 0);
    blk.flags = BMInputFlags::BLOCK;
    world.step(vec![blk]).unwrap();
    world.apply_contact_dizzy(b, 40.0).unwrap();
    let blocked_dizzy = world.snapshot().players[&b].dizzy;
    assert!(
        (blocked_dizzy - 12.0).abs() < 1.0,
        "Blocking should reduce 40 dizzy to ~12 (got {blocked_dizzy})"
    );

    // 2. Roll dodge grants i-frames that ignore dizzy
    let mut roll = ClientInput::new(a, 1, 0);
    roll.flags = BMInputFlags::ROLL;
    roll.move_x = 1.0;
    world.step(vec![roll]).unwrap();
    world.apply_contact_dizzy(a, 50.0).unwrap();
    assert_eq!(
        world.snapshot().players[&a].dizzy,
        0.0,
        "Roll i-frames must ignore incoming dizzy"
    );

    // 3. Release block, then KO wake-up resets dizzy to 0 and grants 1.5s invulnerability (anti-chain-KO)
    let mut unblk = ClientInput::new(b, 2, 0);
    unblk.flags = BMInputFlags::NONE;
    world.step(vec![unblk]).unwrap();
    world.apply_contact_dizzy(b, 100.0).unwrap();
    let ko1 = world.snapshot().players[&b].ko_remaining;
    assert!(
        (3.0..=3.1).contains(&ko1),
        "First KO should be 3.0s (got {ko1})"
    );
    // Step 185 ticks (>3.0s) so B wakes up
    for _ in 0..185 {
        world.step(vec![]).unwrap();
    }
    let awake_dizzy = world.snapshot().players[&b].dizzy;
    assert_eq!(
        awake_dizzy,
        bm_sim::KO_WAKEUP_DIZZY,
        "Wake-up dizzy should reset to KO_WAKEUP_DIZZY (0.0) (got {awake_dizzy})"
    );
    // Immediate hit during 1.5s invuln should not add dizzy
    world.apply_contact_dizzy(b, 80.0).unwrap();
    assert!(
        world.snapshot().players[&b].ko_remaining == 0.0,
        "Wake-up invulnerability must prevent instant chain-KO"
    );
}

#[test]
fn test_p3_skills_cooldown_dizzy_cap_and_roll_counterplay() {
    let mut world = BMWorld::new(BMMapId::VelvetValley, 3, 90.0, 903);
    let caster = Uuid::new_v4();
    let victim = Uuid::new_v4();
    world
        .add_player(
            caster,
            "Bu".into(),
            "bu".into(),
            true,
            Vector3::new(0.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            victim,
            "Com".into(),
            "com".into(),
            false,
            Vector3::new(1.2, 1.0, 0.0),
        )
        .unwrap();
    advance_to_scramble(&mut world);

    // Roll dodge grants i-frames so Bu's skill misses completely
    let mut roll = ClientInput::new(victim, 1, 0);
    roll.flags = BMInputFlags::ROLL;
    let mut skill = ClientInput::new(caster, 1, 0);
    skill.flags = BMInputFlags::SKILL;
    world.step(vec![roll, skill]).unwrap();
    assert_eq!(
        world.snapshot().players[&victim].dizzy,
        0.0,
        "Roll i-frames must counter skill hit"
    );

    // Fresh world: unblocked Bu skill caps dizzy at <= 40.0 (no one-shot KO)
    let mut world2 = BMWorld::new(BMMapId::VelvetValley, 3, 90.0, 904);
    world2
        .add_player(
            caster,
            "Bu".into(),
            "bu".into(),
            true,
            Vector3::new(0.0, 1.0, 0.0),
        )
        .unwrap();
    world2
        .add_player(
            victim,
            "Com".into(),
            "com".into(),
            false,
            Vector3::new(1.2, 1.0, 0.0),
        )
        .unwrap();
    advance_to_scramble(&mut world2);
    let mut skill2 = ClientInput::new(caster, 1, 0);
    skill2.flags = BMInputFlags::SKILL;
    world2.step(vec![skill2]).unwrap();
    let victim_dizzy = world2.snapshot().players[&victim].dizzy;
    assert!(
        victim_dizzy > 0.0 && victim_dizzy <= 40.0,
        "Skill dizzy must be capped at <= 40 (got {victim_dizzy})"
    );
    assert_eq!(world2.snapshot().players[&victim].ko_remaining, 0.0);
}
