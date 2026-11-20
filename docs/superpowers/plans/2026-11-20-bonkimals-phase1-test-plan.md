# Bonkimals Test Implementation Plan — Phase 1: Physics & Animation Foundation

> **Scope:** Tests for critical gaps identified in `docs/BONKIMALS_VS_PARTY_ANIMALS_IMPROVEMENT_PLAN.md` Phase 1
> **Approach:** Strict TDD — each test written first, seen failing, then minimal implementation
> **Target:** `games/bonkimals/bm-sim/` (core simulation) + `games/bonkimals/bm-protocol/` (types)

---

## Test File Structure

```
games/bonkimals/bm-sim/tests/
├── phase1_physics_foundation/
│   ├── test_rig_expansion.rs           # 28-bone rig (clavicles, fingers, tail, ears, spine segments)
│   ├── test_soft_joint_limits.rs       # Per-DOF spring-damper, soft limits
│   ├── test_foot_ik.rs                 # 2-raycast/foot, procedural walk/run blend
│   ├── test_hit_pause.rs               # 80ms global time dilation + screenshake event
│   ├── test_directional_hit_reacts.rs  # 8 hit reaction types from hit normal
│   ├── test_self_collision.rs          # Capsule self-collision on all bones
│   ├── test_coyote_time.rs             # 120ms coyote time after leaving ground
│   ├── test_jump_buffer.rs             # 100ms jump input buffer
│   ├── test_variable_jump.rs           # Hold jump → 2× tap height
│   └── test_crouch_state.rs            # BMPlayerState::Crouching + reduced capsule
├── phase2_combat_depth/
│   ├── test_combo_system.rs            # 3-hit chains per weapon
│   ├── test_weapon_movesets.rs         # Weapon-specific clips + JSON moveset data
│   ├── test_grab_pummel.rs             # Rapid weak hits while holding
│   ├── test_throw_directions.rs        # 4-direction throws (F/B/U/D)
│   ├── test_perfect_parry.rs           # 150ms window → attacker stun + pushback
│   ├── test_stamina_exhaustion.rs      # Exhaustion state + heavy breathing anim
│   ├── test_weapon_throw_physics.rs    # Projectile arcs + throw release physics
│   └── test_friendly_fire.rs           # Toggle + team outline event
├── phase3_content/
│   ├── test_new_maps.rs                # 8 maps: vertical, moving platforms, vehicles
│   ├── test_new_hazards.rs             # 7 hazards: lasers, crushers, pendulums, etc.
│   ├── test_seasonal_events.rs         # Map skins, limited-time modes, cosmetics
│   └── test_custom_mutators.rs         # No weapons, one-hit, drunk, reverse, insta-kill
├── phase4_customization/
│   ├── test_plushie_roster.rs          # 8 base + unique stats per type
│   ├── test_costume_system.rs          # Head/body/accessory slots, rarity, preview
│   ├── test_emote_wheel.rs             # 12 slots, unlockable, preview
│   ├── test_battle_pass.rs             # Seasonal, 100 tiers, free/premium tracks
│   └── test_currency_shop.rs           # Earned/premium currency, daily/weekly challenges
├── phase5_networking_polish/
│   ├── test_delta_compression.rs       # Delta snapshots + interest management
│   ├── test_server_rewind.rs           # Input log + deterministic re-sim
│   ├── test_dedicated_server.rs        # Separate binary + WebRTC TURN relay
│   ├── test_host_migration_state.rs    # State transfer (seed + player states)
│   ├── test_replay_system.rs           # Seed + input log → replay viewer
│   ├── test_audio_system.rs            # Footsteps, impacts, voice, adaptive music
│   ├── test_vfx_system.rs              # Hit sparks, trails, screen shake, post-process
│   └── test_camera_system.rs           # Dynamic FOV, shake, look-ahead, smooth follow
└── phase6_accessibility/
    ├── test_gamepad_support.rs         # SDL/Gamepad API, presets, full remap
    ├── test_keyboard_remap.rs          # Settings UI
    ├── test_colorblind_shaders.rs      # 3 types + custom
    ├── test_ui_scale.rs                # Slider, text size
    ├── test_one_button_mode.rs         # Auto-jump/grab
    └── test_localization.rs            # 12 languages, i18n pipeline
```

---

## Phase 1 Test Specifications (Critical — Implement First)

### 1. `test_rig_expansion.rs` — 28-Bone Rig

**Target files:** `ragdoll.rs`, `bm-protocol/src/lib.rs`, `pose_library.rs`

```rust
// Test: Rig has 28 bones in canonical order matching Party Animals topology
#[test]
fn rig_has_28_bones_canonical_order() {
    let rig = create_test_rig();
    assert_eq!(rig.bones.len(), 28);
    assert_eq!(rig.colliders.len(), 28);
    assert_eq!(rig.joints.len(), 27); // n-1 joints
}

// Test: Bone indices match Party Animals specification
#[test]
fn bone_indices_match_party_animals_spec() {
    // 0: Pelvis, 1: Spine_01, 2: Spine_02, 3: Spine_03, 4: Neck, 5: Head
    // 6: Clavicle_L, 7: UpperArm_L, 8: Forearm_L, 9: Hand_L, 10-14: Finger_01_L (×5)
    // 15-19: Finger_02_L (×5), 20: Clavicle_R, 21: UpperArm_R, 22: Forearm_R
    // 23: Hand_R, 24-28: Finger_01_R (×5), 29-33: Finger_02_R (×5)
    // 34: Thigh_L, 35: Shin_L, 36: Foot_L, 37: Toe_L
    // 38: Thigh_R, 39: Shin_R, 40: Foot_R, 41: Toe_R
    // 42: Tail_01, 43: Tail_02, 44: Ear_L, 45: Ear_R
    // Total: 46 bones (Party Animals full) — we target 28 (no finger segments)
    
    let rig = create_test_rig();
    assert_eq!(bone_idx::PELVIS, 0);
    assert_eq!(bone_idx::SPINE_01, 1);
    assert_eq!(bone_idx::SPINE_02, 2);
    assert_eq!(bone_idx::SPINE_03, 3);
    assert_eq!(bone_idx::NECK, 4);
    assert_eq!(bone_idx::HEAD, 5);
    assert_eq!(bone_idx::CLAVICLE_L, 6);
    assert_eq!(bone_idx::UPPER_ARM_L, 7);
    assert_eq!(bone_idx::FOREARM_L, 8);
    assert_eq!(bone_idx::HAND_L, 9);
    assert_eq!(bone_idx::CLAVICLE_R, 10);
    assert_eq!(bone_idx::UPPER_ARM_R, 11);
    assert_eq!(bone_idx::FOREARM_R, 12);
    assert_eq!(bone_idx::HAND_R, 13);
    assert_eq!(bone_idx::THIGH_L, 14);
    assert_eq!(bone_idx::SHIN_L, 15);
    assert_eq!(bone_idx::FOOT_L, 16);
    assert_eq!(bone_idx::TOE_L, 17);
    assert_eq!(bone_idx::THIGH_R, 18);
    assert_eq!(bone_idx::SHIN_R, 19);
    assert_eq!(bone_idx::FOOT_R, 20);
    assert_eq!(bone_idx::TOE_R, 21);
    assert_eq!(bone_idx::TAIL_01, 22);
    assert_eq!(bone_idx::TAIL_02, 23);
    assert_eq!(bone_idx::EAR_L, 24);
    assert_eq!(bone_idx::EAR_R, 25);
    // 26-27: Reserved for future finger bones
    assert_eq!(RIG_BONE_COUNT, 28);
}

// Test: REST_OFFSZETS array has 28 entries with anatomically correct offsets
#[test]
fn rest_offsets_28_entries_anatomically_correct() {
    assert_eq!(REST_OFFSETS.len(), 28);
    // Pelvis at origin
    assert_eq!(REST_OFFSETS[bone_idx::PELVIS], Vector3::zeros());
    // Spine segments ascending
    assert!(REST_OFFSETS[bone_idx::SPINE_01].y > 0.0);
    assert!(REST_OFFSETS[bone_idx::SPINE_02].y > REST_OFFSETS[bone_idx::SPINE_01].y);
    assert!(REST_OFFSETS[bone_idx::SPINE_03].y > REST_OFFSETS[bone_idx::SPINE_02].y);
    // Neck above spine
    assert!(REST_OFFSETS[bone_idx::NECK].y > REST_OFFSETS[bone_idx::SPINE_03].y);
    // Head above neck
    assert!(REST_OFFSETS[bone_idx::HEAD].y > REST_OFFSETS[bone_idx::NECK].y);
    // Clavicles offset laterally from upper chest
    assert!(REST_OFFSETS[bone_idx::CLAVICLE_L].x < -0.1);
    assert!(REST_OFFSETS[bone_idx::CLAVICLE_R].x > 0.1);
    // ... etc for all 28 bones
}

// Test: JOINT_ANCHORS has 27 entries connecting all 28 bones
#[test]
fn joint_anchors_27_entries_connect_all_bones() {
    assert_eq!(JOINT_ANCHORS.len(), 27);
    // Each joint connects consecutive bones in hierarchy
    // Verify parent-child relationships match anatomy
}
```

### 2. `test_soft_joint_limits.rs` — Per-DOF Spring-Damper

**Target files:** `ragdoll.rs` (RigBuilder::create_with_slot), `RigHandles`

```rust
// Test: Each spherical joint has configurable spring-damper per DOF
#[test]
fn spherical_joints_have_per_dof_spring_damper() {
    let rig = create_test_rig();
    let joint = get_joint(&rig, joint_idx::SHOULDER_L);
    
    // Verify motor model is AccelerationBased for all 3 axes
    for axis in [JointAxis::AngX, JointAxis::AngY, JointAxis::AngZ] {
        assert_eq!(joint.data.motor_model(axis), MotorModel::AccelerationBased);
    }
    
    // Verify stiffness/damping/max_force can be set per axis
    joint.data.set_motor_position(JointAxis::AngX, 0.5, 50.0, 10.0);
    joint.data.set_motor_max_force(JointAxis::AngX, 20.0);
    assert_eq!(joint.data.motor_max_force(JointAxis::AngX), 20.0);
}

// Test: Soft limits (limit stiffness/damping) distinct from hard limits
#[test]
fn soft_limits_distinct_from_hard_limits() {
    let rig = create_test_rig();
    let joint = get_joint(&rig, joint_idx::ELBOW_L);
    
    // Hard limits (joint range)
    let (hard_min, hard_max) = joint.data.limits(JointAxis::AngX);
    assert_eq!(hard_min, 0.0);
    assert_eq!(hard_max, ELBOW_KNEE_MAX_RAD);
    
    // Soft limits should be configurable inside hard limits
    // Implementation: motor stiffness increases near limits
}

// Test: Per-joint spring tuning (different values per joint type)
#[test]
fn per_joint_spring_tuning() {
    let rig = create_test_rig();
    
    // Spine: stiff upright, low damping
    let spine_joint = get_joint(&rig, joint_idx::SPINE);
    assert_eq!(spine_joint.data.motor_stiffness(JointAxis::AngY), 60.0);
    assert_eq!(spine_joint.data.motor_damping(JointAxis::AngY), 5.0);
    
    // Shoulder: loose, high damping for floppy arms
    let shoulder_joint = get_joint(&rig, joint_idx::SHOULDER_L);
    assert_eq!(shoulder_joint.data.motor_stiffness(JointAxis::AngX), 20.0);
    assert_eq!(shoulder_joint.data.motor_damping(JointAxis::AngX), 15.0);
    
    // Knee: very stiff extension, soft flexion
    let knee_joint = get_joint(&rig, joint_idx::KNEE_L);
    assert_eq!(knee_joint.data.motor_stiffness(JointAxis::AngX), 80.0);
}
```

### 3. `test_foot_ik.rs` — 2-Raycast/Foot + Procedural Blend

**Target files:** `ragdoll.rs` (new `compute_foot_ik`), `lib.rs` (tick loop), `pose_library.rs`

```rust
// Test: Foot IK computes target position from 2 raycasts (heel + toe)
#[test]
fn foot_ik_two_raycasts_per_foot() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);
    
    // Setup: player standing on flat ground
    let ground_y = 0.0;
    let foot_pos = world.get_foot_position(player_id, Foot::Left);
    
    // Raycast from heel (ankle - 0.1m down)
    let heel_ray = Ray::new(
        foot_pos + Vector3::new(0.0, 0.15, 0.07),
        Vector3::new(0.0, -1.0, 0.0)
    );
    // Raycast from toe (ankle - 0.1m down + forward)
    let toe_ray = Ray::new(
        foot_pos + Vector3::new(0.0, 0.15, -0.07),
        Vector3::new(0.0, -1.0, 0.0)
    );
    
    let ik_result = compute_foot_ik(&world, player_id, Foot::Left);
    
    // Target position = average of two hit points
    let expected_target = (heel_ray.hit_point + toe_ray.hit_point) * 0.5;
    assert!((ik_result.target_position - expected_target).magnitude() < 0.01);
    
    // Target rotation aligns with ground normal
    assert!((ik_result.target_rotation * Vector3::y_axis() - ground_normal).magnitude() < 0.01);
}

// Test: Foot IK disabled when foot not near ground (airborne)
#[test]
fn foot_ik_disabled_when_airborne() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);
    
    // Launch player into air
    launch_player(&mut world, player_id, Vector3::new(0.0, 10.0, 0.0));
    world.step(0.1); // 0.1s in air
    
    let ik_result = compute_foot_ik(&world, player_id, Foot::Left);
    assert!(!ik_result.enabled);
    assert_eq!(ik_result.target_position, Vector3::zeros());
}

// Test: Procedural walk/run blend tree (speed × direction 2D blend)
#[test]
fn procedural_walk_run_blend_tree() {
    let mut player = create_test_player_physics();
    
    // At 0 speed: idle
    let pose = compute_locomotion_pose(&player, 0.0, 0.0, true);
    assert_eq!(pose.clip, ClipId::Idle);
    
    // At 2.0 m/s: walk (33% of MOVE_SPEED=6.0)
    let pose = compute_locomotion_pose(&player, 2.0, 0.0, true);
    assert_eq!(pose.clip, ClipId::Walk);
    assert!(pose.blend_weight > 0.0 && pose.blend_weight < 1.0);
    
    // At 5.0 m/s: run (83% of MOVE_SPEED)
    let pose = compute_locomotion_pose(&player, 5.0, 0.0, true);
    assert_eq!(pose.clip, ClipId::Run);
    
    // At 6.0+ m/s: sprint
    let pose = compute_locomotion_pose(&player, 7.0, 0.0, true);
    assert_eq!(pose.clip, ClipId::Sprint);
    
    // Directional blend: strafing left/right blends different clips
    let pose_fwd = compute_locomotion_pose(&player, 4.0, 0.0, true);
    let pose_left = compute_locomotion_pose(&player, 4.0, -std::f32::consts::FRAC_PI_2, true);
    let pose_right = compute_locomotion_pose(&player, 4.0, std::f32::consts::FRAC_PI_2, true);
    assert_ne!(pose_fwd.clip, pose_left.clip); // Different directional variants
    assert_ne!(pose_fwd.clip, pose_right.clip);
}

// Test: Limb phase offsets (left/right legs 180° out of phase)
#[test]
fn limb_phase_offsets_180_degrees() {
    let mut player = create_test_player_physics();
    player.anim_time = 0.0;
    
    let pose_t0 = compute_locomotion_pose(&player, 4.0, 0.0, true);
    player.anim_time = std::f32::consts::PI / 7.5; // Half cycle at 7.5 rad/s
    let pose_t1 = compute_locomotion_pose(&player, 4.0, 0.0, true);
    
    // Left knee at t0 ≈ Right knee at t1 (180° phase offset)
    assert!((pose_t0.knee_l - pose_t1.knee_r).abs() < 0.1);
    assert!((pose_t0.knee_r - pose_t1.knee_l).abs() < 0.1);
}
```

### 4. `test_hit_pause.rs` — 80ms Global Time Dilation + Screenshake

**Target files:** `lib.rs` (BMWorld::tick), `match_actor.rs` (broadcast), `bm-protocol` (SimEvent::HitPause)

```rust
// Test: Hit pause triggers 80ms global time dilation on impact
#[test]
fn hit_pause_80ms_global_time_dilation() {
    let mut world = create_test_world_with_two_players();
    let attacker = world.player_ids[0];
    let victim = world.player_ids[1];
    
    // Attacker slaps victim
    let input = ClientInput::new(attacker, 1, 1);
    input.flags = BMInputFlags::SLAP;
    input.look_yaw = 0.0; // Facing victim
    world.process_input(attacker, &input).unwrap();
    
    // Step simulation to impact frame
    world.tick();
    
    // Verify hit pause event emitted
    let events = world.drain_events();
    let hit_pause = events.iter().find(|e| matches!(e, SimEvent::HitPause { .. }));
    assert!(hit_pause.is_some());
    
    // Verify duration = 80ms (4.8 ticks at 60Hz)
    if let SimEvent::HitPause { duration_ms, .. } = hit_pause.unwrap() {
        assert_eq!(*duration_ms, 80.0);
    }
    
    // Verify global time dilation: next 4-5 ticks use reduced dt
    let original_dt = FIXED_TIMESTEP;
    for _ in 0..5 {
        world.tick();
        assert!(world.current_dt() < original_dt); // Time dilated
    }
    
    // After 80ms, dt returns to normal
    for _ in 0..10 {
        world.tick();
    }
    assert_eq!(world.current_dt(), FIXED_TIMESTEP);
}

// Test: Screenshake event broadcast with intensity/duration
#[test]
fn screenshake_event_broadcast_on_impact() {
    let mut world = create_test_world_with_two_players();
    let attacker = world.player_ids[0];
    let victim = world.player_ids[1];
    
    // Heavy impact (charged slap)
    let input = ClientInput::new(attacker, 1, 1);
    input.flags = BMInputFlags::SLAP | BMInputFlags::CHARGED_SLAP;
    world.process_input(attacker, &input).unwrap();
    world.tick();
    
    let events = world.drain_events();
    let screenshake = events.iter().find(|e| matches!(e, SimEvent::ScreenShake { .. }));
    assert!(screenshake.is_some());
    
    if let SimEvent::ScreenShake { intensity, duration_ms, falloff } = screenshake.unwrap() {
        assert!(*intensity > 0.5); // Charged slap = high intensity
        assert_eq!(*duration_ms, 200.0); // 200ms shake
        assert!(*falloff > 0.0);
    }
}

// Test: Hit pause affects ALL players (global), not just victim
#[test]
fn hit_pause_global_affects_all_players() {
    let mut world = create_test_world_with_four_players();
    let attacker = world.player_ids[0];
    let victim = world.player_ids[1];
    let bystander1 = world.player_ids[2];
    let bystander2 = world.player_ids[3];
    
    // Record positions before hit
    let pos_before = world.get_all_positions();
    
    // Trigger hit pause
    let input = ClientInput::new(attacker, 1, 1);
    input.flags = BMInputFlags::SLAP;
    world.process_input(attacker, &input).unwrap();
    world.tick(); // Impact frame
    world.tick(); // During hit pause
    
    let pos_during = world.get_all_positions();
    
    // ALL players should have moved less than normal (time dilated)
    for (id, pos_before) in pos_before {
        let pos_during = pos_during[&id];
        let movement = (pos_during - pos_before).magnitude();
        // Normal movement per tick ≈ 0.1m, during hit pause ≈ 0.02m
        assert!(movement < 0.05, "Player {} moved too much during hit pause", id);
    }
}
```

### 5. `test_directional_hit_reacts.rs` — 8 Hit Reaction Types

**Target files:** `lib.rs` (handle_combat_input), `ragdoll.rs` (apply_rig_impulse), `bm-protocol` (BMPlayerState)

```rust
// Test: Hit reaction type determined by hit normal relative to victim facing
#[test]
fn hit_reaction_from_hit_normal() {
    let mut world = create_test_world_with_two_players();
    let attacker = world.player_ids[0];
    let victim = world.player_ids[1];
    
    // Position attacker behind victim
    world.set_player_position(attacker, Vector3::new(0.0, 1.0, 2.0));
    world.set_player_position(victim, Vector3::new(0.0, 1.0, 0.0));
    world.set_player_rotation(victim, 0.0); // Facing +Z
    
    // Attacker slaps forward (hit normal = -Z = from front)
    let input = ClientInput::new(attacker, 1, 1);
    input.flags = BMInputFlags::SLAP;
    input.look_yaw = std::f32::consts::PI; // Facing -Z
    world.process_input(attacker, &input).unwrap();
    world.tick();
    
    // Victim should enter FlinchFront (hit from front)
    let victim_state = world.get_player_state(victim);
    assert_eq!(victim_state, BMPlayerState::FlinchFront);
    
    // Test all 8 directions
    let test_cases = vec![
        (0.0, BMPlayerState::FlinchBack),      // Hit from back (attacker at -Z)
        (std::f32::consts::PI, BMPlayerState::FlinchFront), // Hit from front
        (std::f32::consts::FRAC_PI_2, BMPlayerState::FlinchLeft), // Hit from left
        (-std::f32::consts::FRAC_PI_2, BMPlayerState::FlinchRight), // Hit from right
        // Diagonals
        (std::f32::consts::FRAC_PI_4, BMPlayerState::FlinchBackLeft),
        (3.0 * std::f32::consts::FRAC_PI_4, BMPlayerState::FlinchFrontLeft),
        (-std::f32::consts::FRAC_PI_4, BMPlayerState::FlinchBackRight),
        (-3.0 * std::f32::consts::FRAC_PI_4, BMPlayerState::FlinchFrontRight),
    ];
    
    for (attacker_yaw, expected_state) in test_cases {
        world.reset_player(victim);
        world.set_player_rotation(attacker, attacker_yaw);
        
        let input = ClientInput::new(attacker, 1, 1);
        input.flags = BMInputFlags::SLAP;
        input.look_yaw = attacker_yaw;
        world.process_input(attacker, &input).unwrap();
        world.tick();
        
        assert_eq!(world.get_player_state(victim), expected_state);
    }
}

// Test: Launch velocity scales with hit normal × impulse
#[test]
fn launch_velocity_from_hit_normal() {
    let mut world = create_test_world_with_two_players();
    let attacker = world.player_ids[0];
    let victim = world.player_ids[1];
    
    world.set_player_position(attacker, Vector3::new(0.0, 1.0, 2.0));
    world.set_player_position(victim, Vector3::new(0.0, 1.0, 0.0));
    
    let input = ClientInput::new(attacker, 1, 1);
    input.flags = BMInputFlags::SLAP;
    input.look_yaw = std::f32::consts::PI; // Hit from front → launch backward
    world.process_input(attacker, &input).unwrap();
    world.tick();
    
    let victim_vel = world.get_player_velocity(victim);
    // Should have strong -Z component (backward launch)
    assert!(victim_vel.z < -5.0);
    // Upward component from lift_y
    assert!(victim_vel.y > 2.0);
    // Minimal X
    assert!(victim_vel.x.abs() < 1.0);
}

// Test: Wall splat when launched into wall
#[test]
fn wall_splat_on_wall_collision_during_launch() {
    let mut world = create_test_world_with_walls();
    let attacker = world.player_ids[0];
    let victim = world.player_ids[1];
    
    // Position victim near wall
    world.set_player_position(victim, Vector3::new(5.5, 1.0, 0.0)); // Near +X wall at 6.0
    world.set_player_position(attacker, Vector3::new(3.0, 1.0, 0.0));
    
    // Launch victim toward wall
    let input = ClientInput::new(attacker, 1, 1);
    input.flags = BMInputFlags::SLAP;
    input.look_yaw = 0.0; // +Z, but victim at wall so launch hits wall
    world.process_input(attacker, &input).unwrap();
    
    // Simulate until wall collision
    for _ in 0..10 {
        world.tick();
        if world.get_player_state(victim) == BMPlayerState::WallSplat {
            break;
        }
    }
    
    assert_eq!(world.get_player_state(victim), BMPlayerState::WallSplat);
    // Wall splat: stuck to wall, slow slide down
    let vel = world.get_player_velocity(victim);
    assert!(vel.y < -0.5 && vel.y > -2.0); // Slow slide down
    assert!(vel.x.abs() < 0.1); // Stuck to wall
}

// Test: Ground bounce when launched downward into floor
#[test]
fn ground_bounce_on_floor_impact() {
    let mut world = create_test_world_with_two_players();
    let attacker = world.player_ids[0];
    let victim = world.player_ids[1];
    
    // Launch victim downward (from above)
    world.set_player_position(attacker, Vector3::new(0.0, 3.0, 0.0));
    world.set_player_position(victim, Vector3::new(0.0, 1.0, 0.0));
    
    let input = ClientInput::new(attacker, 1, 1);
    input.flags = BMInputFlags::SLAP;
    input.look_yaw = -std::f32::consts::FRAC_PI_2; // Downward hit
    world.process_input(attacker, &input).unwrap();
    
    for _ in 0..15 {
        world.tick();
        if world.get_player_state(victim) == BMPlayerState::GroundBounce {
            break;
        }
    }
    
    assert_eq!(world.get_player_state(victim), BMPlayerState::GroundBounce);
    // Ground bounce: upward velocity after floor impact
    let vel = world.get_player_velocity(victim);
    assert!(vel.y > 3.0); // Bounce up
}
```

### 6. `test_self_collision.rs` — Capsule Self-Collision

**Target files:** `ragdoll.rs` (RigBuilder::create_with_slot), `RigHandles::set_collision_enabled`

```rust
// Test: All 28 bones have self-collision enabled (collide with own rig)
#[test]
fn all_bones_have_self_collision() {
    let rig = create_test_rig();
    
    for (idx, &ch) in rig.colliders.iter().enumerate() {
        let collider = get_collider(ch);
        // Self-collision: collides with same group (player's own rig)
        let groups = collider.collision_groups();
        // Should be in player group, and filter INCLUDES player group
        assert!(groups.memberships.contains(player_group));
        assert!(groups.filters.contains(player_group));
    }
}

// Test: Limbs don't interpenetrate torso during ragdoll
#[test]
fn limbs_dont_interpenetrate_torso_in_ragdoll() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);
    
    // Force ragdoll state
    world.set_player_state(player_id, BMPlayerState::Ragdoll);
    world.set_muscle_strength(player_id, 0.0); // Limp
    
    // Apply large impulse to flail limbs
    world.apply_impulse_to_pelvis(player_id, Vector3::new(50.0, 20.0, 0.0));
    
    // Simulate
    for _ in 0..60 { // 1 second
        world.tick();
    }
    
    // Check no bone interpenetration (distance > sum of radii)
    let positions = world.get_all_bone_positions(player_id);
    let radii = get_bone_radii();
    
    for i in 0..28 {
        for j in (i+1)..28 {
            // Skip connected bones (joints allow overlap at anchor)
            if bones_connected(i, j) { continue; }
            
            let dist = (positions[i] - positions[j]).magnitude();
            let min_dist = radii[i] + radii[j] - 0.01; // Small tolerance
            assert!(dist >= min_dist, "Bones {} and {} interpenetrating: dist={:.3}, min={:.3}", i, j, dist, min_dist);
        }
    }
}

// Test: Self-collision can be toggled (for ghost/eliminated state)
#[test]
fn self_collision_toggle_for_ghost_state() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);
    
    // Alive: self-collision ON
    assert!(world.get_self_collision_enabled(player_id));
    
    // Eliminated: self-collision OFF (fall through world)
    world.set_player_state(player_id, BMPlayerState::Eliminated);
    assert!(!world.get_self_collision_enabled(player_id));
    
    // Ghost: self-collision OFF
    world.set_player_state(player_id, BMPlayerState::Ghost);
    assert!(!world.get_self_collision_enabled(player_id));
    
    // Revived: self-collision ON
    world.set_player_state(player_id, BMPlayerState::Idle);
    world.set_muscle_strength(player_id, 1.0);
    assert!(world.get_self_collision_enabled(player_id));
}
```

### 7. `test_coyote_time.rs` — 120ms Coyote Time

**Target files:** `lib.rs` (process_input jump logic), `PlayerPhysics` (jump_cooldown, is_grounded)

```rust
// Test: Jump allowed within 120ms after leaving ground (coyote time)
#[test]
fn coyote_time_120ms_after_leaving_ground() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);
    
    // Player on ground
    assert!(world.is_player_grounded(player_id).unwrap());
    
    // Walk off edge (simulated by setting is_grounded=false)
    world.set_player_grounded(player_id, false);
    world.set_player_position(player_id, Vector3::new(0.0, 2.0, 0.0)); // In air
    
    // Immediately try to jump (tick 0 = 0ms after leaving ground)
    let input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();
    world.tick();
    
    // Should jump successfully (coyote time active)
    assert!(!world.is_player_grounded(player_id).unwrap());
    let vel = world.get_player_velocity(player_id);
    assert!(vel.y > 5.0); // Jump impulse applied
    
    // Test at 100ms (still within 120ms)
    world.reset_player(player_id);
    world.set_player_grounded(player_id, false);
    for _ in 0..6 { world.tick(); } // 6 ticks = 100ms
    
    let input = ClientInput::new(player_id, 2, 7);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();
    world.tick();
    
    let vel = world.get_player_velocity(player_id);
    assert!(vel.y > 5.0); // Still jumps
    
    // Test at 150ms (outside 120ms)
    world.reset_player(player_id);
    world.set_player_grounded(player_id, false);
    for _ in 0..9 { world.tick(); } // 9 ticks = 150ms
    
    let input = ClientInput::new(player_id, 3, 10);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();
    world.tick();
    
    let vel = world.get_player_velocity(player_id);
    assert!(vel.y < 1.0); // No jump - coyote time expired
}

// Test: Coyote time resets on landing
#[test]
fn coyote_time_resets_on_landing() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);
    
    // Jump, land, immediately walk off edge again
    let input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();
    
    // Simulate jump arc
    for _ in 0..30 { world.tick(); }
    
    // Land
    world.set_player_grounded(player_id, true);
    world.tick();
    
    // Walk off edge immediately
    world.set_player_grounded(player_id, false);
    
    // Should have full 120ms coyote time again
    for _ in 0..6 { world.tick(); } // 100ms
    let input = ClientInput::new(player_id, 2, 40);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();
    world.tick();
    
    let vel = world.get_player_velocity(player_id);
    assert!(vel.y > 5.0); // Jump works
}
```

### 8. `test_jump_buffer.rs` — 100ms Jump Input Buffer

**Target files:** `lib.rs` (process_input), `PlayerPhysics` (jump_buffer_timer)

```rust
// Test: Jump input buffered for 100ms before landing
#[test]
fn jump_buffer_100ms_before_landing() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);
    
    // Player in air (just jumped)
    let input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();
    world.tick();
    
    // At tick 10 (167ms), press jump again (buffer it)
    for _ in 0..9 { world.tick(); }
    let input = ClientInput::new(player_id, 2, 11);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();
    
    // Continue falling
    for _ in 0..15 { world.tick(); }
    
    // Land at tick ~26
    world.set_player_grounded(player_id, true);
    world.tick();
    
    // Should auto-jump on landing (buffer consumed)
    let vel = world.get_player_velocity(player_id);
    assert!(vel.y > 5.0); // Jump impulse applied on landing
    
    // Buffer should be cleared
    assert_eq!(world.get_jump_buffer_timer(player_id), 0.0);
}

// Test: Jump buffer expires after 100ms if no landing
#[test]
fn jump_buffer_expires_after_100ms() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);
    
    // In air, press jump
    let input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();
    world.tick();
    
    // Buffer jump at tick 5
    for _ in 0..4 { world.tick(); }
    let input = ClientInput::new(player_id, 2, 6);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();
    
    // Wait 120ms (buffer should expire at 100ms)
    for _ in 0..8 { world.tick(); } // 8 ticks = 133ms total
    
    // Land now
    world.set_player_grounded(player_id, true);
    world.tick();
    
    // Should NOT auto-jump (buffer expired)
    let vel = world.get_player_velocity(player_id);
    assert!(vel.y < 1.0); // No jump
}
```

### 9. `test_variable_jump.rs` — Hold Jump → 2× Tap Height

**Target files:** `lib.rs` (process_input jump logic), `PlayerPhysics` (jump_hold_timer)

```rust
// Test: Tap jump = base height, hold jump = up to 2× height
#[test]
fn variable_jump_height_tap_vs_hold() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);
    
    // Tap jump (release immediately)
    let input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();
    world.tick();
    
    // Release jump next tick
    let input = ClientInput::new(player_id, 2, 2);
    input.flags = BMInputFlags::NONE;
    world.process_input(player_id, &input).unwrap();
    
    // Simulate to apex
    let mut max_height_tap = 0.0;
    for _ in 0..40 {
        world.tick();
        let pos = world.get_player_position(player_id);
        max_height_tap = max_height_tap.max(pos.y);
    }
    
    // Hold jump (hold for 10 ticks = 167ms)
    world.reset_player(player_id);
    let input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();
    world.tick();
    
    for _ in 0..10 {
        let input = ClientInput::new(player_id, 2, 2);
        input.flags = BMInputFlags::JUMP; // Hold
        world.process_input(player_id, &input).unwrap();
        world.tick();
    }
    
    // Release
    let input = ClientInput::new(player_id, 12, 12);
    input.flags = BMInputFlags::NONE;
    world.process_input(player_id, &input).unwrap();
    
    let mut max_height_hold = 0.0;
    for _ in 0..40 {
        world.tick();
        let pos = world.get_player_position(player_id);
        max_height_hold = max_height_hold.max(pos.y);
    }
    
    // Hold height should be 1.5-2.0× tap height
    let ratio = max_height_hold / max_height_tap;
    assert!(ratio >= 1.5 && ratio <= 2.0, "Hold/tap ratio = {:.2}, expected 1.5-2.0", ratio);
}

// Test: Maximum hold time capped (prevent infinite jump)
#[test]
fn max_hold_time_capped() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);
    
    // Hold jump for 1 second (60 ticks)
    let input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();
    world.tick();
    
    for _ in 0..60 {
        let input = ClientInput::new(player_id, 2, 2);
        input.flags = BMInputFlags::JUMP;
        world.process_input(player_id, &input).unwrap();
        world.tick();
    }
    
    // Release
    let input = ClientInput::new(player_id, 62, 62);
    input.flags = BMInputFlags::NONE;
    world.process_input(player_id, &input).unwrap();
    
    let mut max_height = 0.0;
    for _ in 0..60 {
        world.tick();
        let pos = world.get_player_position(player_id);
        max_height = max_height.max(pos.y);
    }
    
    // Should not exceed 2× tap height even with long hold
    let tap_height = get_tap_jump_height(&mut world, player_id);
    assert!(max_height / tap_height <= 2.05); // Small tolerance
}
```

### 10. `test_crouch_state.rs` — BMPlayerState::Crouching + Reduced Capsule

**Target files:** `bm-protocol/src/lib.rs` (BMPlayerState), `ragdoll.rs` (RigHandles), `lib.rs` (process_input)

```rust
// Test: Crouch state exists in BMPlayerState enum
#[test]
fn crouch_state_in_enum() {
    use bm_protocol::BMPlayerState;
    assert!(matches!(BMPlayerState::Crouching, BMPlayerState::Crouching));
    // Verify serialization
    let json = serde_json::to_string(&BMPlayerState::Crouching).unwrap();
    assert_eq!(json, "\"crouching\"");
    
    let parsed: BMPlayerState = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed, BMPlayerState::Crouching);
}

// Test: Crouch reduces capsule height by 50%
#[test]
fn crouch_reduces_capsule_height_50_percent() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);
    
    // Standing height
    let standing_height = world.get_player_capsule_height(player_id);
    assert!((standing_height - 2.0).abs() < 0.01); // PLAYER_CAPSULE_HALF_HEIGHT * 2 = 2.0
    
    // Enter crouch
    let input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::from_bits_truncate(1 << 23); // Custom crouch flag
    world.process_input(player_id, &input).unwrap();
    world.tick();
    
    let crouch_height = world.get_player_capsule_height(player_id);
    assert!((crouch_height - 1.0).abs() < 0.01); // 50% height = 1.0
    
    // Capsule center should lower (feet stay planted)
    let standing_com = world.get_player_capsule_center(player_id);
    let crouch_com = world.get_player_capsule_center(player_id);
    assert!((crouch_com.y - standing_com.y).abs() < 0.01); // COM doesn't shift
    // Actually: bottom stays, top lowers → COM lowers by 25%
    assert!((crouch_com.y - (standing_com.y - 0.25)).abs() < 0.01);
}

// Test: Crouch reduces move speed to 40%
#[test]
fn crouch_reduces_move_speed_40_percent() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);
    
    // Standing move
    let input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::MOVE_FORWARD;
    world.process_input(player_id, &input).unwrap();
    world.tick();
    let standing_speed = world.get_player_horizontal_speed(player_id);
    
    // Crouch move
    world.reset_player(player_id);
    let input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::MOVE_FORWARD | BMInputFlags::from_bits_truncate(1 << 23); // Crouch
    world.process_input(player_id, &input).unwrap();
    world.tick();
    let crouch_speed = world.get_player_horizontal_speed(player_id);
    
    let ratio = crouch_speed / standing_speed;
    assert!((ratio - 0.4).abs() < 0.05, "Crouch speed ratio = {:.2}, expected 0.4", ratio);
}

// Test: Can't jump while crouching (must stand first)
#[test]
fn cannot_jump_while_crouching() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);
    
    // Enter crouch
    let input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::from_bits_truncate(1 << 23); // Crouch
    world.process_input(player_id, &input).unwrap();
    world.tick();
    
    // Try to jump while crouching
    let input = ClientInput::new(player_id, 2, 2);
    input.flags = BMInputFlags::JUMP | BMInputFlags::from_bits_truncate(1 << 23);
    world.process_input(player_id, &input).unwrap();
    world.tick();
    
    let vel = world.get_player_velocity(player_id);
    assert!(vel.y < 1.0); // No jump
    
    // Stand up then jump should work
    let input = ClientInput::new(player_id, 3, 3);
    input.flags = BMInputFlags::JUMP; // No crouch flag
    world.process_input(player_id, &input).unwrap();
    world.tick();
    
    let vel = world.get_player_velocity(player_id);
    assert!(vel.y > 5.0); // Jump works
}
```

---

## Implementation Order (Dependencies)

```
1. test_rig_expansion.rs           ← Foundation (no deps)
2. test_crouch_state.rs            ← Adds BMPlayerState variant (depends on 1)
3. test_coyote_time.rs             ← PlayerPhysics fields (depends on 1)
4. test_jump_buffer.rs             ← PlayerPhysics fields (depends on 1, 3)
5. test_variable_jump.rs           ← PlayerPhysics fields (depends on 1, 3)
6. test_self_collision.rs          ← RigBuilder collision groups (depends on 1)
7. test_soft_joint_limits.rs       ← RigBuilder joint motors (depends on 1)
8. test_foot_ik.rs                 ← New system, uses rig (depends on 1, 6)
9. test_hit_pause.rs               ← BMWorld tick loop, SimEvent (depends on 1)
10. test_directional_hit_reacts.rs ← Combat input, hit normal (depends on 1, 9)
```

---

## Running Tests

```bash
# Run single test (RED phase)
cargo test -p bm-sim test_rig_expansion -- --nocapture

# Run all Phase 1 tests
cargo test -p bm-sim phase1_physics_foundation -- --nocapture

# Run full bm-sim test suite
cargo test -p bm-sim -- --nocapture

# Run with WASM target (for determinism)
cargo test -p bm-sim --target wasm32-unknown-unknown -- --nocapture
```

---

## Acceptance Criteria

| Test File | Must Pass Before | Verification |
|-----------|------------------|--------------|
| test_rig_expansion.rs | All Phase 1 | 28 bones, correct indices, REST_OFFSETS, JOINT_ANCHORS |
| test_soft_joint_limits.rs | test_rig_expansion.rs | Per-DOF spring-damper, soft limits configurable |
| test_foot_ik.rs | test_rig_expansion.rs | 2-raycast IK, procedural blend, phase offsets |
| test_hit_pause.rs | test_rig_expansion.rs | 80ms dilation, screenshake event, global effect |
| test_directional_hit_reacts.rs | test_hit_pause.rs | 8 flinch states, launch vectors, wall splat, ground bounce |
| test_self_collision.rs | test_rig_expansion.rs | No interpenetration, toggle for ghost state |
| test_coyote_time.rs | test_rig_expansion.rs | 120ms window, resets on landing |
| test_jump_buffer.rs | test_coyote_time.rs | 100ms buffer, expires, auto-jump on land |
| test_variable_jump.rs | test_coyote_time.rs | Tap vs hold ratio 1.5-2.0×, max hold capped |
| test_crouch_state.rs | test_rig_expansion.rs | Enum variant, 50% capsule, 40% speed, no jump |

---

*This plan follows strict TDD: each test written first, seen failing, then minimal implementation. No production code before failing test.*