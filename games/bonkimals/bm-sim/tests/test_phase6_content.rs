use bm_sim::modes::MutatorConfig;

#[test]
fn mutator_config_defaults_are_neutral() {
    let cfg = MutatorConfig::default();
    assert!(!cfg.no_weapons);
    assert!(!cfg.one_hit_ko);
    assert!(!cfg.drunk_mode);
    assert!(!cfg.reverse_controls);
    assert!(!cfg.insta_kill);
    assert!(!cfg.low_gravity);
    assert!(!cfg.friendly_fire);
    assert_eq!(cfg.dizzy_multiplier(), 1.0);
    assert_eq!(cfg.gravity_scale(), 1.0);
    assert_eq!(cfg.apply_input_transform(0.5, -0.25, 10), (0.5, -0.25));
}

#[test]
fn mutator_one_hit_ko_and_low_gravity_multipliers() {
    let cfg = MutatorConfig {
        one_hit_ko: true,
        low_gravity: true,
        ..Default::default()
    };
    assert!(cfg.dizzy_multiplier() >= 10.0);
    assert!(cfg.gravity_scale() < 0.5);
}

#[test]
fn mutator_reverse_controls_and_drunk_mode_deterministic() {
    let rev = MutatorConfig {
        reverse_controls: true,
        ..Default::default()
    };
    assert_eq!(rev.apply_input_transform(0.8, -0.4, 0), (-0.8, 0.4));

    let drunk = MutatorConfig {
        drunk_mode: true,
        ..Default::default()
    };
    let a = drunk.apply_input_transform(1.0, 0.0, 20);
    let b = drunk.apply_input_transform(1.0, 0.0, 20);
    assert_eq!(a, b, "drunk_mode must be deterministic for same tick");
    assert!(
        a.1.abs() > 0.05,
        "drunk_mode should introduce lateral wobble"
    );
}

#[test]
fn phase6_new_maps_parse_and_cover_all_7_new_hazards() {
    let map_files = [
        include_str!("../../maps/laser_toy_foundry.json"),
        include_str!("../../maps/clockwork_pendulum_tower.json"),
        include_str!("../../maps/slippery_ice_breaker.json"),
        include_str!("../../maps/sky_trampoline_circus.json"),
    ];
    let mut seen_hazards = std::collections::HashSet::new();
    for raw in map_files {
        let v: serde_json::Value = serde_json::from_str(raw).expect("valid map json");
        assert!(v["id"].as_str().is_some());
        assert!(v["arena"]["half_extents"].as_array().unwrap().len() == 3);
        assert!(v["spawn_points"].as_array().unwrap().len() >= 8);
        for h in v["hazards"].as_array().unwrap() {
            if let Some(t) = h["type"].as_str() {
                seen_hazards.insert(t.to_string());
            }
        }
    }
    for required in [
        "laser",
        "crusher",
        "pendulum",
        "rotating_blade",
        "fire",
        "oil_slick",
        "trampoline",
    ] {
        assert!(
            seen_hazards.contains(required),
            "new maps must cover hazard: {required}"
        );
    }
}
