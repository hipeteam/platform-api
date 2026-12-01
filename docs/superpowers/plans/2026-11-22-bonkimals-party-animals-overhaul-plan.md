# Bonkimals Party Animals Parity Overhaul Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Đập bỏ các logic giả lập 2D cũ và lỗi đồng bộ xương/camera để đưa cảm giác di chuyển, vật lý active ragdoll 28 xương, animation thú bông và điều khiển camera của Bonkimals trên Web tiệm cận Party Animals.

**Architecture:** Hợp nhất 100% mô phỏng trận đấu (cả chơi nhanh/Bot offline lẫn Online) trên cùng một nhân vật lý Pure Rust Rapier3D (`bm-sim` / `bm_sim.wasm`), nâng cấp locomotion từ gán vận tốc tức thời sang gia tốc + quán tính + ma sát bề mặt, đồng bộ tuyệt đối hợp đồng 28 xương (`RIG_BONE_NAMES`) + 49 animation clips giữa `bm-sim`, `.glb` và `PlushieRigV2`, và thiết kế lại `StageCamera` bám sát người chơi kết hợp cơ chế xoay camera không bị loạn chuột trên trình duyệt.

**Tech Stack:** Rust (`bm-protocol`, `bm-sim`, `rapier3d`, `wasm-bindgen`, `ts-rs`), TypeScript (`platform-web`, Three.js, React 18, Vitest, `@gltf-transform/core`, `gltf-validator`).

**Spec:** [`platform-api/docs/superpowers/specs/2026-11-22-bonkimals-party-animals-overhaul-design.md`](../specs/2026-11-22-bonkimals-party-animals-overhaul-design.md)

## Global Constraints

- Không thêm crate Rust mới hay gói npm mới ngoài workspace hiện có (`Cargo.toml` / `package.json`).
- Giữ nguyên determinism tuyệt đối của `bm-sim` giữa native (`x86_64`) và WebAssembly (`wasm32-unknown-unknown`).
- Không làm vỡ contract HTTP/WebSocket giữa `bm-realtime` và `platform-web` (mọi thay đổi protocol phải đồng bộ qua `ts-rs`).
- Tôn trọng `prefers-reduced-motion`, 320px mobile responsiveness, Light/Dark mode, và ngân sách hiệu năng Web (`>= 55 fps` với 8 thú, `.glb <= 600 KB` sau khi nén hoặc trong giới hạn đã duyệt).
- Mỗi task tuân thủ nghiêm ngặt TDD: viết test fail (`RED`) → chạy xác nhận fail → triển khai tối thiểu (`GREEN`) → chạy xác nhận pass → commit.
- Trước khi hoàn thành mỗi nhóm backend/frontend phải chạy đủ CI parity commands (`cargo fmt/clippy/test/wasm32` và `npm run verify:ci`).

## Review Focus

- **Lệch số lượng xương (12-bone legacy GLB vs 28-bone `rig_poses`):** Nếu một GLB cũ hoặc custom model chỉ có 12 xương (`pelvis..shin_r`) nhận mảng `rig_poses` 28 phần tử, `blendTier1RigPoses` phải map đúng theo tên xương qua bảng chỉ số ánh xạ (`28 -> 12`) chứ không được cắt `0..11` làm tay chân xoay loạn.
- **Mất đà trên sàn băng / đang bị đẩy văng (Knockback overwrite):** Locomotion gia tốc mới trong `bm-sim` không được ghi đè mất vận tốc knockback khi người chơi vừa bị đấm văng hoặc đang trượt trên sàn băng (`friction < 0.1`).
- **Xung đột chuột phải (Tap = Kick vs Drag = Orbit Camera):** Khi người chơi click nhanh chuột phải (`di chuyển chuột < 6px`) phải tung đòn Đá/Ném ngay lập tức; chỉ khi giữ và kéo `>= 6px` mới xoay camera và hủy trigger Kick lúc nhả chuột.
- **Nhân vật ở sát rìa võ đài hoặc bị văng xa:** `StageCamera` phải giữ local player nằm gọn trong khung hình (tâm camera không bao giờ bị kéo vượt quá `4.5m` khỏi local player) và không bị xuyên xuống dưới mặt sàn (`y >= MIN_CAMERA_HEIGHT`).
- **Fallback khi WebAssembly lỗi hoặc chưa tải xong ở phòng Bot:** Nếu `WasmWorld` không khởi tạo được (ví dụ môi trường test jsdom không hỗ trợ wasm), `LocalWasmMatchRunner` phải báo lỗi sạch hoặc fallback an toàn sang `PartyPhysicsEngine` mà không treo màn hình trắng.

---

## File Structure Map

### Backend (`platform-api/games/bonkimals/`)
- Modify: `bm-sim/src/ragdoll.rs` — Sửa mapping khớp `SPINE_02_SPINE_03` / `SPINE_03_NECK` / `NECK_HEAD`, tăng trọng tâm pelvis & độ đàn hồi joint, thêm hằng số locomotion (`GROUND_ACCEL`, `GROUND_DECEL`, `AIR_ACCEL`).
- Modify: `bm-sim/src/lib.rs` — Thay `set_linvel` bằng acceleration-based locomotion + surface friction scaling + forward lean torque; mở rộng `wasm_bindings::WasmWorld` (`new_with_mode`, `set_player_customization`, `step_and_drain_events`, `configure_arena_scale`).
- Create: `bm-sim/tests/test_inertia_locomotion.rs` — TDD tests cho gia tốc đề-pa, phanh quán tính, trượt băng, và bảo toàn knockback.
- Create: `bm-sim/tests/test_wasm_local_match.rs` — TDD tests cho API `BMWorld` dùng bởi `WasmWorld` ở chế độ Local/Bot (modes, bots, events drain).

### Frontend (`platform-web/src/features/bonkimals/` & `platform-web/scripts/blender/`)
- Modify: `src/features/bonkimals/three/rigPoseMath.ts` — Nâng cấp lên `RIG28_BONE_NAMES` + `RIG28_PARENT_INDEX`, thêm bộ map tường minh `28 -> 12` cho legacy GLB, tắt cộng dồn góc xoay thừa.
- Modify: `src/features/bonkimals/three/PlushieRigV2.ts` — Tách sạch 2 chế độ: Active Ragdoll (`rigPoses` 28 bones + blend GLB clip) vs Procedural/Lobby; loại bỏ xung đột `applyProceduralActionPose` khi đang có `rigPoses`.
- Modify: `src/features/bonkimals/three/StageActorManager.ts` — Tỷ lệ chiều cao 1:1 (`heightOffset = actor.z`), tắt waddle/roll giả trên root khi có `rigPoses` thật, truyền tọa độ thực `focusX = pos.sx`, `focusZ = pos.sz` (không nhân `0.25`).
- Modify: `src/features/bonkimals/three/StageCamera.ts` — Viết lại thuật toán bám local player (72% player + 28% group, clamp `4.5m`), auto-zoom mượt theo khoảng cách giao tranh, hỗ trợ chế độ Orbit Drag + Pointer Lock + Reset Orbit.
- Modify: `src/features/bonkimals/three/BonkimalsStage.tsx` — Xóa `window.addEventListener('mousemove')` trần; triển khai Right-Drag / Middle-Drag Orbit (ngưỡng `6px`) + Pointer Lock toggle (double-click / `Alt`) + phím xoay camera dự phòng.
- Modify: `src/features/bonkimals/hooks/useBonkimalsInput.ts` — Phối hợp ngưỡng `6px` cho chuột phải (Tap = Kick/Throw, Drag = Orbit Camera không bắn Kick).
- Create: `src/features/bonkimals/lib/localWasmMatchRunner.ts` — Bộ chạy trận Offline/Bot 60Hz sử dụng trực tiếp `WasmWorld` (`bm_sim.wasm`), xuất `LiveRenderFrame` + `MatchHudSnapshot` + `SimEvent` (`HitPause`, `ScreenShake`).
- Modify: `src/features/bonkimals/hooks/useRoomMatchLoop.ts` — Chuyển `startLocalMatch` sang dùng `LocalWasmMatchRunner` (chỉ fallback `PartyPhysicsEngine` khi WASM không khả dụng).
- Modify: `scripts/blender/validate_bonkimals_assets.mjs` & `scripts/blender/build_rigged_bonkimals_assets.mjs` — Chuẩn hóa 28 xương (`RIG_BONE_NAMES`) + 49 clips trên toàn bộ 14 GLB nhân vật.
- Create/Update Tests:
  - `src/features/bonkimals/three/__tests__/rigPose28Mapping.test.ts`
  - `src/features/bonkimals/three/__tests__/stageCameraFollow.test.ts`
  - `src/features/bonkimals/hooks/__tests__/mouseOrbitVsKick.test.ts`
  - `src/features/bonkimals/lib/__tests__/localWasmMatchRunner.test.ts`

---

## Phase 1: Sửa Tận Gốc Vật Lý Di Chuyển & Khớp 28 Xương (`bm-sim` Rust)

### Task 1: Acceleration & Inertia Locomotion + Surface Friction trong `bm-sim`

**Files:**
- Modify: `platform-api/games/bonkimals/bm-sim/src/ragdoll.rs:9-35`
- Modify: `platform-api/games/bonkimals/bm-sim/src/lib.rs:1680-1710`
- Test: `platform-api/games/bonkimals/bm-sim/tests/test_inertia_locomotion.rs`

**Interfaces:**
- Consumes: `BMWorld::step`, `BMWorld::process_input`, `MOVE_SPEED`, `AIR_CONTROL_FACTOR`, `arena_floor_collider` friction.
- Produces: Các hằng số `GROUND_ACCEL: f32 = 26.0`, `GROUND_DECEL: f32 = 18.0`, `AIR_ACCEL: f32 = 9.0`, `ICE_FRICTION_THRESHOLD: f32 = 0.15`, `ICE_CONTROL_MULT: f32 = 0.22`, và hàm thuần `pub fn compute_inertial_velocity(current: Vector3<f32>, desired: Vector3<f32>, is_grounded: bool, surface_friction: f32, dt: f32) -> Vector3<f32>`.

- [ ] **Step 1: Write the failing tests in `platform-api/games/bonkimals/bm-sim/tests/test_inertia_locomotion.rs`**

```rust
use bm_protocol::{BMInputFlags, BMMapId, ClientInput};
use bm_sim::{compute_inertial_velocity, BMWorld, Vector3, FIXED_TIMESTEP, MOVE_SPEED};
use uuid::Uuid;

#[test]
fn test_acceleration_ramps_smoothly_instead_of_instant_teleport() {
    let cur = Vector3::zeros();
    let desired = Vector3::new(MOVE_SPEED, 0.0, 0.0);
    let next = compute_inertial_velocity(cur, desired, true, 0.6, FIXED_TIMESTEP);
    assert!(next.x > 0.1, "must accelerate forward");
    assert!(next.x < MOVE_SPEED * 0.5, "must not snap to full speed in 1 tick: {}", next.x);
}

#[test]
fn test_braking_preserves_momentum_and_slides_on_ice() {
    let cur = Vector3::new(MOVE_SPEED, 0.0, 0.0);
    let desired = Vector3::zeros();
    let normal_stop = compute_inertial_velocity(cur, desired, true, 0.6, FIXED_TIMESTEP);
    let ice_stop = compute_inertial_velocity(cur, desired, true, 0.02, FIXED_TIMESTEP);
    assert!(normal_stop.x > 0.0 && normal_stop.x < cur.x);
    assert!(ice_stop.x > normal_stop.x, "ice must retain more momentum than normal floor");
}

#[test]
fn test_air_control_does_not_cancel_high_knockback_in_one_tick() {
    let cur = Vector3::new(12.0, 3.0, 0.0);
    let desired = Vector3::new(-MOVE_SPEED, 0.0, 0.0);
    let next = compute_inertial_velocity(cur, desired, false, 0.6, FIXED_TIMESTEP);
    assert!(next.x > 10.0, "airborne knockback must not be instantly reversed: {}", next.x);
    assert!((next.y - 3.0).abs() < 1e-4, "vertical velocity must be untouched");
}

#[test]
fn test_world_running_builds_speed_over_multiple_ticks() {
    let mut world = BMWorld::new(BMMapId::BouncyArena, 3, 60.0, 42);
    let pid = Uuid::new_v4();
    world.add_player(pid, "Bo".into(), "bo".into(), true, Vector3::new(0.0, 1.2, 0.0)).unwrap();
    world.start_match().unwrap();
    // Settle onto ground
    for _ in 0..30 { world.step(vec![]).unwrap(); }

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
    assert!(vx_tick1 < MOVE_SPEED * 0.6, "tick 1 should still be accelerating");
    assert!(vx_tick20 > vx_tick1 + 1.5, "speed must build up smoothly across ticks");
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p bm-sim --test test_inertia_locomotion`
Expected: FAIL (`compute_inertial_velocity` not found).

- [ ] **Step 3: Implement `compute_inertial_velocity` and wire it in `bm-sim/src/lib.rs`**

- Trong `bm-sim/src/ragdoll.rs`, khai báo hằng số `GROUND_ACCEL: f32 = 26.0`, `GROUND_DECEL: f32 = 18.0`, `AIR_ACCEL: f32 = 9.0`, `ICE_FRICTION_THRESHOLD: f32 = 0.15`, `ICE_CONTROL_MULT: f32 = 0.22`.
- Trong `bm-sim/src/lib.rs`, viết `pub fn compute_inertial_velocity(...)`:
  - Tách vector vận tốc ngang `cur_xz = (current.x, 0, current.z)` và `des_xz = (desired.x, 0, desired.z)`.
  - Chọn `base_rate`: nếu `!is_grounded` → `AIR_ACCEL`; nếu `des_xz.magnitude_squared() < 0.01` → `GROUND_DECEL`; ngược lại → `GROUND_ACCEL`.
  - Nếu `is_grounded && surface_friction < ICE_FRICTION_THRESHOLD`, nhân `base_rate *= ICE_CONTROL_MULT`.
  - Giới hạn `delta = des_xz - cur_xz` theo `max_step = base_rate * dt`.
  - Trả về `Vector3::new(cur_xz.x + delta.x, current.y, cur_xz.z + delta.z)`.
- Thay đoạn `body.set_linvel(new_linvel, true)` tại `bm-sim/src/lib.rs:1694-1704` bằng việc gọi `compute_inertial_velocity` với `surface_friction` đọc từ `self.arena_floor_collider`, đồng thời áp dụng torque nghiêng nhẹ thân trên (`spine_02`) theo hướng gia tốc để tạo dáng đổ người khi chạy/phanh.

- [ ] **Step 4: Run test suite to verify pass & no regression**

Run: `cargo test -p bm-sim --test test_inertia_locomotion && cargo test -p bm-sim --test test_movement_enhancements`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add games/bonkimals/bm-sim/src/ragdoll.rs games/bonkimals/bm-sim/src/lib.rs games/bonkimals/bm-sim/tests/test_inertia_locomotion.rs
git commit -m "feat(bm-sim): replace instant linvel snap with inertial acceleration locomotion"
```

---

### Task 2: Sửa Lỗi Ánh Xạ Khớp Cột Sống/Đầu Trong `ragdoll.rs` & Tối Ưu Active Ragdoll Motors

**Files:**
- Modify: `platform-api/games/bonkimals/bm-sim/src/ragdoll.rs:1265-1486`
- Modify: `platform-api/games/bonkimals/bm-sim/src/pose_library.rs:576-610`
- Test: `platform-api/games/bonkimals/bm-sim/tests/phase1_rig_expansion.rs`

**Interfaces:**
- Consumes: `PoseTargets`, `joint_idx`, `sample_pose_targets`.
- Produces: Tách bạch hoàn toàn mục tiêu khớp `PELVIS_SPINE_01` (`spine_01`), `SPINE_01_SPINE_02` (`spine_02`), `SPINE_02_SPINE_03` (`spine_03`), `SPINE_03_NECK` (`neck`), `NECK_HEAD` (`head`) — xóa bỏ bug gán `pose.head` vào `SPINE_02_SPINE_03`.

- [ ] **Step 1: Write the failing test in `platform-api/games/bonkimals/bm-sim/tests/phase1_rig_expansion.rs`**

Thêm test `test_spine_and_head_joints_use_distinct_pose_targets()` kiểm tra:
- Khi `PoseTargets` có `spine = [0.1, 0, 0]`, `chest = [0.2, 0, 0]`, `head = [0.9, 0, 0]`, sau khi gọi `apply_pose_targets` thì motor target của `joint_idx::SPINE_02_SPINE_03` không bị nhận giá trị `0.9` của `head`, mà chỉ `joint_idx::NECK_HEAD` nhận `0.9`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p bm-sim --test phase1_rig_expansion test_spine_and_head_joints_use_distinct_pose_targets`
Expected: FAIL (vì `ragdoll.rs:1330-1335` đang gán `pose.head` vào `SPINE_02_SPINE_03`).

- [ ] **Step 3: Fix `apply_pose_targets` in `bm-sim/src/ragdoll.rs` and `sample_pose_targets` in `bm-sim/src/pose_library.rs`**

- Trong `ragdoll.rs`:
  - `PELVIS_SPINE_01` ← `pose.spine` (`mult = 1.25`)
  - `SPINE_01_SPINE_02` ← `[pose.spine[0] * 0.5 + pose.chest[0] * 0.5, ...]` (`mult = 1.2`)
  - `SPINE_02_SPINE_03` ← `pose.chest` (`mult = 1.15`)
  - `SPINE_03_NECK` ← `pose.neck` (`mult = 0.75`)
  - `NECK_HEAD` ← `pose.head` (`mult = 0.85`)
- Tăng `stiffness` chân/đùi khi `is_grounded` thêm `1.15x` để bước chạy chắc chắn hơn, không bị "mềm nhũn" khi đứng yên.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p bm-sim --test phase1_rig_expansion && cargo test -p bm-sim --test test_animation_gesture_verification`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add games/bonkimals/bm-sim/src/ragdoll.rs games/bonkimals/bm-sim/src/pose_library.rs games/bonkimals/bm-sim/tests/phase1_rig_expansion.rs
git commit -m "fix(bm-sim): separate spine_03 and neck/head joint motor targets"
```

---

### Task 3: Mở Rộng `WasmWorld` Bindings Để Chạy Trọn Vẹn Trận Đấu Local/Bot Trên WASM

**Files:**
- Modify: `platform-api/games/bonkimals/bm-sim/src/lib.rs:6284-6467`
- Test: `platform-api/games/bonkimals/bm-sim/tests/test_wasm_local_match.rs`

**Interfaces:**
- Consumes: `BMWorld::new_with_mode`, `BMWorld::add_player`, `BMWorld::add_bot`, `BMWorld::step`, `BMWorld::drain_events`, `BMWorld::snapshot`.
- Produces: Các methods trên `WasmWorld` (và helper testable không phụ thuộc `wasm-bindgen`):
  - `WasmWorld::new_with_mode(mode: u8, map_id: u8, max_rounds: u32, round_duration: f32, seed: u64, team_mode: bool) -> WasmWorld`
  - `WasmWorld::set_player_customization(&mut self, player_id: String, color: Option<String>, accessory: Option<String>, team_id: Option<u8>)`
  - `WasmWorld::step_with_events(&mut self, inputs_json: String) -> Result<String, JsValue>` trả về JSON `{ "snapshot": SimSnapshot, "events": Vec<SimEvent> }`.
  - `pub fn game_mode_from_wasm_index(mode: u8) -> BMGameMode` (`0=PlushieKnockout, 1=ColorRush, 2=GummyCandyRush, 3=PartyCup`).

- [ ] **Step 1: Write the failing test in `platform-api/games/bonkimals/bm-sim/tests/test_wasm_local_match.rs`**

Viết 3 test cases:
1. `test_wasm_mode_index_covers_all_modes()` — kiểm tra `0..=3` map sang đúng 4 `BMGameMode`.
2. `test_local_match_with_bots_runs_and_emits_events()` — tạo `BMWorld::new_with_mode`, thêm 1 người chơi + 3 bot, `start_match()`, chạy 120 ticks với input di chuyển + đấm, xác nhận bot tự di chuyển (`position` thay đổi) và `rig_poses` của cả người chơi lẫn bot đều có đúng `28` quaternions hợp lệ.
3. `test_step_with_events_envelope_serializes_snapshot_and_events()` — xác nhận JSON serialize chứa đủ `snapshot` và `events` (bao gồm `HitPause`/`ScreenShake` khi đánh trúng).

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p bm-sim --test test_wasm_local_match`
Expected: FAIL (`game_mode_from_wasm_index` / `WasmStepResult` not defined).

- [ ] **Step 3: Implement `game_mode_from_wasm_index`, `WasmStepResult`, and `WasmWorld` methods in `bm-sim/src/lib.rs`**

- Định nghĩa struct `#[derive(Serialize)] pub struct WasmStepResult { pub snapshot: SimSnapshot, pub events: Vec<SimEvent> }`.
- Định nghĩa `pub fn game_mode_from_wasm_index(mode: u8) -> BMGameMode`.
- Bổ sung `new_with_mode`, `set_player_customization`, `step_with_events` vào `#[cfg(feature = "wasm")] impl WasmWorld`.

- [ ] **Step 4: Run tests and wasm32 compilation check**

Run:
```bash
cargo test -p bm-sim --test test_wasm_local_match
cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown
```
Expected: PASS with 0 errors.

- [ ] **Step 5: Rebuild WASM bundle into `platform-web`**

Run (trong `platform-web`):
```bash
npm run build:wasm
```
Expected: Sinh mới `src/features/bonkimals/wasm/bm_sim.js`, `bm_sim.d.ts`, `bm_sim_bg.wasm` không lỗi.

- [ ] **Step 6: Commit**

```bash
git add games/bonkimals/bm-sim/src/lib.rs games/bonkimals/bm-sim/tests/test_wasm_local_match.rs
git commit -m "feat(bm-sim): expose full local-match mode, customization, and events on WasmWorld"
```

---

## Phase 2: Sửa Hợp Đồng 28 Xương, Animation Pipeline & Độ Cao Sàn (`platform-web`)

### Task 4: Sửa Bug Ánh Xạ 28 Xương Trong `rigPoseMath.ts` (Hết Lỗi Tay Gắn Vào Chân)

**Files:**
- Modify: `platform-web/src/features/bonkimals/three/rigPoseMath.ts:1-239`
- Test: `platform-web/src/features/bonkimals/three/__tests__/rigPose28Mapping.test.ts`

**Interfaces:**
- Consumes: `PlayerSnapshot.rig_poses` (mảng 28 hoặc 12 hoặc 6 quaternions `[x, y, z, w]`).
- Produces:
  - `export const RIG28_BONE_NAMES: readonly string[]` (khớp 100% `bm_protocol::RIG_BONE_NAMES`, 28 phần tử).
  - `export const RIG28_PARENT_INDEX: readonly number[]` (28 phần tử).
  - `export const LEGACY12_FROM_RIG28_INDEX: readonly number[] = [0, 1, 3, 5, 7, 8, 11, 12, 14, 15, 18, 19]` (map chính xác `pelvis=0, spine=1, chest=3, head=5, upper_arm_l=7, forearm_l=8, upper_arm_r=11, forearm_r=12, thigh_l=14, shin_l=15, thigh_r=18, shin_r=19`).
  - `blendTier1RigPoses(bonesByName, rigPoses, rootQuat, physicsWeight)` tự nhận diện rig 28 xương vs rig 12 xương cũ và map chính xác chỉ số.

- [ ] **Step 1: Write the failing test in `platform-web/src/features/bonkimals/three/__tests__/rigPose28Mapping.test.ts`**

Viết 3 test cases:
1. `maps 28-bone server poses to 28-bone skeleton by canonical index` — tạo 28 quaternion phân biệt, gọi `blendTier1RigPoses(..., weight = 1.0)`, kiểm tra `thigh_l` nhận đúng index `14` và `head` nhận đúng index `5`.
2. `maps 28-bone server poses to legacy 12-bone GLB without shifting arms into legs` — tạo `bonesByName` chỉ có 12 xương cũ (`pelvis`, `spine`, `chest`, `head`, `upper_arm_l`, `forearm_l`, `upper_arm_r`, `forearm_r`, `thigh_l`, `shin_l`, `thigh_r`, `shin_r`), truyền mảng 28 quaternions với góc xoay đặc trưng ở index `14` (`thigh_l`) và `5` (`head`), khẳng định `bonesByName.thigh_l.quaternion` khớp index `14` (không phải index `8`!) và `bonesByName.head.quaternion` khớp index `5` (không phải index `3`!).
3. `preserves backward compatibility when server sends 12-bone array` — truyền mảng 12 quaternions, xác nhận vẫn map chuẩn `0..11`.

- [ ] **Step 2: Run test to verify it fails**

Run: `npm test -- --run src/features/bonkimals/three/__tests__/rigPose28Mapping.test.ts`
Expected: FAIL (hiện tại `thigh_l` nhận nhầm index `8` = `forearm_l`).

- [ ] **Step 3: Implement canonical 28-bone & `28 -> 12` adapter in `rigPoseMath.ts`**

- Khai báo `RIG28_BONE_NAMES`, `RIG28_PARENT_INDEX`, `LEGACY12_FROM_RIG28_INDEX`.
- Cấp phát sẵn `tmpWorldQuats28` gồm 28 `THREE.Quaternion` (zero per-frame GC allocation).
- Trong `blendTier1RigPoses`:
  - Nếu `rigPoses.length >= 28`: kiểm tra xem `bonesByName` có `spine_01` (rig 28 xương) hay chỉ có `spine`/`chest` (rig 12 xương legacy).
    - Nếu 28 xương: dùng `RIG28_BONE_NAMES` + `RIG28_PARENT_INDEX`.
    - Nếu 12 xương legacy: đọc từ `rigPoses[LEGACY12_FROM_RIG28_INDEX[i]]` và tính parent theo `TIER1_PARENT_INDEX[i]`.

- [ ] **Step 4: Run tests to verify pass**

Run: `npm test -- --run src/features/bonkimals/three/__tests__/rigPose28Mapping.test.ts src/features/bonkimals/three/__tests__/wave5ThreePipeline.test.ts`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/features/bonkimals/three/rigPoseMath.ts src/features/bonkimals/three/__tests__/rigPose28Mapping.test.ts
git commit -m "fix(bonkimals): align 28-bone server rig_poses with 28-bone and legacy 12-bone rigs"
```

---

### Task 5: Loại Bỏ Double-Transform Giữa `PlushieRigV2`, `StageActorManager` & Sửa Tỷ Lệ Chiều Cao 1:1

**Files:**
- Modify: `platform-web/src/features/bonkimals/three/PlushieRigV2.ts:215-297`
- Modify: `platform-web/src/features/bonkimals/three/StageActorManager.ts:230-380`
- Test: `platform-web/src/features/bonkimals/three/__tests__/stagePhaseA.test.ts`

**Interfaces:**
- Consumes: `blendTier1RigPoses`, `computePhysicsBlendWeight`, `getActiveFloorSurfaceY`.
- Produces:
  - Khi `params.rigPoses` có dữ liệu (`length >= 12`), `PlushieRigV2.updateFrame` **không gọi `applyProceduralActionPose`** đè lên xương gameplay nữa (chỉ dùng `AnimationMixer` làm base pose nhẹ + `blendTier1RigPoses` theo `physicsWeight` + `VerletSpringSolver` cho xương phụ `fx_*`).
  - Trong `StageActorManager.syncMatchPlayers`:
    - `heightOffset = Math.max(-6, actor.z)` (tỷ lệ 1:1 với Rapier3D, xóa bỏ `* 0.65`).
    - Khi `hasPhysicsRig = Boolean((p.rigPoses ?? p.rig_poses)?.length >= 12)`, **không cộng `waddleRoll`, `waddleBounce`, `cornerRoll`, `fwdPitch` giả** lên `actor.rig.group.rotation.x/z` vì `pelvis` trong `rigPoses` đã mô phỏng vật lý thật.
    - Truyền tọa độ focus thật `focusX = pos.sx`, `focusZ = pos.sz` (xóa bỏ `* 0.25`).

- [ ] **Step 1: Write the failing tests in `platform-web/src/features/bonkimals/three/__tests__/stagePhaseA.test.ts`**

Thêm 2 test cases:
1. `StageActorManager returns raw local player world coords as focusX/focusZ (not scaled by 0.25)` — đặt player tại `x = 10, y = 4` (`sx = 4, sz = 0`), khẳng định `framing.focusX === 4` (sai số `< 0.1`), không phải `1.0`.
2. `StageActorManager uses 1:1 vertical heightOffset and skips fake chassis roll when rigPoses present` — đặt player có `z = 2.0` và `rigPoses` 28 xương, kiểm tra `rig.group.position.y === floorY + 2.0` và `Math.abs(rig.group.rotation.x) < 1e-4`.

- [ ] **Step 2: Run test to verify it fails**

Run: `npm test -- --run src/features/bonkimals/three/__tests__/stagePhaseA.test.ts`
Expected: FAIL (`focusX` đang là `1.0` và `heightOffset` đang là `1.3`).

- [ ] **Step 3: Update `PlushieRigV2.ts` and `StageActorManager.ts`**

- Trong `PlushieRigV2.ts:242-277`: tách nhánh `const hasPhysicsRig = Boolean(params.rigPoses && params.rigPoses.length >= 6 && Object.keys(this.bonesByName).length > 0)`. Chỉ gọi `applyProceduralActionPose` khi `!hasPhysicsRig`. Khi `hasPhysicsRig`, luôn chạy `AnimationMixer` (nếu có clip) rồi `blendTier1RigPoses` với `computePhysicsBlendWeight(actionState, params.muscleStrength ?? 1.0)`.
- Trong `StageActorManager.ts`:
  - Sửa `const heightOffset = Math.max(-6, actor.z);`
  - Bọc khối chassis waddle/roll/pitch trong `if (!hasPhysicsRig) { ... }`.
  - Sửa `focusX = pos.sx; focusZ = pos.sz;`.

- [ ] **Step 4: Run tests to verify pass**

Run: `npm test -- --run src/features/bonkimals/three/__tests__/stagePhaseA.test.ts`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/features/bonkimals/three/PlushieRigV2.ts src/features/bonkimals/three/StageActorManager.ts src/features/bonkimals/three/__tests__/stagePhaseA.test.ts
git commit -m "fix(bonkimals): remove double-transform on ragdoll rigs and fix 1:1 floor height"
```

---

### Task 6: Chuẩn Hóa & Bake Đủ 49 Clips + 28 Xương Cho Toàn Bộ 14 GLB Nhân Vật

**Files:**
- Modify: `platform-web/scripts/blender/build_rigged_bonkimals_assets.mjs` (đồng bộ tên 28 xương theo `GAMEPLAY_28_BONES` hoặc đảm bảo 14 GLB đều có đủ 49 clips + 7 morph targets + 28 xương chuẩn)
- Modify: `platform-web/scripts/blender/validate_bonkimals_assets.mjs` (sửa đường dẫn `API_ANIM_DIR` tương đối `../platform-api/games/bonkimals/maps/anim` thay vì hardcode `C:\laragon\www\...`, kiểm tra `boneCount === 28`)
- Verify: `platform-web/public/assets/bonkimals/models/*.glb` (nếu vượt ngưỡng hoặc thuộc R2 assets, tuân thủ rule `npm run assets:check` trước khi sync)

**Interfaces:**
- Consumes: `scripts/blender/lib/poseAnimations.mjs` (`GAMEPLAY_28_BONES`, `CANONICAL_CLIP_SPECS`).
- Produces: 14 GLB nhân vật đều có `skins.length === 1`, `animations.length >= 49`, `7` morph targets (`blink..stretch`), không còn file nào `anims: undefined` như `bo.glb` hiện tại.

- [ ] **Step 1: Fix hardcoded path & bone count assertion in `validate_bonkimals_assets.mjs` and run validator to confirm current failure**

Run: `node scripts/blender/validate_bonkimals_assets.mjs`
Expected: FAIL trên `bo.glb` (vì hiện tại `bo.glb` có `0` animations và `12` bones).

- [ ] **Step 2: Update asset build/bake script so all 14 species have 28 bones + 49 clips + 7 morphs**

- Kiểm tra `scripts/blender/sources/*_rig28.blend` hoặc dùng `build_rigged_bonkimals_assets.mjs` (nhớ cập nhật `API_ANIM_DIR` sang đường dẫn tương đối `path.resolve(WEB_ROOT, '../platform-api/games/bonkimals/maps/anim')`).
- Chạy `npm run assets:check` trước khi ghi/sync file nặng lên R2 (tuân thủ `heavy-assets-r2.md`).
- Xuất lại 14 GLB có đủ SkinnedMesh + 49 clips + 7 shape keys.

- [ ] **Step 3: Run validator to confirm 0 errors across all 14 species**

Run: `node scripts/blender/validate_bonkimals_assets.mjs`
Expected: `ALL PASSED: ... GLBs validated (0 errors)`.

- [ ] **Step 4: Commit scripts (không commit binary nặng nếu đã gitignore/R2)**

```bash
git add scripts/blender/validate_bonkimals_assets.mjs scripts/blender/build_rigged_bonkimals_assets.mjs
git commit -m "chore(bonkimals): enforce 28-bone + 49-clip GLB validation and relative paths"
```

---

## Phase 3: Thiết Kế Lại Camera Bám Nhân Vật & Điều Khiển Xoay Chuẩn Web (`platform-web`)

### Task 7: Viết Lại `StageCamera` Bám Sát Local Player (72/28 Clamped Framing + Dynamic Zoom)

**Files:**
- Modify: `platform-web/src/features/bonkimals/three/StageCamera.ts:116-245`
- Test: `platform-web/src/features/bonkimals/three/__tests__/stageCameraFollow.test.ts`

**Interfaces:**
- Consumes: `GroupFramingInput` (với `focusX`, `focusZ` là tọa độ thực của local player).
- Produces:
  - `StageCamera.updateMatch(camera, dt, framing, shakeOffset)` giữ nguyên signature.
  - Tâm nhìn `targetX/targetZ`: `0.72 * focus + 0.28 * groupMid`, sau đó **clamp khoảng cách từ `(focusX, focusZ)` tối đa `MAX_FOCUS_OFFSET = 4.5` mét**.
  - `camera.lookAt(this.camLookAtX, 0.9, this.camLookAtZ)` nhìn thẳng vào `(targetX, 0.9, targetZ)` (xóa bỏ `* 0.4` và `* 0.35` vốn kéo tâm nhìn về `(0, 0)`!).
  - `orbitRadius` mượt từ `7.4` (1v1 cận chiến) đến `13.2` (8 người tản rộng).
  - Thêm `StageCamera.smoothRecenterYaw(targetYaw: number, dt: number)` để tự động chỉnh nhẹ góc nhìn nếu người chơi bật Auto-Follow.

- [ ] **Step 1: Write the failing tests in `platform-web/src/features/bonkimals/three/__tests__/stageCameraFollow.test.ts`**

Viết 3 test cases:
1. `camera lookAt tracks local player near arena edge instead of staying pinned at origin` — đặt `focusX = 5.0, focusZ = 3.0`, chạy `updateMatch` 60 frames, kiểm tra hướng nhìn của camera hội tụ về gần `(5.0, 0.9, 3.0)` (sai số `< 1.2m` ngay cả khi có đối thủ ở `(-5, -3)`).
2. `camera clamps group centroid pull within 4.5m of local player` — đặt local player tại `(5, 0)` và đối thủ tại `(-15, 0)`, kiểm tra `camLookAtX >= 0.5`.
3. `camera zooms in for 1v1 close fight and zooms out for wide 8-player spread` — xác nhận khoảng cách camera ở 1v1 (`spread = 2.0`) nhỏ hơn ở 8 người (`spread = 11.0`) ít nhất `3.0m`.

- [ ] **Step 2: Run test to verify it fails**

Run: `npm test -- --run src/features/bonkimals/three/__tests__/stageCameraFollow.test.ts`
Expected: FAIL (vì `StageCamera.ts:233-235` đang nhân `targetX * 0.4`).

- [ ] **Step 3: Implement new player-centric framing in `StageCamera.ts`**

- Cập nhật tính `targetX`, `targetZCenter` với trọng số `0.72 / 0.28` + clamp bán kính `4.5m` quanh `(focusX, focusZ)`.
- Sửa `this.camLookAtX += (targetX - this.camLookAtX) * lookAlpha` và `this.camLookAtZ += (targetZCenter - this.camLookAtZ) * lookAlpha`.
- Cân chỉnh `BASE_ORBIT_RADIUS = 9.2`, `DEFAULT_ORBIT_PITCH = 0.52`, `MIN_ORBIT_PITCH = 0.22`, `MAX_ORBIT_PITCH = 1.02`.

- [ ] **Step 4: Run tests to verify pass**

Run: `npm test -- --run src/features/bonkimals/three/__tests__/stageCameraFollow.test.ts src/features/bonkimals/three/__tests__/stageCameraFraming.test.ts src/features/bonkimals/three/__tests__/stageCameraImpact.test.ts`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/features/bonkimals/three/StageCamera.ts src/features/bonkimals/three/__tests__/stageCameraFollow.test.ts
git commit -m "feat(bonkimals): make StageCamera follow local player cleanly with clamped group framing"
```

---

### Task 8: Xóa `mousemove` Loạn Chuột — Thêm Right-Drag / Middle-Drag Orbit & Optional Pointer Lock

**Files:**
- Modify: `platform-web/src/features/bonkimals/three/BonkimalsStage.tsx:176-185, 396-445`
- Modify: `platform-web/src/features/bonkimals/hooks/useBonkimalsInput.ts:601-722`
- Test: `platform-web/src/features/bonkimals/hooks/__tests__/mouseOrbitVsKick.test.ts`

**Interfaces:**
- Consumes: `StageCamera.applyOrbitDelta`, `StageCamera.resetOrbit`, `BonkimalsInputController`.
- Produces:
  - Hằng số `export const CAMERA_DRAG_THRESHOLD_PX = 6`.
  - Trong `BonkimalsStage.tsx`:
    - Chỉ gọi `stageCam.applyOrbitDelta(...)` khi:
      1. Đang bật `document.pointerLockElement === canvas` (TPS Lock Mode), HOẶC
      2. Đang giữ chuột phải (`button === 2`) hoặc chuột giữa (`button === 1`) và kéo vượt quá `6px` (`Orbit Drag Mode`).
    - Không bao giờ xoay camera khi chỉ rê chuột bình thường trên màn hình!
  - Trong `useBonkimalsInput.ts`:
    - Chuột phải (`button === 2`) khi không khóa con trỏ: ghi nhận vị trí `(clientX, clientY)` lúc `pointerdown`; nếu lúc `pointerup` tổng quãng đường kéo `< 6px` → thực thi `throw` / `dropkick` / `kick` như cũ; nếu đã kéo `>= 6px` → coi là thao tác xoay camera, không bắn `kick`.
    - Khi đang bật `PointerLock`, click chuột phải vẫn bắn `kick` tức thì ngay tại `pointerdown` (0ms độ trễ).

- [ ] **Step 1: Write the failing tests in `platform-web/src/features/bonkimals/hooks/__tests__/mouseOrbitVsKick.test.ts`**

Viết 3 test cases:
1. `quick right-click (< 6px movement) triggers kick on pointerup` — `pointerdown(button=2, clientX=100, clientY=100)` → `pointerup(button=2, clientX=102, clientY=101)` → gọi `onTriggerAction('kick')`.
2. `right-drag (>= 6px movement) rotates camera without triggering kick` — `pointerdown(button=2, 100, 100)` → `pointermove(140, 110)` → `pointerup(button=2, 140, 110)` → `onTriggerAction` không bị gọi.
3. `pointer-locked right-click triggers kick immediately on pointerdown` — khi `isPointerLocked: true`, `pointerdown(button=2)` gọi `onTriggerAction('kick')` ngay lập tức.

- [ ] **Step 2: Run test to verify it fails**

Run: `npm test -- --run src/features/bonkimals/hooks/__tests__/mouseOrbitVsKick.test.ts`
Expected: FAIL (vì `handleArenaPointerDown` hiện tại bắn `kick` ngay lập tức khi `button === 2`).

- [ ] **Step 3: Implement drag-threshold separation in `useBonkimalsInput.ts` and `BonkimalsStage.tsx`**

- Thêm `clientX?: number; clientY?: number` vào `PointerEventLike` và `handlePointerMove` vào `BonkimalsInputController`.
- Trong `BonkimalsStage.tsx`, thay `window.addEventListener('mousemove', ...)` trần bằng logic chỉ xoay khi `document.pointerLockElement === canvas` hoặc đang giữ chuột phải/giữa kéo. Thêm phím `F5` hoặc nút nhỏ/double-click để bật/tắt Pointer Lock và phím `Backquote`/`Home` để reset góc camera.

- [ ] **Step 4: Run tests to verify pass**

Run: `npm test -- --run src/features/bonkimals/hooks/__tests__/mouseOrbitVsKick.test.ts`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/features/bonkimals/three/BonkimalsStage.tsx src/features/bonkimals/hooks/useBonkimalsInput.ts src/features/bonkimals/hooks/__tests__/mouseOrbitVsKick.test.ts
git commit -m "feat(bonkimals): replace raw mousemove camera with right-drag orbit and pointer-lock toggle"
```

---

## Phase 4: Đập Bỏ Giả Lập 2D Cũ — Hợp Nhất 100% Rapier3D WASM Cho Chế Độ Bot / Local

### Task 9: Xây Dựng `LocalWasmMatchRunner` Chạy Toàn Bộ Trận Offline/Bot Bằng `bm_sim.wasm`

**Files:**
- Create: `platform-web/src/features/bonkimals/lib/localWasmMatchRunner.ts`
- Modify: `platform-web/src/features/bonkimals/hooks/useRoomMatchLoop.ts:354-528`
- Test: `platform-web/src/features/bonkimals/lib/__tests__/localWasmMatchRunner.test.ts`

**Interfaces:**
- Consumes: `WasmModule` (`bm_sim.js`), `mapRoomSnapshotToLiveFrame`, `buildHudFromRoomSnapshot`, `BMInputFlags`.
- Produces:
  - `export class LocalWasmMatchRunner`:
    - `static async create(config: LocalWasmMatchConfig): Promise<LocalWasmMatchRunner>`
    - `setLocalInput(dx: number, dy: number, flags: number, lookYaw: number): void`
    - `step(dtSec: number): { liveFrame: LiveRenderFrame; hud: MatchHudSnapshot; events: SimEventLike[] } | null`
    - `dispose(): void`
  - Trong `useRoomMatchLoop.ts`: `startLocalMatch` khởi tạo `LocalWasmMatchRunner.create(...)` (với `WasmWorld` thật, 28 xương ragdoll, AI bots Rust, vũ khí, hazards, chaos cards); nếu `WasmWorld` throw lỗi (ví dụ môi trường không hỗ trợ WebAssembly), fallback sạch sang `PartyPhysicsEngine`.

- [ ] **Step 1: Write the failing tests in `platform-web/src/features/bonkimals/lib/__tests__/localWasmMatchRunner.test.ts`**

Viết 3 test cases (dùng mock `WasmModule` cho unit test nhanh + deterministic):
1. `initializes WasmWorld with mode, map, local player, and configured bot count` — xác nhận `new_with_mode`, `add_player`, `add_bot` (đủ `botCount`), và `start_match` được gọi với UUID hợp lệ.
2. `steps fixed 60Hz ticks, emits LiveRenderFrame with 28-bone rigPoses and forwards HitPause/ScreenShake events` — gọi `runner.step(1/60)`, kiểm tra `liveFrame.players[0].rigPoses` có dữ liệu và `events` trả ra đúng `HitPause`.
3. `dispose frees underlying WasmWorld safely and ignores subsequent step calls` — xác nhận `world.free()` được gọi đúng 1 lần và `step()` sau khi `dispose()` trả `null`.

- [ ] **Step 2: Run test to verify it fails**

Run: `npm test -- --run src/features/bonkimals/lib/__tests__/localWasmMatchRunner.test.ts`
Expected: FAIL (`localWasmMatchRunner.ts` chưa tồn tại).

- [ ] **Step 3: Implement `LocalWasmMatchRunner` and wire into `useRoomMatchLoop.ts`**

- Implement `localWasmMatchRunner.ts` ánh xạ `SimSnapshot` từ `WasmWorld.step_with_events` sang `RoomSnapshot` → `mapRoomSnapshotToLiveFrame` + `buildHudFromRoomSnapshot`.
- Dùng UUID xác định (ví dụ `00000000-0000-4000-8000-000000000001` cho local player và `...0002..0008` cho bots) để `WasmWorld::add_player` / `add_bot` luôn nhận UUID chuẩn kể cả khi `meId === 'guest_player'`.
- Cập nhật `useRoomMatchLoop.ts::startLocalMatch` dùng `LocalWasmMatchRunner` làm mặc định và chuyển tiếp sự kiện `HitPause` / `ScreenShake` vào hiệu ứng rung & hit-stop.

- [ ] **Step 4: Run tests to verify pass**

Run: `npm test -- --run src/features/bonkimals/lib/__tests__/localWasmMatchRunner.test.ts`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/features/bonkimals/lib/localWasmMatchRunner.ts src/features/bonkimals/hooks/useRoomMatchLoop.ts src/features/bonkimals/lib/__tests__/localWasmMatchRunner.test.ts
git commit -m "feat(bonkimals): run local/bot matches on 3D Rapier WASM instead of 2D PartyPhysicsEngine"
```

---

## Phase 5: Kiểm Thử Toàn Diện & Nghiệm Thu Thực Tế (Verification Loop)

### Task 10: Local CI Parity & Playwright Visual Smoke Check

**Files:**
- Verify only (no speculative refactors).

- [ ] **Step 1: Run full Rust CI parity in `platform-api/`**

```bash
cd d:\Projects\dev-tool-platform\platform-api
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown
```
Expected: Exit code `0`, zero warnings, all tests pass.

- [ ] **Step 2: Run full Web CI parity in `platform-web/`**

```bash
cd d:\Projects\dev-tool-platform\platform-web
npm run verify:ci
```
Expected: `check:deps`, `typecheck`, `lint`, `test -- --run`, và `build` đều pass với 0 errors.

- [ ] **Step 3: Run Bonkimals Playwright E2E smoke test (Desktop + Mobile 320px)**

```bash
cd d:\Projects\dev-tool-platform\platform-web
npx playwright test tests/playwright/bonkimals*.spec.ts
```
Expected: Trận đấu Bot/Local render 3D mượt bằng WASM, không console error, không WebGL error, không vỡ layout 320px.
