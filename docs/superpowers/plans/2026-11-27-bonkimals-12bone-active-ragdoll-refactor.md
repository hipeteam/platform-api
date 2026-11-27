# Bonkimals 12-Bone Active Ragdoll & Base Chibi Rig Refactor Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:subagent-driven-development` (recommended) or `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Refactor Bonkimals from a mismatched 28-bone procedural-mesh prototype into a clean, Party Animals-grade **12-bone Active Ragdoll** driven by a single shared **Blender Chibi Base Mesh & Skeleton** with zero pose-layer fighting and exact physics-to-visual scale parity.

**Architecture:**
1. **Single Source of Truth (`rig_spec_12.json`):** One canonical JSON spec defines the 12 Tier-1 gameplay bone names, parent hierarchy, chibi rest offsets (`~1.1m` tall, soles at `y = 0.0`), joint anchors/limits, and collider dimensions consumed by Blender export scripts, Rust `bm-sim`, and Three.js `PlushieRigV2`.
2. **Lean Physics (`bm-sim`):** Replace the 28-rigid-body / 27-joint rig with **12 rigid bodies + 11 impulse joints** (`pelvis`, `spine`, `chest`, `head`, `upper_arm_l/r`, `forearm_l/r`, `thigh_l/r`, `shin_l/r`). Cut Rapier3D solver load by ~57% (96 bodies vs 224 bodies in an 8-player match), eliminate Frame-1 self-collision explosions, and tune chibi center-of-mass & PD motors for snappy Party Animals wobble.
3. **Single-Truth Rendering (`PlushieRigV2`):** When physics `rigPoses` (12 quats) are active, Three.js applies Rapier3D poses directly with **bind/rest-pose delta compensation** — no competing `AnimationMixer` on Tier-1 bones and no sinusoidal `applyFootGroundIk`. Tier-2 cosmetic bones (`fx_ear_l/r`, `fx_tail_1/2`, `fx_cheek_l/r`, `fx_belly`) run exclusively on client-side `VerletSpringSolver`.
4. **Shared Blender Base Chibi Rig:** Author 1 sculpted quad-topology Chibi Base Mesh (~4,000 tris) + 1 canonical Armature (`12 Tier-1` + cosmetic `fx_`/`socket_` bones) + 14 core 30fps animation clips in Blender, then derive species variants (ears/tail/snout/albedo) sharing 100% of weights and animations.

**Tech Stack:** Rust (`bm-protocol`, `bm-sim`, `bm-realtime`, `rapier3d` with `enhanced-determinism`, `wasm-bindgen`, `ts-rs`), TypeScript/Three.js (`PlushieRigV2`, `rigPoseMath`, `StageActorManager`), Blender Python (`bpy` / Blender MCP), `@gltf-transform/cli`, `gltf-validator`.

**Spec / Baseline References:**
- System Index: `platform-api/docs/superpowers/SYSTEM_INDEX.md`
- Gap Master: `platform-api/docs/superpowers/BONKIMALS_GAP_MASTER.md`
- 3D Pipeline Contract: `platform-api/.agents/skills/bonkimals-3d-pipeline/SKILL.md` (to be updated to 12-bone Tier-1 contract in Task 1)

## Global Constraints

- **Pure Rust & WASM Determinism:** `bm-sim` must compile cleanly for both native (`x86_64`) and `wasm32-unknown-unknown` with `enhanced-determinism` intact.
- **No Unapproved Dependencies:** Do not add new Cargo crates or npm packages. Reuse existing `rapier3d`, `nalgebra`, `ts-rs`, `three`, `@gltf-transform/cli`, `gltf-validator`.
- **Single-Source Proportions:** Character height is `~1.10m` (`pelvis` at `y = 0.34m`, `head` center at `y = 0.80m`, soles at `y = 0.00m`, `+Y` up, `+Z` forward). No hardcoded 2.0m human offsets anywhere.
- **Asset Budget:** LOD0 `3,500–5,500 tris`, `.glb <= 600 KB`, `0` errors in `gltf-validator`. Heavy binary assets (> 1 MB) never committed to Git (sync via R2 per `heavy-assets-r2.md`).
- **CI Parity Gates:** Every Rust task passes `cargo test -p <crate>`; final gate passes `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown`, and `npm run verify:ci` in `platform-web`.

## Review Focus

1. **Blender Bind-Pose vs Rapier3D Axis Mismatch:** Blender bones often have non-identity local rest rotations (`bone.quaternion != identity` in GLB). Directly overwriting `bone.quaternion` with `invParent * worldQuat` twists meshes into pretzels. → Pinned by unit test `bindPoseDeltaMapping` in Task 3.
2. **Floating / Sinking Pelvis After Chibi 1.1m Resize:** Hardcoded `RESTING_PELVIS_Y = 0.393` in `StageActorManager.ts` was calibrated for the old 2.0m rig. → Pinned by standing-height settlement test in Task 2 and `resolveFootHeightY` test in Task 3.
3. **Binary Packet & Delta Codec Length Drift:** `bm-protocol` encodes `rig_poses` as fixed/length-prefixed `PackedQuat` arrays; mismatched length (12 vs 28) breaks WebSocket decode on `platform-web`. → Pinned by round-trip encode/decode tests in Task 1 (Rust + TS `binaryCodec.test.ts`).
4. **Spawn / KO Self-Collision Explosion:** Even with 12 bodies, adjacent colliders (`pelvis` ↔ `spine`, `pelvis` ↔ `thigh`) overlap at joint anchors if collider radii exceed bone lengths. → Pinned by `test_live_spawn_stability` and `test_self_collision` in Task 2.
5. **WASM & Native Snapshot Divergence:** Switching `pose_library.rs` `.bin` format from 28 bones to 12 bones must keep `include_bytes!` / loader deterministic on `wasm32`. → Pinned by `determinism.rs` and `wasm-pack` build + `wasmPrediction.test.ts` in Task 2 & Task 3.

---

### Task 1: Canonical 12-Bone Chibi Spec & Protocol Refactor (`bm-protocol`)

**Files:**
- Create: `platform-api/games/bonkimals/maps/rig_spec_12.json`
- Modify: `platform-api/games/bonkimals/bm-protocol/src/lib.rs` (`RIG_BONE_COUNT`, `RIG_BONE_NAMES`)
- Modify: `platform-api/games/bonkimals/bm-protocol/src/packet.rs` (compact 12-bone packing)
- Modify: `platform-api/games/bonkimals/bm-protocol/src/delta.rs` (delta snapshot 12-bone bounds)
- Modify: `platform-api/.agents/skills/bonkimals-3d-pipeline/SKILL.md` (update Tier-1 contract from 28 → 12)
- Regenerate: `platform-web/src/features/bonkimals/transport/protocol.generated.ts`
- Test: `platform-api/games/bonkimals/bm-protocol/src/packet.rs` (unit tests), `platform-web/src/features/bonkimals/__tests__/binaryCodec.test.ts`

**Interfaces:**
- Produces:
  - `bm_protocol::RIG_BONE_COUNT: usize = 12`
  - `bm_protocol::RIG_BONE_NAMES: [&str; 12] = ["pelvis", "spine", "chest", "head", "upper_arm_l", "forearm_l", "upper_arm_r", "forearm_r", "thigh_l", "shin_l", "thigh_r", "shin_r"]`
  - `rig_spec_12.json` schema: `{ version: 2, height_m: 1.10, bones: [{ index, name, parent, rest_world_pos, collider, mass_density, joint_anchor_parent, joint_anchor_child, joint_limits }] }`

- [ ] **Step 1: Author `rig_spec_12.json` with exact chibi 1.10m proportions**
  Define all 12 Tier-1 bones (`pelvis` at `[0, 0.34, 0]`, `spine` `[0, 0.48, 0]`, `chest` `[0, 0.62, 0]`, `head` `[0, 0.84, 0]`, arms at `x = ±0.26 / ±0.42`, legs at `x = ±0.15, y = 0.24 / 0.11`) so collider bottoms rest cleanly at `y = 0.00m` with zero inter-bone overlap at rest.
- [ ] **Step 2: Write failing protocol tests for 12-bone packet round-trip**
  In `bm-protocol/src/packet.rs`, assert `RIG_BONE_COUNT == 12`, `RIG_BONE_NAMES.len() == 12`, and `CompactPlayerSnapshot` binary encode/decode preserves all 12 `PackedQuat` entries with payload size `< 60%` of the old 28-bone packet.
- [ ] **Step 3: Run `cargo test -p bm-protocol` to confirm RED**
  Run: `cargo test -p bm-protocol`
  Expected: FAIL (`RIG_BONE_COUNT` is still 28).
- [ ] **Step 4: Update `bm-protocol` constants, packet/delta codecs, and regenerate `protocol.generated.ts`**
  Update `RIG_BONE_COUNT = 12`, `RIG_BONE_NAMES`, and packet/delta serialization. Update `bonkimals-3d-pipeline/SKILL.md` Section 1.1 to match.
- [ ] **Step 5: Run tests to confirm GREEN & commit**
  Run: `cargo test -p bm-protocol` and in `platform-web`: `npx vitest run src/features/bonkimals/__tests__/binaryCodec.test.ts`
  Expected: PASS. Commit changes.

---

### Task 2: Lean 12-Bone Active Ragdoll & Chibi-Scale Physics (`bm-sim`)

**Files:**
- Modify: `platform-api/games/bonkimals/bm-sim/src/ragdoll.rs` (shrink `bone_idx`, `joint_idx`, `REST_OFFSETS`, `JOINT_ANCHORS`, `RigHandles`, `RigBuilder`, `apply_pose_targets`, `compute_pose_targets`)
- Modify: `platform-api/games/bonkimals/bm-sim/src/pose_library.rs` (switch `.bin` pose table reader from 28 → 12 bones + procedural fallback matching 12-bone indices)
- Modify: `platform-api/games/bonkimals/bm-sim/src/lib.rs` (update rig bone accessors, grab anchors on `forearm_l/r`, slap hitboxes, and chibi capsule/ground raycast heights)
- Modify: `platform-api/games/bonkimals/bm-realtime/src/match_actor.rs` (if referencing 28-bone count)
- Test: `bm-sim/tests/phase1_rig_expansion.rs`, `bm-sim/tests/test_live_spawn_stability.rs`, `bm-sim/tests/test_self_collision.rs`, `bm-sim/tests/determinism.rs`, `bm-sim/tests/test_variable_jump_and_ragdoll_feel.rs`

**Interfaces:**
- Consumes: `bm_protocol::RIG_BONE_COUNT` (12), `rig_spec_12.json` chibi coordinates.
- Produces:
  - `RigHandles::bones: [RigidBodyHandle; 12]`
  - `RigHandles::joints: Vec<ImpulseJointHandle>` (length 11)
  - `RigBuilder::get_rig_poses(&RigHandles, &RigidBodySet) -> Vec<[f32; 4]>` (length 12)
  - Verified steady-state `pelvis.y` on `floor_y = 0.0` (target `~0.34 ± 0.03m`)
  - Rebuilt WASM package in `platform-web/src/features/bonkimals/wasm/` via `npm run build:wasm`

- [ ] **Step 1: Update & run rig/stability tests (RED)**
  Update `phase1_rig_expansion.rs` to assert 12 bones + 11 joints + chibi head height `~0.80–0.90m` (not `1.9m`), and assert `test_live_spawn_stability` settles with `pelvis.y` in `[0.28, 0.40]` and vertical velocity `< 0.05 m/s` after 1.0s.
  Run: `cargo test -p bm-sim --test phase1_rig_expansion --test test_live_spawn_stability`
  Expected: FAIL.
- [ ] **Step 2: Refactor `ragdoll.rs` to 12 rigid bodies + 11 joints at chibi scale**
  - Use exact chibi `REST_OFFSETS`, `JOINT_ANCHORS`, and non-overlapping capsule/ball colliders from `rig_spec_12.json`.
  - Mass distribution: heavy `pelvis` (`density = 5.5`) + moderate `spine`/`chest` (`2.6`) + lighter `head` (`1.6`) and limbs (`0.8–1.1`) for natural Party Animals low-COM balance.
  - Tune upright PD torque and joint motor stiffness/damping (`stiffness` scaled to chibi moment of inertia) so characters stand firmly without vibrating and flop comically when `muscle_strength` drops on stun/KO.
- [ ] **Step 3: Refactor `pose_library.rs` and `lib.rs` for 12-bone pose tables**
  - Map `ClipId` sampling cleanly onto 12-bone `PoseTargets` (`spine`, `chest`, `head`, `shoulder_l/r`, `elbow_l/r`, `hip_l/r`, `knee_l/r`).
  - Update combat hitboxes (`forearm_l/r`, `head`, `shin_l/r`) and grab joints to use the 12-bone handles.
- [ ] **Step 4: Run full Rust sim + realtime tests and WASM check (GREEN)**
  Run:
  ```powershell
  cargo test -p bm-sim
  cargo test -p bm-realtime
  cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown
  ```
  Expected: All PASS, 0 warnings.
- [ ] **Step 5: Rebuild WASM artifact for `platform-web` & commit**
  Run in `platform-web`: `node scripts/build-wasm.mjs` (or `npm run build:wasm`). Commit backend + wasm changes.

---

### Task 3: Single-Truth Three.js Rig Mapping & Bind-Pose Compensation (`platform-web`)

**Files:**
- Modify: `platform-web/src/features/bonkimals/three/rigPoseMath.ts` (remove 28-bone legacy branching, implement `blendTier1RigPoses` with bind-pose/rest-pose delta compensation, update `computePhysicsBlendWeight` so physics is authoritative during gameplay)
- Modify: `platform-web/src/features/bonkimals/three/PlushieRigV2.ts` (capture `restWorldQuat` / `restLocalQuat` per bone on GLB attach; disable `AnimationMixer` when physics `rigPoses` are driving Tier-1; **delete `applyFootGroundIk`**; keep `VerletSpringSolver` strictly on Tier-2 `fx_*` bones)
- Modify: `platform-web/src/features/bonkimals/three/StageActorManager.ts` (update `RESTING_PELVIS_Y` to measured chibi value from Task 2)
- Test: `platform-web/src/features/bonkimals/three/__tests__/rigPose28Mapping.test.ts` (rename/update to `rigPose12Mapping.test.ts`), `platform-web/src/features/bonkimals/__tests__/wasmPrediction.test.ts`

**Interfaces:**
- Consumes: 12-element `rigPoses: ReadonlyArray<readonly [number, number, number, number]>` from `bm-sim` / WebSocket snapshot.
- Produces:
  - `blendTier1RigPoses(bonesByName, rigPoses, rootQuat, physicsWeight, restWorldQuats?)` — computes delta from neutral world frame and applies it cleanly onto any Blender-exported bone regardless of bone roll / rest orientation.
  - Zero sinusoidal foot-IK fighting (`applyFootGroundIk` removed).

- [ ] **Step 1: Write failing unit tests for bind-pose-safe 12-bone mapping**
  In `rigPose12Mapping.test.ts`:
  - Test 1: Given a GLB bone hierarchy with non-identity Blender rest rotations (e.g., `upper_arm_l` rolled 90° around Z), passing identity `rigPoses` (`[0,0,0,1]` for all 12 bones) preserves the exact GLB rest pose (zero mesh twist).
  - Test 2: Passing a 45° X rotation on `upper_arm_l` rotates the arm 45° forward in character space regardless of bone roll.
  - Test 3: `PlushieRigV2.updateFrame` with 12 `rigPoses` does NOT overwrite `thigh_l`/`shin_l` with sinusoidal `applyFootGroundIk`.
- [ ] **Step 2: Run Vitest to confirm RED**
  Run: `npx vitest run src/features/bonkimals/three/__tests__/rigPose12Mapping.test.ts`
  Expected: FAIL.
- [ ] **Step 3: Implement bind-pose-safe `blendTier1RigPoses` and clean up `PlushieRigV2.ts` & `StageActorManager.ts`**
  - Store `restWorldQuats` in `PlushieRigV2.captureRestPoses()`.
  - Apply formula per Tier-1 bone `i`: `targetWorld = rootQuat * simDeltaWorld[i] * restWorldQuat[i]`, convert to parent-local space, and `slerp` by `physicsWeight` (`0.85–1.0` in active play).
  - Remove `applyFootGroundIk` and `applySingleLegGroundIk`.
  - Update `RESTING_PELVIS_Y` in `StageActorManager.ts` to the measured Task 2 value.
- [ ] **Step 4: Run frontend Bonkimals unit tests (GREEN) & commit**
  Run: `npx vitest run src/features/bonkimals`
  Expected: All PASS. Commit changes.

---

### Task 4: Blender Base Chibi Mesh + Shared 15-Bone Armature + 14 Core Clips

**Files:**
- Create: `platform-web/scripts/blender/sources/bonkimals_base_chibi.blend` (1 master sculpted chibi base mesh ~4,000 tris, clean quad topology, non-overlapping UVs, 7 facial morph targets, 1 canonical Armature: 12 Tier-1 + `fx_ear_l/r`, `fx_tail_1/2`, `socket_head`, `socket_hand_l/r`)
- Modify: `platform-web/scripts/blender/bake_bonkimals_glb.py` (read `rig_spec_12.json`, validate bone names/heights/weights, export 12-bone `anim/*.bin` at 30fps into `platform-api/games/bonkimals/maps/anim/` and `platform-web/public/assets/bonkimals/anim/`, export optimized `.glb`)
- Modify: `platform-web/scripts/blender/validate_bonkimals_assets.mjs` (enforce 12-bone Tier-1 contract, height `1.0–1.2m`, soles at `y = 0`, `<= 5,500 tris`, `<= 600 KB`)
- Export pilot character: `platform-web/public/assets/bonkimals/models/bo.glb` (+ `bo_lod1.glb`)

**Interfaces:**
- Consumes: `platform-api/games/bonkimals/maps/rig_spec_12.json`.
- Produces:
  - Validated `bonkimals_base_chibi.blend` master template.
  - 14 high-craft 30fps `.bin` pose tables (`idle`, `walk`, `run`, `jump_start`, `jump_air`, `land`, `punch_l`, `punch_r`, `headbutt`, `grab_reach_l`, `grab_reach_r`, `carry_overhead`, `throw`, `ko_sleep`, `get_up_front`).
  - Validated pilot `bo.glb` passing `gltf-validator` with 0 errors.

- [ ] **Step 1: Build/refine `bonkimals_base_chibi.blend` via Blender MCP / Python script**
  - Proportions: plump chibi torso, rounded stubby paws, large expressive head (`1:1.1` ratio), soles resting at `y = 0.0`, exact bone positions from `rig_spec_12.json`.
  - Clean automatic + smoothed weight painting across the 12 Tier-1 bones + Tier-2 `fx_ear_*`/`fx_tail_*`.
  - Author/retarget the 14 core 30fps animation clips with clear anticipation, weight shift, and follow-through (root motion disabled).
- [ ] **Step 2: Update `bake_bonkimals_glb.py` and export `bo.glb` + 12-bone `anim/*.bin`**
  Run:
  ```powershell
  blender --background --python scripts/blender/bake_bonkimals_glb.py -- `
    --input scripts/blender/sources/bonkimals_base_chibi.blend `
    --output public/assets/bonkimals/models/bo.glb `
    --anim-dir public/assets/bonkimals/anim `
    --api-anim-dir ../platform-api/games/bonkimals/maps/anim
  ```
- [ ] **Step 3: Optimize & gate with `gltf-validator` and `gltf-transform`**
  Run:
  ```powershell
  npx gltf-validator public/assets/bonkimals/models/bo.glb
  npx gltf-transform inspect public/assets/bonkimals/models/bo.glb
  node scripts/blender/validate_bonkimals_assets.mjs --species bo
  ```
  Expected: Exit code `0`, `0` errors, `<= 5,500 tris`, `<= 600 KB`.
- [ ] **Step 4: Re-run `cargo test -p bm-sim` with the new 12-bone `.bin` pose tables & commit**
  Run: `cargo test -p bm-sim`
  Expected: PASS. Commit changes.

---

### Task 5: Vertical Slice — Gym Arena Feel Tuning & Live Browser Verification

**Files:**
- Modify (tuning only): `platform-api/games/bonkimals/bm-sim/src/ragdoll.rs` (PD stiffness, damping, upright torque, walk/run stride force, jump impulse)
- Modify (tuning only): `platform-api/games/bonkimals/bm-sim/src/lib.rs` (punch hitstop, knockback, grab/carry/throw impulse)
- Test: Live Playwright / browser visual check on `bouncy_arena` (2 players: `bo` vs bot) + `bm-sim` gameplay feel tests

**Interfaces:**
- Consumes: Task 2 physics + Task 3 rig mapping + Task 4 `bo.glb` & 14 `.bin` clips.
- Produces: Verified playable Vertical Slice with clean movement, punches, grabs, throws, and KO recovery.

- [ ] **Step 1: Run local dev stack (`platform-api` + `platform-web`) and inspect `bo` in 1v1 match**
  Verify in browser:
  - Standing idle: feet sit cleanly on floor, zero jitter, ears/tail bounce softly.
  - Running & sharp turns: character leans into turns with cute waddle, zero foot-sliding or limb twisting.
  - Punch / Headbutt: clear wind-up, visible impact hitstop, opponent flinches/flies proportionally.
  - Grab / Carry / Throw: hands reach target cleanly, lifting doesn't explode physics, spinning throw launches opponent off ledge.
  - KO & Wakeup: ragdoll flops naturally without exploding, stands back up smoothly.
- [ ] **Step 2: Iterate PD motor & combat constants until core loop feels great, keeping all `bm-sim` tests green**
  Run: `cargo test -p bm-sim`
- [ ] **Step 3: Capture before/after screenshot evidence & verify performance (`>= 55 fps`, `<= 150 draw calls`)**
- [ ] **Step 4: Commit tuned constants**

---

### Task 6: Roll Out Shared Base Rig to Remaining Species & Full CI Parity Gate

**Files:**
- Modify/Generate: `platform-web/scripts/blender/bake_all_plushies.ps1` (batch-generate species variants from `bonkimals_base_chibi.blend` by swapping head/ear/tail/albedo modules while reusing 100% of weights & 12-bone skeleton)
- Update: `platform-web/public/assets/bonkimals/models/*.glb` (check R2 quota via `npm run assets:check` before syncing any heavy assets)
- Verify: Full Rust + Frontend CI parity

- [ ] **Step 1: Run `npm run assets:check` in `platform-web`**
  Ensure R2 quota is well under 8.5 GB before generating/syncing all species `.glb` files.
- [ ] **Step 2: Batch-export and validate all active species `.glb` models**
  Run `npx gltf-validator public/assets/bonkimals/models/*.glb` — must exit `0` with `0` errors.
- [ ] **Step 3: Run full Backend CI Parity Gate (`platform-api`)**
  ```powershell
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown
  ```
- [ ] **Step 4: Run full Frontend CI Parity Gate (`platform-web`)**
  ```powershell
  npm run verify:ci
  ```
- [ ] **Step 5: Commit & summarize results**
