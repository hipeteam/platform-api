use bm_protocol::{BMInputFlags, BMMapId, BMPlayerState, ClientInput, RoomConfig};
use bm_sim::ragdoll::{KO_WAKEUP_DIZZY, KO_WAKEUP_INVULN_SECS};
use bm_sim::{BMWorld, WeightClass, WorldSnapshot, DEFAULT_ROUND_DURATION_SECS};
use nalgebra::Vector3;
use uuid::Uuid;

fn make_world(seed: u64) -> BMWorld {
    BMWorld::new(BMMapId::VelvetValley, 3, DEFAULT_ROUND_DURATION_SECS, seed)
}

#[test]
fn test_weight_class_scales_dizzy_accumulation_heavy_resists_more_than_light() {
    assert_eq!(DEFAULT_ROUND_DURATION_SECS, 90.0);
    assert_eq!(
        RoomConfig::default().round_duration_seconds,
        90.0,
        "Default round duration should be 90.0s (60s brawl + 30s Sudden Death)"
    );

    let mut world = make_world(101);
    let light_id = Uuid::new_v4();
    let heavy_id = Uuid::new_v4();

    world
        .add_player(
            light_id,
            "Mochi".into(),
            "mochi".into(),
            false,
            Vector3::new(-2.0, 2.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            heavy_id,
            "Bu".into(),
            "bu".into(),
            false,
            Vector3::new(2.0, 2.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    world
        .set_player_weight_class(light_id, WeightClass::Light)
        .unwrap();
    world
        .set_player_weight_class(heavy_id, WeightClass::Heavy)
        .unwrap();

    world.apply_contact_dizzy(light_id, 40.0).unwrap();
    world.apply_contact_dizzy(heavy_id, 40.0).unwrap();

    let snap = world.snapshot();
    let light_dizzy = snap.players[&light_id].dizzy;
    let heavy_dizzy = snap.players[&heavy_id].dizzy;

    assert!(
        (light_dizzy - 44.8).abs() < 0.05,
        "Light plushie should accumulate 40.0 * 1.12 = 44.8 dizzy (got {light_dizzy})"
    );
    assert!(
        (heavy_dizzy - 34.0).abs() < 0.05,
        "Heavy plushie should accumulate 40.0 * 0.85 = 34.0 dizzy (got {heavy_dizzy})"
    );
    assert!(
        heavy_dizzy < light_dizzy,
        "Heavy plushie must resist dizzy more than Light plushie"
    );
}

#[test]
fn test_ko_wakeup_resets_dizzy_to_zero_with_invulnerability_and_scales_ko_duration_by_ko_count() {
    assert_eq!(KO_WAKEUP_DIZZY, 0.0, "KO_WAKEUP_DIZZY must be 0.0");
    assert!(
        (KO_WAKEUP_INVULN_SECS - 1.5).abs() < 1e-4,
        "KO_WAKEUP_INVULN_SECS must be 1.5s"
    );

    let mut world = make_world(202);
    let p_id = Uuid::new_v4();
    let other_id = Uuid::new_v4();

    world
        .add_player(
            p_id,
            "Bo".into(),
            "bo".into(),
            false,
            Vector3::new(0.0, 2.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            other_id,
            "Mochi".into(),
            "mochi".into(),
            false,
            Vector3::new(3.0, 2.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    // First KO
    world.apply_contact_dizzy(p_id, 100.0).unwrap();
    let ko1 = world.snapshot().players[&p_id].ko_remaining;
    assert!(
        (ko1 - 3.0).abs() < 0.05,
        "First KO should be 3.0s (got {ko1})"
    );

    // Step until KO finishes (>3.0s = 185 ticks at 60Hz)
    for _ in 0..185 {
        world.step(vec![]).unwrap();
    }

    let awake = &world.snapshot().players[&p_id];
    assert_eq!(
        awake.ko_remaining, 0.0,
        "Player should be awake after 185 ticks"
    );
    assert_eq!(
        awake.dizzy, 0.0,
        "Wake-up dizzy must reset to 0.0 to prevent chain-KO (got {})",
        awake.dizzy
    );

    // Immediate hit during 1.5s invulnerability must be ignored
    world.apply_contact_dizzy(p_id, 80.0).unwrap();
    let during_invuln = &world.snapshot().players[&p_id];
    assert_eq!(
        during_invuln.dizzy, 0.0,
        "Wake-up invulnerability must block dizzy accumulation"
    );
    assert_eq!(
        during_invuln.ko_remaining, 0.0,
        "Wake-up invulnerability must prevent instant chain-KO"
    );

    // Wait out 1.5s invulnerability (100 ticks > 1.5s)
    for _ in 0..100 {
        world.step(vec![]).unwrap();
    }

    // Second KO in the same round should last longer: 3.0 + (2 - 1) * 0.8 = 3.8s
    world.apply_contact_dizzy(p_id, 100.0).unwrap();
    let ko2 = world.snapshot().players[&p_id].ko_remaining;
    assert!(
        ko2 > ko1 + 0.5,
        "Second KO ({ko2}s) must last longer than first KO ({ko1}s)"
    );
    assert!(
        (ko2 - 3.8).abs() < 0.05,
        "Second KO should be 3.8s (got {ko2})"
    );
}

#[test]
fn test_mashing_reduces_ko_stun_and_freeze_timers_significantly_faster() {
    // 1. KO mashing
    {
        let mut world = make_world(301);
        let masher = Uuid::new_v4();
        let passive = Uuid::new_v4();
        world
            .add_player(
                masher,
                "A".into(),
                "bo".into(),
                false,
                Vector3::new(-2.0, 2.0, 0.0),
            )
            .unwrap();
        world
            .add_player(
                passive,
                "B".into(),
                "bo".into(),
                false,
                Vector3::new(2.0, 2.0, 0.0),
            )
            .unwrap();
        world.start_match().unwrap();

        world.apply_contact_dizzy(masher, 100.0).unwrap();
        world.apply_contact_dizzy(passive, 100.0).unwrap();

        for seq in 1..=6 {
            let mut input = ClientInput::new(masher, seq, 0);
            input.flags = BMInputFlags::MASH;
            world.step(vec![input]).unwrap();
        }

        let snap = world.snapshot();
        let masher_ko = snap.players[&masher].ko_remaining;
        let passive_ko = snap.players[&passive].ko_remaining;
        // 6 mash inputs * 0.16 = 0.96s reduction vs passive
        assert!(
            masher_ko + 0.85 < passive_ko,
            "Mashing during KO must reduce ko_remaining significantly faster (masher={masher_ko}, passive={passive_ko})"
        );
    }

    // 2. Stun mashing
    {
        let mut world = make_world(302);
        let masher = Uuid::new_v4();
        let passive = Uuid::new_v4();
        world
            .add_player(
                masher,
                "A".into(),
                "bo".into(),
                false,
                Vector3::new(-2.0, 2.0, 0.0),
            )
            .unwrap();
        world
            .add_player(
                passive,
                "B".into(),
                "bo".into(),
                false,
                Vector3::new(2.0, 2.0, 0.0),
            )
            .unwrap();
        world.start_match().unwrap();

        let bytes = world.serialize_world().unwrap();
        let mut ws: WorldSnapshot = bincode::deserialize(&bytes).unwrap();
        for id in [masher, passive] {
            let p = ws.players.get_mut(&id).unwrap();
            p.stun_timer = 2.0;
            p.state = BMPlayerState::Stunned;
        }
        let mut world = BMWorld::restore_world(&bincode::serialize(&ws).unwrap()).unwrap();

        for seq in 1..=5 {
            let mut input = ClientInput::new(masher, seq, 0);
            input.flags = BMInputFlags::MASH;
            world.step(vec![input]).unwrap();
        }

        let after_bytes = world.serialize_world().unwrap();
        let after_ws: WorldSnapshot = bincode::deserialize(&after_bytes).unwrap();
        let masher_stun = after_ws.players[&masher].stun_timer;
        let passive_stun = after_ws.players[&passive].stun_timer;
        // 5 mash inputs * 0.12 = 0.60s reduction (or already recovered to 0.0)
        assert!(
            masher_stun + 0.5 < passive_stun,
            "Mashing while stunned must reduce stun_timer significantly faster (masher={masher_stun}, passive={passive_stun})"
        );
    }

    // 3. Freeze mashing
    {
        let mut world = make_world(303);
        let masher = Uuid::new_v4();
        let passive = Uuid::new_v4();
        world
            .add_player(
                masher,
                "A".into(),
                "bo".into(),
                false,
                Vector3::new(-2.0, 2.0, 0.0),
            )
            .unwrap();
        world
            .add_player(
                passive,
                "B".into(),
                "bo".into(),
                false,
                Vector3::new(2.0, 2.0, 0.0),
            )
            .unwrap();
        world.start_match().unwrap();

        let bytes = world.serialize_world().unwrap();
        let mut ws: WorldSnapshot = bincode::deserialize(&bytes).unwrap();
        for id in [masher, passive] {
            let p = ws.players.get_mut(&id).unwrap();
            p.freeze_timer = 2.5;
            p.stun_timer = 2.5;
            p.state = BMPlayerState::Stunned;
        }
        let mut world = BMWorld::restore_world(&bincode::serialize(&ws).unwrap()).unwrap();

        for seq in 1..=5 {
            let mut input = ClientInput::new(masher, seq, 0);
            input.flags = BMInputFlags::MASH;
            world.step(vec![input]).unwrap();
        }

        let after_bytes = world.serialize_world().unwrap();
        let after_ws: WorldSnapshot = bincode::deserialize(&after_bytes).unwrap();
        let masher_freeze = after_ws.players[&masher].freeze_timer;
        let passive_freeze = after_ws.players[&passive].freeze_timer;
        // 5 mash inputs * 0.14 = 0.70s reduction vs passive
        assert!(
            masher_freeze + 0.6 < passive_freeze,
            "Mashing while frozen must reduce freeze_timer significantly faster (masher={masher_freeze}, passive={passive_freeze})"
        );
    }
}
