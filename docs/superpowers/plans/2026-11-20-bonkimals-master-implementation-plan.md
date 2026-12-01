# Bonkimals Full Implementation Master Plan
> **Goal:** Complete all phases from the gap analysis to reach Party Animals quality parity
> **Approach:** Strict TDD, leverage Blender MCP, NVIDIA free resources, all available tools

---

## Phase 1: Physics & Animation Foundation ✅ COMPLETE
- [x] 28-bone rig expansion (from 12 bones)
- [x] REST_OFFSETS, JOINT_ANCHORS, bone_idx, joint_idx updated
- [x] RigBuilder creates 28 bodies + 27 joints
- [x] Legacy 12-bone animation clip mapping to 28-bone rig
- [x] All existing tests pass, CI gates pass

---

## Phase 2: Soft Joint Limits & Procedural Animation ✅ COMPLETE

### 2.1 Soft Joint Limits with Spring-Damper per DOF
**Files:** `bm-sim/src/ragdoll.rs` (RigBuilder), `bm-sim/tests/phase1_physics_foundation/test_soft_joint_limits.rs`
- Per-joint configurable stiffness/damping/max_force
- Soft limits inside hard limits (motor stiffness ramps near boundaries)
- Per-joint-type tuning (spine stiff, shoulders loose, knees very stiff)

### 2.2 Foot IK System (2-Raycast per Foot)
**Files:** `bm-sim/src/ragdoll.rs` (new `compute_foot_ik`), `bm-sim/src/lib.rs` (tick integration), `bm-sim/tests/phase1_physics_foundation/test_foot_ik.rs`
- Heel + toe raycasts → averaged target position + ground normal alignment
- Procedural walk/run blend tree (speed × direction 2D blend)
- Limb phase offsets (180° left/right)

### 2.3 Hit Pause (80ms Global Time Dilation) + Screenshake
**Files:** `bm-sim/src/lib.rs` (BMWorld::tick), `bm-sim/src/match_actor.rs` (broadcast), `bm-sim/tests/phase1_physics_foundation/test_hit_pause.rs`
- Global time dilation on impact (affects ALL players)
- SimEvent::HitPause + SimEvent::ScreenShake broadcast
- Intensity/duration/falloff per hit type

### 2.4 Directional Hit Reactions (8 Types)
**Files:** `bm-sim/src/lib.rs` (handle_combat_input), `bm-sim/src/ragdoll.rs`, `bm-sim/tests/phase1_physics_foundation/test_directional_hit_reacts.rs`
- FlinchFront/Back/Left/Right/FrontLeft/FrontRight/BackLeft/BackRight
- Launch vectors from hit normal
- Wall splat + ground bounce states

### 2.5 Self-Collision on All Bones
**Files:** `bm-sim/src/ragdoll.rs` (RigBuilder collision groups), `bm-sim/tests/phase1_physics_foundation/test_self_collision.rs`
- Capsule self-collision enabled within player rig
- Toggle for ghost/eliminated state

---

## Phase 3: Enhanced Movement System ✅ COMPLETE

### 3.1 Coyote Time (120ms) + Jump Buffer (100ms)
**Files:** `bm-sim/src/lib.rs`, `bm-sim/tests/phase1_physics_foundation/test_coyote_time.rs`, `test_jump_buffer.rs`

### 3.2 Variable Jump Height (Tap vs Hold 1.5-2×)
**Files:** `bm-sim/src/lib.rs`, `bm-sim/tests/phase1_physics_foundation/test_variable_jump.rs`

### 3.3 Crouch State (50% Capsule, 40% Speed)
**Files:** `bm-protocol/src/lib.rs` (BMPlayerState::Crouching), `bm-sim/src/ragdoll.rs`, `bm-sim/src/lib.rs`, `bm-sim/tests/phase1_physics_foundation/test_crouch_state.rs`

---

## Phase 4: Combat Depth & Weapon System ✅ COMPLETE

### 4.1 Light/Heavy Attacks + 3-Hit Combo Chains ✅ DONE
**Files:** `bm-sim/src/weapons.rs`, `bm-sim/src/lib.rs`, `bm-sim/src/ragdoll.rs`
- CombatMove variants added: PunchLHeavy, PunchRHeavy
- Combo tracking (combo_count, combo_timer, last_attack_time) in PlayerPhysics

### 4.2 Weapon-Specific Movesets + JSON Data ✅ DONE
**Files:** `games/bonkimals/bm-sim/data/weapon_movesets.json`, `bm-sim/src/weapons.rs`, `bm-sim/src/lib.rs`, `bm-sim/tests/test_phase4_weapons_and_mutators.rs`
- [x] Embedded `weapon_movesets.json` via `include_str!` + `OnceLock` (`weapon_moveset`, `resolve_weapon_attack`)
- [x] Integrated JSON range/damage_mult/knockback_mult into `execute_combat_move`

### 4.3 Grab Pummel + 4-Direction Throws (F/B/U/D) ✅ DONE
**Files:** `bm-sim/src/lib.rs` (handle_grab_input), `ragdoll.rs`
- CombatMove variants: ThrowF, ThrowB, ThrowU, ThrowD, Pummel
- Directional lunge vectors in execute_combat_move

### 4.4 Perfect Parry (150ms Window → Attacker Stun + Pushback) ✅ DONE
**Files:** `bm-sim/src/lib.rs`
- BMInputFlags::PARRY added
- parry_window_timer (150ms), parry_success in PlayerPhysics
- parry input handling in handle_combat_input

### 4.5 Stamina Exhaustion State + Heavy Breathing Anim ✅ DONE
**Files:** `bm-sim/src/ragdoll.rs`, `bm-sim/src/lib.rs`
- exhaustion_timer, is_exhausted, heavy_breathing_timer in PlayerPhysics
- Stamina cost tracking for all combat moves

### 4.6 Projectile Arcs + Weapon Throw Physics ✅ DONE
**Files:** `bm-sim/src/weapons.rs`, `bm-sim/src/lib.rs`, `bm-sim/tests/test_phase4_weapons_and_mutators.rs`
- [x] Ballistic `ProjectileArcSpec`, `projectile_arc_for_item`, `compute_projectile_velocity`, `sample_projectile_arc`
- [x] `BMWorld::throw_held_weapon` + thrown-weapon projectile hit impulse/dizzy/screen-shake

### 4.7 Friendly Fire Toggle + Team Outline Shader ✅ DONE
**Files:** `bm-sim/src/modes.rs`, `bm-sim/src/lib.rs`, `bm-sim/tests/test_phase4_weapons_and_mutators.rs`, `platform-web/src/features/bonkimals/three/TeamOutlineShader.ts`
- [x] Friendly fire toggle (`MutatorConfig.friendly_fire` + `one_hit_ko`, `insta_kill`, `no_weapons`, `low_gravity`) wired into `BMWorld`
- [x] Team outline shader (`TeamOutlineShader.ts` + `StageActorManager.ts` + Vitest)

---

## Phase 4 Progress: 100% Complete ✅

## Phase 5: Animation Pipeline & Asset Production (Week 4-6) 🚧 IN PROGRESS (~60%)

### 5.1 Rigging & Mesh Setup (Headless Node Pipeline ✅ / Blender MCP ⏳ Optional Polish)
- [x] Canonical 28-bone gameplay skeleton (`GAMEPLAY_28_BONES` in `poseAnimations.mjs`, synced with `bm-sim` indices `0..=27`)
- [x] Procedural rigged plushie meshes + 7 facial/deformation shape keys (`blink`, `eyes_x`, `eyes_happy`, `mouth_open`, `mouth_ouch`, `squash`, `stretch`) via `build_rigged_bonkimals_assets.mjs`
- [ ] *(Optional — Blender MCP)* Install/configure `uvx blender-mcp` + Blender addon for manual sculpt/retopo & hand-tuned weight painting of all plushie variants

### 5.2 30fps Animation Clip Production (49 Clips Exported ✅)
- [x] 49 canonical 30fps clips authored in `platform-web/scripts/blender/lib/poseAnimations.mjs` (locomotion, combat, grab/throw/hang/climb, KO/recovery, emotes, 14 species skills)
- [x] Native 28-bone `kick` / `dropkick` foot flexion + `grab_reach_l/r` arm/hand poses verified
- [ ] *(Optional — Blender MCP)* Hand-keyframed polish pass for secondary motion & extra combo/flinch variants

### 5.3 Animation Gesture Verification & Comparison System ✅ COMPLETE
**Goal:** Ensure every action uses correct body parts (punches→arms, kicks→legs, headbutt→head, grab→hands) and gestures feel distinct.

**Files:** `games/bonkimals/bm-sim/src/ragdoll.rs` (GestureValidator), `games/bonkimals/bm-sim/tests/test_animation_gesture_verification.rs`

**Tests (7/7 passing on native 28-bone `.bin` clips):**
- `test_punch_uses_arms_not_legs()` - punch moves hand/forearm/upper_arm significantly
- `test_kick_uses_legs_not_arms()` - kick moves foot/shin/thigh significantly
- `test_headbutt_uses_head()` - head/neck motion dominates
- `test_dropkick_uses_both_legs()` - symmetric leg + foot motion
- `test_grab_uses_hands()` - hand/forearm/arm reach motion
- `test_gesture_distinctness()` - punch vs kick vs headbutt produce distinct bone velocity patterns
- `test_animation_server_client_sync()` - server pose tables match client animation clips

### 5.4 Server Pose Table Export (`anim/<clip>.bin`) ✅ COMPLETE
- [x] Fixed native 28-bone binary parser in `games/bonkimals/bm-sim/src/pose_library.rs` (`parse_pose_bin`)
- [x] Added reusable exporter `platform-web/scripts/blender/export_pose_tables_28bone.mjs`
- [x] Exported all 49 native 28-bone (`bone_count = 28`, 30fps) `.bin` + `manifest.json` to both `platform-api/games/bonkimals/maps/anim/` and `platform-web/public/assets/bonkimals/anim/`
- [x] Verified `cargo test -p bm-sim --test test_animation_gesture_verification` (7/7) and `wasm32-unknown-unknown` build

### 5.5 GLTF Optimization & Blender Export Pipeline 🚧 IN PROGRESS
- [x] `bo_rig28.blend` scaled to `1.421m` (`min_z = 0.000`), 28 bones, 7 shape keys, 4 poses visually verified via Blender MCP `look`, exported `public/assets/bonkimals/models/bo.glb` (`304.1 KB`, well under `600 KB` budget)
- [ ] Batch apply same Blender MCP 28-bone rig + scale (`~1.42m`) + rigid facial weights + 7 shape keys + `.glb` export to remaining 7 plushies (`miu`, `mochi`, `bep`, `com`, `bong`, `hatde`, `bu`)
- [ ] Run LOD1 simplification (`≤ 1,500 tris`) + automated Playwright visual regression check (`tests/playwright/bonkimals-full-e2e.spec.ts`)

### 5.6 Three.js Runtime Integration (platform-web) ✅ COMPLETE
- [x] Expanded `bm-sim` `PoseTargets` (`neck`, `wrist_l/r`, `ankle_l/r`, `tail_01/02`, `ear_l/r`) and wired `sample_pose_targets` + `apply_pose_targets` to drive 28-bone motors from `.bin`
- [x] Verified `test_animation_gesture_verification` (7/7) and `PlushieRigV2` runtime integration

---

## Phase 5.7: Party Animals Full-Experience Audit (Screens, Buttons, Camera, Arena) 🎯

> **Goal:** Lột xác toàn bộ trải nghiệm hình ảnh, UI/UX, camera và sàn đấu để tiệm cận chất lượng Party Animals.

### A. Màn hình Lobby (`BonkimalsLobbyPage.tsx`, `LobbySettingsPanel.tsx`, `PlushieRosterModal.tsx`)
- **Hiện tại:** Đã có 3D overview, settings panel, roster modal, 360° preview.
- **Cần nâng cấp để tiệm cận Party Animals:**
  - [ ] Thu gọn form cài đặt vào drawer/modal sạch sẽ; ưu tiên không gian cho **3D Live Stage** chiếm ≥ 75% viewport.
  - [ ] Nút CTA chính (`PLAY` / `READY`) to rõ, cố định góc dưới phải, có tactile press animation + trạng thái loading/ready trực quan.
  - [ ] Màn chọn nhân vật/phụ kiện (`PlushieRosterModal`): nền studio ấm, spotlight rim-light, xoay 360° mượt, preview animation `celebrate` khi chọn nhân vật.

### B. Màn hình Trong trận & Các Button HUD (`MatchHudOverlay.tsx`, `DesktopKeyHints.tsx`, `StaminaRingHud.tsx`, `EmoteWheelHud.tsx`, `VirtualJoystick.tsx`, `PauseSettingsModal.tsx`)
- **Hiện tại:** Đủ chức năng (stamina ring, dizzy, kill feed, countdown, emote wheel, remap, virtual joystick).
- **Cần nâng cấp để tiệm cận Party Animals:**
  - [ ] **Diegetic / Minimal HUD:** Giảm chữ và badge thừa; đưa stamina ring gọn gần nhân vật hoặc góc dưới; ẩn `DesktopKeyHints` sau 10s đầu trận (chỉ hiện khi giữ `H` hoặc trong Pause).
  - [ ] **Visual Feedback thay chữ:** Choáng (dizzy) thể hiện bằng sao xoay 3D + mắt `eyes_x` rõ nét; nút `Emote`, `Pause`, `Settings` đồng bộ icon gọn, không che góc nhìn sàn đấu trên mobile 320px.
  - [ ] **Kill Feed:** Chuyển sang dạng icon gọn (avatar người hạ → icon đòn/vũ khí → avatar nạn nhân), tự fade mượt sau 3.5s.

### C. Camera (`StageCamera.ts`) ✅ DONE
- **Hiện tại:** Đã có `orbitYaw/Pitch`, `koPulseRemaining` slow-mo (`0.35×`), group framing, `updateLobby`/`updateTitle`.
- **Đã nâng cấp tiệm cận Party Animals:**
  - [x] **Spring-damped Dynamic Framing:** Tự động zoom in kịch tính khi còn 2 người solo (`minZoom = 0.68`), zoom out mượt khi 8 người tản rộng.
  - [x] **Impact Feedback:** Nối `ScreenShake` và **FOV punch** (`triggerFovPunch`) khi dash / dropkick / KO.
  - [x] **Camera Clamp & Water Safety:** Clamp `MIN_CAMERA_HEIGHT` và `MIN_ORBIT_PITCH`/`MAX_ORBIT_PITCH` ở mọi góc orbit.

### D. Sàn đấu & Ánh sáng (`ArenaRenderer.ts`, `ArenaBackdropAndProps.ts`, `arenaThemes.ts`, `VfxSystem.ts`)
- **Hiện tại:** 3 mode (`plushie_knockout`, `color_rush`, `gummy_candy_rush`), rising water surge, landmarks.
- **Cần nâng cấp để tiệm cận Party Animals:**
  - [ ] **Toy-Box Lighting & Material Polish:** Hemisphere + warm key directional light + soft contact shadow dưới chân plushie (giúp định vị chiều cao khi nhảy/dropkick chính xác).
  - [ ] **Mép sàn & Cơ chế tương tác:** Thêm highlight mép sàn (ledge grab/climb), hiệu ứng nước bắn/khói bụi khi tiếp đất hoặc rơi xuống nước, và viền cảnh báo vùng thu hẹp/khí độc rõ ràng.
  - [ ] **Đạo cụ & Hazard động:** Sàn nghiêng, băng trơn, vật cản quét ngang để tạo tình huống vật lý hỗn loạn vui nhộn.

### E. Màn hình Kết quả (`ResultsPodium.tsx`) ✅ DONE
- **Hiện tại:** Có podium hiển thị thứ hạng.
- **Đã nâng cấp tiệm cận Party Animals:**
  - [x] **Interactive Photo-op Podium:** Thêm nút `📸 Chụp ảnh / Photo-op` kèm hiệu ứng flash máy ảnh chụp kỷ niệm + thanh thao tác 1-click `Đấu lại (Rematch)` / `Đổi Map` / `Về Lobby`.

### F. Automated Visual & Regression Gate (`tests/playwright/bonkimals-full-e2e.spec.ts`)
- [ ] Duy trì test Playwright tự động kiểm tra: tải `.glb` không lỗi, WebGL render non-blank, các button chính (Lobby → Room → Pause → Remap → Emote) hoạt động ở cả Desktop và Mobile 320px, không có console/page error.

---

## Phase 6: Content Expansion (Week 5-7)

### 6.1 8 New Maps (Verticality, Moving Platforms, Vehicles)
**Files:** `games/bonkimals/maps/*.json`, `bm-sim/src/lib.rs` (load_map_config)

### 6.2 7 New Hazards
- Lasers, crushers, pendulums, rotating blades, fire, oil slicks, trampolines
**Files:** `bm-sim/src/hazards.rs`, map JSONs

### 6.3 Seasonal Event Pipeline
- Map skins, limited-time modes, cosmetic rewards
**Files:** New `events.rs`, `modes.rs`

### 6.4 Custom Mutator System ✅ DONE
- No weapons, one-hit KO, drunk mode, reverse controls, insta-kill, low gravity, friendly fire
- [x] `MutatorConfig` in `bm-sim/src/modes.rs` wired into `BMWorld` (`bm-sim/src/lib.rs`)
- [x] `BMMutatorConfig` added to `RoomConfig` in `bm-protocol/src/lib.rs` (auto-exported to TS via `ts-rs`) and wired into `bm-realtime/src/simulation.rs`
**Files:** `bm-sim/src/modes.rs`, `bm-sim/src/lib.rs`, `bm-protocol/src/lib.rs`, `bm-realtime/src/simulation.rs`

---

## Phase 7: Customization & Progression (Week 6-9) ✅ CORE UI + PROTOCOL DONE

### 7.1 Plushie Roster (8 Base + Unique Stats) ✅ DONE
**Files:** `bm-protocol/src/progression.rs`, `bm-sim/src/ragdoll.rs`, `platform-web` (`PlushieRosterModal.tsx`)

### 7.2 Costume System (Head/Body/Accessory, Rarity, Preview) ✅ DONE
**Files:** `bm-protocol/src/progression.rs`, `platform-web/src/features/bonkimals/lib/bonkimalsProgression.ts`, `BattlePassModal.tsx`

### 7.3 Emote Wheel (12 Slots, Unlockable) ✅ DONE
**Files:** `bm-protocol/src/progression.rs`, `platform-web/src/features/bonkimals/components/EmoteWheelHud.tsx`

### 7.4 Battle Pass (Seasonal, 100 Tiers, Free/Premium) ✅ DONE
**Files:** `bm-protocol/src/progression.rs`, `platform-web/src/features/bonkimals/components/BattlePassModal.tsx`, `bonkimalsProgression.test.ts`

### 7.5 Currency + Shop + Daily/Weekly Challenges ✅ DONE
**Files:** `bm-protocol/src/progression.rs`, `platform-web/src/features/bonkimals/lib/bonkimalsProgression.ts`, `BattlePassModal.tsx`

---

## Phase 8: Networking & Polish (Week 8-11)

### 8.1 Delta Snapshot Compression + Interest Management ✅ DONE
**Files:** `bm-protocol/src/delta.rs`, `bm-protocol/src/packet.rs`
- [x] `RoomDeltaSnapshot`, `compute_room_delta`, `apply_room_delta`, `SnapshotDeltaEncoder` (keyframe + delta)
- [x] `BinaryPacketPayload::DeltaSnapshot` variant + binary packet roundtrip & size reduction tests

### 8.2 Server Rewind / Lag Compensation ✅ DONE
**Files:** `bm-sim/src/lib.rs` (`position_history` 60-tick ring buffer, `rewind_player_position`), `bm-sim/tests/test_phase8_rewind.rs`

### 8.3 Dedicated Server + WebRTC TURN Relay ✅ DONE
**Files:** `bm-realtime/src/http_routes.rs` (`GET /api/bonkimals/ice-servers` via `WEBRTC_STUN_URL` / `WEBRTC_TURN_URLS` / `WEBRTC_TURN_USERNAME` / `WEBRTC_TURN_CREDENTIAL` with fallback to `BONKIMALS_*`, 900 GB monthly quota protection)
- [x] Endpoint `GET /api/bonkimals/ice-servers` with multi-format URL parser (comma-separated & JSON array)
- [x] In-memory quota guard (auto-disables TURN when monthly limit reaches 900 GB to prevent surprise billing)
- [x] Unit tests in `http_routes.rs` verifying 900 GB threshold and multi-format URL parsing

### 8.4 Host Migration with State Transfer ✅ DONE
**Files:** `bm-realtime/src/room_manager.rs`, `bm-realtime/src/http_routes.rs` (`try_migrate_host`)

### 8.5 Replay System (Seed + Input Log → Viewer) ✅ BACKEND DONE
**Files:** `bm-protocol/src/delta.rs` (`MatchReplayLog`), `bm-realtime/src/simulation.rs` (`replay_log`, `export_replay_bytes`)

### 8.6 Full Audio System
- Footsteps (material-based, velocity-scaled)
- Impacts (per-surface, per-weapon, velocity-layered)
- Voice/grunts (character-specific)
- Adaptive music (ambient→tension→climax)
**Files:** platform-web (Three.js + Web Audio), `bm-protocol` SimEvent

### 8.7 Full VFX System
- Hit sparks, slash trails, explosion rings
- Screen shake, chromatic aberration
- Post-process (bloom, vignette, color grading, KO slow-mo)
**Files:** platform-web (Three.js shaders)

### 8.8 Dynamic Camera
- FOV zoom (dash), shake, look-ahead, smooth follow
**Files:** platform-web (Three.js camera controller)

---

## Phase 9: Accessibility & Platform (Week 10-12) 🚧 CORE DONE

### 9.1 Gamepad Support (SDL/Gamepad API) ✅ DONE
- Deadzone (`gamepadDeadzone`), remap support in `useBonkimalsInput.ts` & `bonkimalsSettings.ts`
**Files:** `platform-web` (`useBonkimalsInput.ts`, `bonkimalsSettings.ts`)

### 9.2 Keyboard Remap Settings UI ✅ DONE
**Files:** `platform-web/src/features/bonkimals/components/RemapButtons.tsx`, `bonkimalsKeymap.ts`

### 9.3 Colorblind Shaders (3 Types + Custom) ✅ DONE
**Files:** `platform-web/src/features/bonkimals/lib/bonkimalsSettings.ts` (`COLORBLIND_CSS_FILTERS`, `getColorblindFilterCss`), `bonkimalsAccessibility.test.ts`

### 9.4 UI Scale Slider + Text Size ✅ DONE
**Files:** `platform-web/src/features/bonkimals/lib/bonkimalsSettings.ts` (`uiScale` clamped `0.8..1.4`)

### 9.5 One-Button Simplified Mode ✅ DONE
**Files:** `platform-web/src/features/bonkimals/lib/bonkimalsSettings.ts` (`oneButtonMode`)

### 9.6 Localization Pipeline (VI / EN) ✅ DONE
**Files:** `platform-web` (`useLanguage()` bilingual VI/EN across Lobby, HUD, Battle Pass, Podium, Settings)

---

## Phase 10: AI/ML Enhancements (Bonus - NVIDIA Free Resources)

### 10.1 NVIDIA PhysicsNeMo / Modulus
- Train ML surrogate for ragdoll pose prediction
- Reduce WASM compute budget

### 10.2 NVIDIA Maxine / Audio2Face
- AI-driven facial animation from voice
- Real-time lip sync + expression

### 10.3 NVIDIA Omniverse / USD Pipeline
- Universal Scene Description for asset interchange
- Collaborative Blender-Maya-Houdini workflow

### 10.4 DLSS / Frame Generation (WebGPU) 🚧 DETECT READY
- [x] WebGPU feature detection + WebGL2/2D fallback (`rendererCapabilities.ts` + Vitest)
- [ ] Three.js WebGPU backend integration (when WebGPU renderer stabilizes)

---

## Immediate Next Steps (This Session)

1. **Complete Phase 4 remaining items:**
   - Create `games/bonkimals/bm-sim/data/weapon_movesets.json` with weapon-specific movesets
   - Implement projectile arc physics in `bm-sim/src/weapons.rs` / `hazards.rs`
   - Add friendly fire toggle in `bm-sim/src/modes.rs`
   - Integrate Team Outline Shader in platform-web

2. **Phase 5 Asset Production (Priority):**
   - Setup Blender MCP pipeline (`uvx blender-mcp`)
   - Rig 28-bone armature matching canonical indices
   - Author animation clips (40+ clips at 30fps)
   - Generate server pose tables (`anim/<clip>.bin`)
   - GLTF optimization pipeline

3. **Phase 6 Content Expansion:**
   - Design 8 new maps with verticality/moving platforms
   - Implement 7 new hazard types

---

## Resource Links

| Resource | Purpose |
|----------|---------|
| `uvx blender-mcp` | Blender automation via MCP |
| `@gltf-transform/cli` | GLTF optimization |
| `gltf-validator` | Asset validation |
| NVIDIA PhysicsNeMo | ML physics surrogates |
| NVIDIA Modulus | Physics-informed ML |
| NVIDIA Maxine | AI video/audio |
| NVIDIA Omniverse | USD pipeline |
| Rapier3D enhanced-determinism | Cross-platform determinism |
| `ts-rs` | Rust → TypeScript types |
| `wasm-bindgen` | WASM export |

---

*This plan will be executed systematically with TDD. Each test written first, seen failing, then minimal implementation. No production code before failing test.*