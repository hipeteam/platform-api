# Bonkimals vs Party Animals: Comprehensive Gap Analysis & Improvement Plan

> **Target:** Reach feature/quality parity with Party Animals (Recreate Games, 2022)
> **Scope:** Physics, animation, networking, content, UX, meta-systems — every detail that makes Party Animals feel "Party Animals"

---

## 1. Core Physics & Ragdoll Fidelity

| Area | Party Animals | Bonkimals (Current) | Gap | Priority |
|------|---------------|---------------------|-----|----------|
| **Rig topology** | 20+ bones (spine segments, clavicles, individual fingers, tail, ears) | 12 bones (pelvis→head, 2×arm, 2×leg) | No clavicles, no finger control, no tail/ears, single spine/chest segment | 🔴 Critical |
| **Joint limits** | Per-joint angular limits with soft limits + spring-damper tuning per limb | Hard limits on spherical/revolute joints, uniform stiffness/damping | No soft limits, no per-joint spring tuning, no joint friction | 🔴 Critical |
| **Muscle/PD control** | PID per DOF with feedforward, stance-phase hip torque, procedural animation blending | Simple PD with fixed stiffness/damping, `muscle_strength` scalar | No feedforward, no stance detection, no procedural walk/run blending | 🔴 Critical |
| **Self-collision** | Full ragdoll self-collision (capsules per segment, continuous collision) | No self-collision (bones interpenetrate) | Limbs clip through torso/each other during ragdoll | 🔴 Critical |
| **Ground detection** | Multi-raycast (4 corners + center) with slope normal, sticky friction | Single `is_grounded` flag from contact events | No slope adaptation, no coyote time, no ledge forgiveness | 🟡 High |
| **Inertia scaling** | Mass distribution matches visual volume; center-of-mass offset for plushies | Uniform density per bone type, fixed COM at pelvis | "Floaty" vs "heavy" feel mismatch; no per-plushie mass tuning | 🟡 High |
| **Impact response** | Impulse propagation through joints, directional hit-reaction poses, tumble physics | `apply_rig_impulse` only on pelvis+chest+head, fixed `limb_fraction` | No directional hit reactions, no procedural tumble entry | 🟡 High |
| **Buoyancy/water** | Archimedes force per submerged collider, drag, wave oscillation | `water_level` in knockout zone only, no buoyancy physics | No swimming, no floating objects, no water gameplay | 🟢 Medium |
| **Cloth/hair simulation** | Spring-mass cloth on ears/tails/accessories, wind interaction | None | Static accessories only | 🟢 Medium |
| **Soft body deformation** | Volume-preserving soft body for squishy plushies (fall compression, slap squish) | Rigid capsules only | No visual squash/stretch on impact | 🟢 Medium |

---

## 2. Locomotion & Movement Feel

| Feature | Party Animals | Bonkimals | Gap |
|---------|---------------|-----------|-----|
| **Walk/run blend tree** | Procedural 2D blend (speed × direction) with foot IK, step timing, limb phase offsets | Binary Walk/Run clips, no foot IK, no phase offset | Foot sliding, no directional blend, robotic gait |
| **Coyote time** | ~120ms after leaving ground | None | Feels unfair on edge jumps |
| **Jump buffering** | ~100ms pre-landing buffer | None | Missed jumps on frame-perfect input |
| **Variable jump height** | Hold jump → higher apex (max 2× tap height) | Fixed `JUMP_IMPULSE = 8.0` | No skill expression in jump |
| **Air control** | Gradual air acceleration, max 40% ground speed | Full `MOVE_SPEED` in air | Floaty air movement, no commitment |
| **Dash/dodge** | Directional dodge with i-frames, animation cancel, cooldown | `DASH_SPEED` burst, `ROLL` with i-frames | No directional dodge, dash not cancelable |
| **Wall run/kick** | Brief wall friction + jump off vertical surfaces | None | No vertical mobility options |
| **Ledge grab** | `LedgeGrabState` exists but no auto-detect, no climb animation blend | Manual `LEDGE_GRAB` input, basic hang/climb | No automatic ledge detection, no smooth climb |
| **Slope movement** | Walk speed scales with slope angle, slide on steep | Flat only | No hill gameplay |
| **Push/pull objects** | Two-hand grab + physics-based push, mass ratio matters | `HandGrab` with fixed `break_force` | No mass-based push resistance |
| **Crouch/prone** | Crouch reduces hitbox, prone for crawl/stealth | None | No tactical movement |

---

## 3. Combat System Depth

| Mechanic | Party Animals | Bonkimals | Gap |
|----------|---------------|-----------|-----|
| **Attack variety** | Light/Heavy punch, kick, headbutt, dropkick, charged punch, grab-pummel, throw, weapon swings (7+ per weapon) | PunchL/PunchR, ChargePunch, Headbutt, Kick, Dropkick, CarryOverhead, Throw, WakeUpOther | Missing: light/heavy distinction, combo chains, weapon-specific movesets |
| **Hitboxes** | Per-bone hurtboxes (head=2×, limbs=1×, torso=1.5×), weapon sweep arcs | Single capsule per bone, no weapon arcs | No headshot multiplier, no weapon reach visualization |
| **Hit pause/hit stop** | 60-120ms freeze on impact (attacker + victim), screenshake | None | No impact weight, no visual feedback |
| **Hit reaction types** | Flinch, stagger, launch, tumble, ragdoll, wall splat, ground bounce | `Tumbling`, `Ragdoll`, `Stunned` only | No directional launch, no wall splat, no ground bounce |
| **Knockback scaling** | Base × (1 + damage%), victim mass, attacker momentum, angle | Fixed `SLAP_IMPULSE`, `THROW_IMPULSE` | No combo scaling, no momentum transfer |
| **Directional influence (DI)** | Hold stick during hitstun → alter trajectory | None | No survival skill expression |
| **Grab system** | Two-hand independent grab, pummel (rapid weak hits), throw directions (F/B/U/D), grab escape (mash) | `left_grab`/`right_grab`, `THROW`, `MASH` to reduce KO | No pummel, no throw direction variety, grab escape only on KO |
| **Block/parry** | Hold block → reduces knockback 70%, perfect parry → stun attacker, pushback | `BLOCK` flag, `is_blocking` reduces speed 55%, no parry | No perfect parry, no blockstun, no pushback |
| **Stamina system** | Per-move cost, regen delay after spend, exhaustion state (slow, no dash) | Per-move cost, regen 15/s, no exhaustion | No strategic stamina management |
| **Weapon system** | 12+ weapons, each with unique moveset, durability, projectile deflection, throw arc | 12 weapons classified (Melee/Gadget/Throwable/Trap/Candy), basic melee specs | No weapon-specific combos, no throw arcs, no durability visual, gadget cooldowns only |
| **Environmental kills** | Ring-out, hazard-specific (fan, train, steam, trapdoor), shrinking zone | Ring-out via `KnockoutZone`, hazards (steamer, moving_lid, tilt, conveyor, train, wave, wind, trapdoor) | Good parity on hazards, but no hazard-specific KO animations |
| **Team attack** | Friendly fire toggle, team-colored outlines | `team_mode`, `team_id`, `team_scores` | No friendly fire option, no team outline shader |

---

## 4. Animation System

| Feature | Party Animals | Bonkimals | Gap |
|---------|---------------|-----------|-----|
| **Clip count** | 80+ per character (idle×3, walk, run, sprint, jump×3, land, dash, dodge, attacks×7, grab×4, throw×4, hit reactions×8, stun, KO×3, wakeup×2, climb, swim, emote×6, weapon-specific×12) | ~20 clips (Idle, IdleBored, Walk, Run, Sprint, JumpAir, PunchL/R, ChargePunch, Headbutt, Kick, Dropkick, CarryOverhead, Throw, GrabReachL/R, Hang, Climb, StunnedLoop, KoSleep, GetUpFront, GhostFloat, Emote1-6) | **Missing 60+ clips** — no weapon-specific, no directional hit reacts, no landing variants, no swim |
| **Procedural layers** | Additive aim offset (spine/chest/head), foot IK, look-at IK, spine lean, breath idle | `look_yaw` only, no foot IK, no aim offset, no lean | Static upper body, foot sliding |
| **State machine** | Nested state machines with blend trees, sub-state machines per weapon | Flat `BMPlayerState` enum, `active_move` + `active_clip_override` | No hierarchical states, no blend trees |
| **Transition blending** | Configurable crossfade per transition (0.1-0.3s), sync markers for foot placement | Hard cuts via `active_clip_override`, no crossfade | Popping, no smooth transitions |
| **Root motion** | Root-motion driven for walk/run/jump/attacks, extracted for network | Pure physics-driven, animation follows physics | Animation never drives movement |
| **Ragdoll↔Anim blending** | Smooth blend (0.5-1.0s) with muscle ramp, partial ragdoll (upper body only) | `muscle_strength` 0→1 ramp, full ragdoll only | No partial ragdoll, no blend duration control |
| **Facial animation** | Blendshapes for dizzy/KO/pain/taunt, eye look-at | None | No expression |
| **Cloth/accessory follow-through** | Simulated springs on ears/tails/hats, delayed follow | Static `accessory` string only | No secondary motion |
| **Animation events** | Footstep sounds, VFX spawn, hitbox enable/disable, IK targets | None | No audio/VFX sync, no dynamic hitboxes |

---

## 5. Networking & Replication

| Aspect | Party Animals | Bonkimals | Gap |
|--------|---------------|-----------|-----|
| **Architecture** | Authoritative server (dedicated/host), client-side prediction + server reconciliation | Authoritative host (peer), client prediction via WASM `bm-sim`, 60Hz sim / 20Hz snapshots | No dedicated server, no lag compensation for non-host |
| **Input protocol** | Sequence-numbered inputs, server ack, re-simulation on mismatch | `ClientInput` with `sequence`, `tick`, `last_processed_input_seq` ack | Good parity |
| **Snapshot compression** | Delta compression + bit-packed quaternions (smallest-3), entity interest management | `PackedQuat` (smallest-3), full snapshot every 3 ticks (20Hz) | No delta compression, no interest management (all players always) |
| **Rollback/rewind** | Full state rewind (inputs + physics) for lag compensation | WASM re-simulation only, no server rewind | Host advantage, no fair lag comp |
| **Bandwidth** | ~50 KB/s per player (8 players = 400 KB/s up) | ~30 KB/s binary + JSON events | Similar, but no voice/data channels |
| **NAT traversal** | Relay + direct P2P (Steam Networking / EOS) | WebRTC via signaling (ticket-based) | No relay fallback, no P2P direct |
| **Host migration** | State transfer (deterministic sim), seamless | `RoomManager` host migration grace period, state reset on migration | No state transfer, round restarts |
| **Spectator mode** | Free camera, player follow, low-bandwidth snapshots | None | No spectate |
| **Replay system** | Deterministic seed + input log → exact replay | Deterministic `ChaCha8Rng` seed exists, no input log persistence | No replay export/view |

---

## 6. Game Modes & Content

| Mode | Party Animals | Bonkimals | Gap |
|------|---------------|-----------|-----|
| **Last Stand (FFA)** | Shrinking safe zone, environmental hazards, 8 players | `PlushieKnockout` + `KnockoutZone` shrink | Good parity |
| **Team Score** | Capture/hold objectives, score zones | `GummyCandyRush` (carry candy to basket) | Different but comparable |
| **Color Rush** | Stand on correct color tiles before drop | `ColorRush` (8×12 grid, cycle+drop) | Good parity |
| **Gang Beasts-style** | Push off platforms, no weapons | `PlushieKnockout` | Similar |
| **Custom mutators** | Low gravity, giant mode, ice floor, bomb rain, speed, no weapons, one-hit KO | `ChaosCards` (5 effects) | Missing: no weapons, one-hit, insta-kill, reverse controls, drunk mode |
| **Map count** | 20+ launch maps, seasonal rotations | 12 maps | Need 8+ more maps |
| **Map variety** | Factory, subway, incinerator, ferris wheel, truck convoy, pirate ship, space station | Kitchen, tub, factory, train, canyon, maze, plains, peaks, bouncy | Missing: verticality, moving platforms, vehicles, multi-floor |
| **Hazard types** | 15+ unique hazards per map | 8 hazard types (steamer, moving_lid, tilt, conveyor, train, wave, wind, trapdoor) | Missing: lasers, crushers, pendulums, rotating blades, fire, oil slicks, trampolines |
| **Seasonal events** | Halloween, Christmas, Lunar New Year, Anniversary | None | No live ops content pipeline |

---

## 7. Character Customization & Progression

| System | Party Animals | Bonkimals | Gap |
|--------|---------------|-----------|-----|
| **Plushie types** | 8 base (Puppy, Kitty, Bunny, Dino, Bear, Shark, Cow, Owl) + variants | `plushie_type` string (open-ended) | No defined roster, no unique stats per type |
| **Costumes** | 50+ full-body costumes (head+body+accessory), rarity tiers | `color` + `accessory` strings only | No costume system, no rarity, no preview |
| **Emotes** | 12+ emotes per character (dance, taunt, pose, interact) | 6 emote slots (`Emote1-6`) | No emote wheel, no unlockable emotes |
| **Battle pass** | Seasonal (100 tiers, free+premium, cosmetics only) | None | No progression system |
| **Currency** | Nemo Bucks (earned), Cookies (premium) | None | No economy |
| **Profile** | Level, stats, titles, showcase | None | No persistent profile |
| **Replay showcase** | Save/rename/share best moments | None | No highlight system |

---

## 8. Audio & Visual Polish

| Element | Party Animals | Bonkimals | Gap |
|---------|---------------|-----------|-----|
| **Footstep system** | Material-based (wood/metal/grass/sand), velocity-scaled, left/right sync | None | Silent movement |
| **Impact sounds** | Per-surface, per-weapon, velocity-layered (3-5 layers), spatial | None | No hit feedback |
| **Voice/grunts** | Character-specific effort sounds (jump, hit, throw, KO, taunt) | None | Silent characters |
| **Music system** | Adaptive layers (ambient→tension→climax), per-map, per-mode | None | No music |
| **VFX** | Hit sparks, dust puffs, slash trails, explosion rings, screen shake, chromatic aberration | None | No visual feedback |
| **Post-processing** | Bloom, vignette, color grading per map, KO slow-mo | None | Flat look |
| **UI particles** | Confetti on win, sparkles on pickup, trails on dash | None | No juice |
| **Camera** | Dynamic FOV (dash zoom, KO shake), smooth follow, look-ahead | Fixed camera in Three.js | Static camera |

---

## 9. Input & Accessibility

| Feature | Party Animals | Bonkimals | Gap |
|---------|---------------|-----------|-----|
| **Gamepad layouts** | Presets (Standard, Southpaw, Claw), full remap | Keyboard default, no gamepad UI | No gamepad support in web client |
| **Keyboard remap** | Full remap | `ClientInput` flags only | No settings UI |
| **Stick deadzone/response** | Per-axis deadzone, response curve, sensitivity | None | Raw input |
| **Vibration** | Dual-motor (impact, trigger, terrain) | None | No haptics |
| **Colorblind modes** | 3 types (deutero/proto/tritan) + custom | None | No accessibility |
| **Text size/scaling** | UI scale slider | Fixed | No scaling |
| **Simplified controls** | One-button mode (auto-jump, auto-grab) | None | No accessibility mode |

---

## 10. Technical Infrastructure

| System | Party Animals | Bonkimals | Gap |
|--------|---------------|-----------|-----|
| **Build pipeline** | Unity → IL2CPP → consoles/PC/Steam Deck | Rust → WASM (client) + native (server) | No console targets, no mobile |
| **Physics determinism** | PhysX (enhanced determinism) cross-platform | Rapier3D (enhanced-determinism) native+WASM | **Achieved parity** ✓ |
| **CI/CD** | Automated console cert, steam depot, beta branches | GitHub Actions (fmt/clippy/test/wasm) | No steam/console deploy |
| **Telemetry** | Unity Analytics + custom (match events, perf, crashes) | `tracing` + `core_db` match records | No client telemetry |
| **Crash reporting** | Sentry + native minidumps | `tracing` error logs | No client crash capture |
| **Anti-cheat** | Server-authoritative, input validation, replay verification | Server-authoritative, deterministic sim | No kernel AC (not needed for web) |
| **Localization** | 12+ languages (Steam community) | English only | No i18n pipeline |

---

## 11. Prioritized Implementation Roadmap

### Phase 1: Physics & Animation Foundation (Weeks 1-6)
**Goal:** Close the "feel" gap — make movement/combat feel weighty and responsive

| Task | Files | Effort |
|------|-------|--------|
| Add clavicle bones (2) + finger bones (10) + tail/ear (4) → 28 bone rig | `ragdoll.rs`, `bm-protocol/lib.rs`, `pose_library.rs` | 2w |
| Implement soft joint limits with spring-damper per DOF | `ragdoll.rs` (joint creation), `RigBuilder` | 1w |
| Add foot IK (2-raycast per foot) + procedural walk/run blend tree | `ragdoll.rs` (new `compute_foot_ik`), `pose_library.rs` | 2w |
| Add hit pause (60-120ms global time dilation) + screenshake | `lib.rs` (tick), `match_actor.rs` (broadcast) | 1w |
| Directional hit reactions (launch/tumble vectors from hit normal) | `lib.rs` (`handle_combat_input`), `ragdoll.rs` | 1w |

### Phase 2: Combat Depth & Weapons (Weeks 5-10)
**Goal:** Match Party Animals' move variety and weapon identity

| Task | Files | Effort |
|------|-------|--------|
| Light/Heavy attack distinction + 3-hit combo chains per weapon | `weapons.rs`, `lib.rs`, `ragdoll.rs` (`CombatMove`) | 2w |
| Weapon-specific animation clips + moveset data (JSON) | `pose_library.rs`, new `weapon_movesets.json`, `bm-protocol` | 2w |
| Grab pummel (rapid weak hits while holding) + throw directions (F/B/U/D) | `lib.rs` (`handle_grab_input`), `ragdoll.rs` | 1w |
| Perfect parry (timing window → attacker stun + pushback) | `lib.rs` (`process_input` BLOCK), `ragdoll.rs` | 1w |
| Stamina exhaustion state (slow, no dash, heavy breathing anim) | `ragdoll.rs` (stamina regen), `lib.rs` | 1w |
| Projectile arcs for throwables + weapon throw (release → physics) | `weapons.rs`, `hazards.rs`, `lib.rs` | 1w |
| Friendly fire toggle + team outline shader (client) | `modes.rs`, `bm-protocol`, platform-web Three.js | 1w |

### Phase 3: Content Expansion (Weeks 8-14)
**Goal:** Reach map/hazard/mode parity

| Task | Files | Effort |
|------|-------|--------|
| 8 new maps (vertical, moving platforms, vehicles, multi-floor) | `maps/*.json`, `bm-sim/lib.rs` (`load_map_config`) | 3w |
| 7 new hazard types (lasers, crushers, pendulums, rotating blades, fire, oil, trampolines) | `hazards.rs`, map JSONs | 2w |
| Seasonal event pipeline (map skins, limited-time modes, cosmetics) | New `events.rs`, `modes.rs`, platform-web | 2w |
| Custom mutator system (no weapons, one-hit, drunk, reverse, insta-kill) | `modes.rs`, `RoomConfig`, `bm-protocol` | 1w |

### Phase 4: Customization & Progression (Weeks 12-18)
**Goal:** Retention systems

| Task | Files | Effort |
|------|-------|--------|
| Defined plushie roster (8 base + stats: mass, size, speed, jump) | `bm-protocol` (`BMPlushieType` enum), `ragdoll.rs` | 1w |
| Costume system (head/body/accessory slots, rarity, preview) | `bm-protocol`, `core_db` (inventory), platform-web UI | 3w |
| Emote wheel (12 slots, unlockable, preview) | `bm-protocol` (`EmoteId`), platform-web | 1w |
| Battle pass (seasonal, 100 tiers, free/premium tracks) | `core_db`, new `svc-battlepass` crate, platform-web | 3w |
| Currency (earned + premium), shop, daily/weekly challenges | `core_db`, new crate, platform-web | 2w |

### Phase 5: Networking & Polish (Weeks 16-22)
**Goal:** Production-grade multiplayer experience

| Task | Files | Effort |
|------|-------|--------|
| Delta snapshot compression (only changed entities/fields) | `packet.rs`, `match_actor.rs` | 2w |
| Entity interest management (nearby players only) | `match_actor.rs`, `RoomSimulation` | 1w |
| Server rewind/lag compensation (input log + re-sim) | `lib.rs` (deterministic re-sim), `match_actor.rs` | 2w |
| Dedicated server binary + WebRTC relay (TURN) | `bin/platform-api`, new `network-relay` crate | 2w |
| Host migration with state transfer (deterministic seed + player states) | `room_manager.rs`, `match_actor.rs` | 1w |
| Replay system (seed + input log → exact replay viewer) | `core_db` (match_input_log), platform-web replay viewer | 2w |
| Full audio system (footsteps, impacts, voice, adaptive music) | platform-web (Three.js + Web Audio), `bm-protocol` events | 2w |
| Full VFX system (hit sparks, trails, screen shake, post-process) | platform-web (Three.js shaders), `bm-protocol` events | 2w |
| Camera system (dynamic FOV, shake, look-ahead, smooth follow) | platform-web (Three.js camera controller) | 1w |

### Phase 6: Accessibility & Platform (Weeks 20-26)
**Goal:** Ship-ready

| Task | Files | Effort |
|------|-------|--------|
| Gamepad support (SDL/Gamepad API), presets, full remap UI | platform-web (input manager), `bm-protocol` | 2w |
| Keyboard remap settings UI | platform-web | 1w |
| Colorblind shaders (3 types + custom) | platform-web (post-process) | 1w |
| UI scale slider, text size | platform-web | 1w |
| One-button simplified mode | `lib.rs` (auto-jump/grab), platform-web | 1w |
| Localization pipeline (i18n JSON, 12 languages) | platform-web (i18next), `bm-protocol` strings | 2w |
| Console/Steam Deck build targets (if applicable) | `.github/workflows`, Cargo config | 2w |

---

## 12. Quick Wins (Do This Week)

| Change | Impact | Files |
|--------|--------|-------|
| Add coyote time (120ms) + jump buffer (100ms) | Immediate jump feel fix | `lib.rs` (`process_input`) |
| Variable jump height (hold → 2× tap) | Skill expression | `lib.rs` (`JUMP_IMPULSE` logic) |
| Hit pause (80ms) + camera shake on slap/grab/throw | Impact weight | `lib.rs`, `match_actor.rs` |
| Directional launch on slap (hit normal × impulse) | Combat depth | `lib.rs` (`handle_combat_input`) |
| Footstep sounds (velocity-scaled, material-based) | Audio feedback | platform-web + `bm-protocol` `SimEvent::Footstep` |
| Add `BMPlayerState::Crouching` + reduced capsule | Tactical movement | `bm-protocol`, `ragdoll.rs`, `lib.rs` |
| Weapon throw physics (release → projectile arc) | Weapon variety | `weapons.rs`, `lib.rs` |
| Perfect parry window (150ms) → attacker stun | High-skill defense | `lib.rs` (`BLOCK` handling) |

---

## 13. Architecture Decisions Needed

| Decision | Options | Recommendation |
|----------|---------|----------------|
| **Animation format** | Continue `pose_library.rs` procedural → switch to glTF animation clips + blend trees | Hybrid: keep procedural for locomotion, use glTF clips for attacks/hit reacts/emotes |
| **Physics timestep** | 60Hz fixed (current) → 120Hz for smoother collision | Stay 60Hz; add sub-stepping for CCD only |
| **Client prediction** | WASM re-sim (current) → also add server rewind for lag comp | Add server rewind; keep WASM for instant response |
| **Dedicated servers** | Single binary `bin/platform-api` (current) → separate `bm-dedicated` crate | Extract `RoomSimulation` into shared crate; build dedicated server variant |
| **Asset pipeline** | JSON maps + Rust code → Blender → glTF + `bm-protocol` types | Adopt `bonkimals-3d-pipeline` skill: Blender MCP → glTF + pose table binary |
| **Database** | `core_db` (SQLx) → add Redis for session/leaderboard cache | Add Redis for real-time leaderboards, matchmaking |

---

## 14. Success Metrics (Definition of Done)

| Metric | Target | Measurement |
|--------|--------|-------------|
| **Physics parity** | Blind A/B test: 50%+ players can't distinguish Bonkimals vs Party Animals clip | User study |
| **Input latency** | < 50ms local (WASM), < 100ms remote (60Hz tick + network) | `tracing` spans |
| **Bandwidth** | < 40 KB/s per player (8 players) | Network tab |
| **Determinism** | 100% identical replay across native/WASM/Server | `cargo test determinism` |
| **Frame time** | < 16.67ms (60fps) on 5-year-old laptop (GTX 1060 / M1) | Chrome DevTools |
| **WASM size** | < 8 MB gzipped (`bm-sim-wasm`) | `wasm-pack` build |
| **Test coverage** | > 90% on `bm-sim`, `bm-realtime` | `cargo tarpaulin` |
| **CI gate** | `fmt` + `clippy -D warnings` + `test --workspace` + `wasm32` check all pass | GitHub Actions |

---

## Appendix A: Bone Count Comparison

```
Party Animals (typical):        Bonkimals (current):
┌─────────────────────────┐     ┌─────────────────────────┐
│ 0  Pelvis               │     │ 0  Pelvis               │
│ 1  Spine_01             │     │ 1  Spine                │
│ 2  Spine_02             │     │ 2  Chest                │
│ 3  Spine_03             │     │ 3  Head                 │
│ 4  Neck                 │     │ 4  UpperArm_L           │
│ 5  Head                 │     │ 5  Forearm_L            │
│ 6  Clavicle_L           │     │ 6  UpperArm_R           │
│ 7  UpperArm_L           │     │ 7  Forearm_R            │
│ 8  Forearm_L            │     │ 8  Thigh_L              │
│ 9  Hand_L               │     │ 9  Shin_L               │
│ 10 Finger_01_L (×5)     │     │ 10 Thigh_R              │
│ 11 Finger_02_L (×5)     │     │ 11 Shin_R               │
│ 12 Clavicle_R           │     └─────────────────────────┘
│ 13 UpperArm_R           │
│ 14 Forearm_R            │ Missing: 3 spine segments,
│ 15 Hand_R               │        2 clavicles,
│ 16 Finger_01_R (×5)     │        10 fingers,
│ 17 Finger_02_R (×5)     │        tail, ears
│ 18 Thigh_L              │
│ 19 Shin_L               │ Total: 12 bones
│ 20 Foot_L               │
│ 21 Toe_L                │
│ 22 Thigh_R              │
│ 23 Shin_R               │
│ 24 Foot_R               │
│ 25 Toe_R                │
│ 26 Tail_01              │
│ 27 Tail_02              │
│ 28 Ear_L                │
│ 29 Ear_R                │
└─────────────────────────┘     Target: 28-30 bones
Total: 30 bones
```

---

## Appendix B: Animation Clip Inventory

| Category | Party Animals | Bonkimals | Missing |
|----------|---------------|-----------|---------|
| **Locomotion** | Idle×3, Walk, Run, Sprint, CrouchWalk, CrouchRun, SwimIdle, SwimForward | Idle, IdleBored, Walk, Run, Sprint | 8 |
| **Jump/Air** | JumpStart, JumpUp, JumpApex, JumpFall, JumpLand, JumpLandHard, DoubleJump, WallJump, AirControl | JumpAir | 8 |
| **Dash/Dodge** | DashForward, DashBack, DashLeft, DashRight, DodgeRoll | (Dash via Sprint state) | 5 |
| **Attacks** | PunchL1-3, PunchR1-3, Kick, HeavyKick, Headbutt, Dropkick, ChargedPunch, WeaponSwing×12 | PunchL, PunchR, ChargePunch, Headbutt, Kick, Dropkick | 20+ |
| **Grab/Throw** | GrabReachL, GrabReachR, GrabHold, Pummel, ThrowF, ThrowB, ThrowU, ThrowD, CarryWalk | GrabReachL, GrabReachR, CarryOverhead, Throw | 6 |
| **Hit Reacts** | FlinchF, FlinchB, FlinchL, FlinchR, Stagger, LaunchF, LaunchB, LaunchU, Tumble, WallSplat, GroundBounce, KOFront, KOBack, KOSide | Tumbling, Ragdoll, Stunned, KoSleep | 10 |
| **Recovery** | GetUpFront, GetUpBack, GetUpFast, WakeUpShake | GetUpFront | 3 |
| **Ledge** | LedgeDetect, LedgeHang, LedgeClimb, LedgeFall | Hang, Climb | 2 |
| **Emotes** | Dance1-3, Taunt1-3, Pose1-3, Wave, Point, Laugh, Cry | Emote1-6 | 6+ |
| **Weapon-Specific** | 12 weapons × 4 clips (idle, swing, charge, throw) | None (shared clips) | 48 |
| **Total** | **~130** | **~20** | **~110** |

---

*Document generated from codebase analysis of `games/bonkimals/` (bm-protocol, bm-sim, bm-realtime) and Party Animals public knowledge. Update as implementation progresses.*