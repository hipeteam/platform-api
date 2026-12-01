# Bonkimals Party Animals Parity — Architecture & Overhaul Design Spec

> **Date:** 2026-11-22
> **Status:** Approved (Approach A — Full Rapier3D WASM Unification + 28-Bone Active Ragdoll + Party Animals Camera & Locomotion)
> **Scope:** Fullstack Monorepo (`platform-api/games/bonkimals/*` + `platform-web/src/features/bonkimals/*` + `platform-web/scripts/blender/*`)

---

## 1. Intent & Why

Hiện tại Bonkimals trên Web gặp 6 lỗi kiến trúc cốt lõi khiến trải nghiệm chưa tiệm cận được **Party Animals**:
1. **Đứt gãy hợp đồng xương 28-Bone vs 12-Bone:** Server `bm-sim` xuất 28 quaternions (`RIG_BONE_NAMES`), nhưng 8 thú SDF gốc (`bo.glb`..`bu.glb`) chỉ có 12 xương và **0 animation clips**. `rigPoseMath.ts::blendTier1RigPoses` cắt nhầm 12 phần tử đầu (`0..11`) của mảng 28 xương áp vào 12 tên xương cũ, làm tay/chân nhận nhầm quaternion của cổ/xương đòn/tay đối diện.
2. **Offline/Bot Mode chạy giả lập 2D cũ (`PartyPhysicsEngine`) thay vì Rapier3D WASM (`WasmWorld`):** Người chơi bấm "Chơi nhanh / Bot" trải nghiệm vật lý hình tròn 2D phẳng, không có active ragdoll 28 xương, không có nắm tay 2 bên vật lý, không đồng nhất với trận Online.
3. **Locomotion "trượt băng" (Zero Inertia):** `bm-sim/src/lib.rs` dùng `body.set_linvel(...)` gán cứng vận tốc tức thời, khiến nhân vật đổi hướng 180° như robot, không có gia tốc đề-pa, quán tính phanh, hay độ đầm của thú bông.
4. **Áp lực xung đột 3 lớp Pose trên Client:** `PlushieRigV2` chạy đồng thời `AnimationMixer` + `applyProceduralActionPose` (không gập gối/khuỷu) + `blendTier1RigPoses` (lệch index), cộng thêm `StageActorManager` xoay chassis root và nén chiều cao `actor.z * 0.65`.
5. **Camera khó xoay & lệch tâm:** `BonkimalsStage.tsx` gắn `window.addEventListener('mousemove')` xoay camera mọi lúc không cần giữ chuột/khóa con trỏ; `StageCamera.ts` chỉ lấy ~6% vị trí người chơi (`0.25 * 0.62 * 0.4`) nên luôn ghim cứng tâm nhìn về `(0, 0)` của sân.
6. **Chiều cao mặt sàn (`floorY`) lệch giữa Rapier3D (`y = 0`) và Three.js (`KNOCKOUT_FLOOR_SURFACE_Y = 1.65`) kết hợp nén `0.65`:** Làm chân thú bị lún sàn hoặc bay lơ lửng khi nhảy/ngã.

---

## 2. Goals, Non-Goals & Anti-Goals

### Goals
- **G1 (100% Rapier3D Active Ragdoll Everywhere):** Cả chế độ chơi nhanh/Bot (`BOT-*`, `LOCAL-*`) và Online đều chạy cùng 1 nhân vật lý `bm-sim` (Rust Native trên server, `bm_sim.wasm` trên trình duyệt).
- **G2 (True Party Animals Locomotion Feel):** Di chuyển có gia tốc đề-pa (`GROUND_ACCEL`), độ bám/phanh (`GROUND_DECEL`), giới hạn góc cua theo vận tốc (turn inertia), tự động giữ thăng bằng PD có độ lắc lư tự nhiên, kết hợp nâng gối/đánh tay vật lý và Foot IK.
- **G3 (Canonical 28-Bone Contract & Clean Animation Pipeline):** Đồng bộ tuyệt đối tên & thứ tự 28 xương (`RIG_BONE_NAMES`) giữa `bm-protocol`, `bm-sim`, `anim/*.bin`, `.glb` (14 loài), và `PlushieRigV2`/`rigPoseMath.ts`. Không còn lỗi map nhầm index hay double-transform giữa chassis và ragdoll.
- **G4 (Intuitive Web Camera — Party Animals Default + Optional Pointer Lock):** Camera bám theo nhân vật làm tâm chính (70% local player + 30% bounding group), tự động zoom mượt theo khoảng cách giao tranh. Mặc định xoay mượt bằng **giữ chuột giữa / phím Q-E-cam hoặc kéo mượt khi bật TPS Pointer Lock** — không bao giờ bị xoay loạn khi rê chuột bình thường trên màn hình.
- **G5 (Exact Floor & Scale Alignment):** Tỷ lệ chiều cao 1:1 (`1.0m` trong Rapier3D = `1.0m` trong Three.js), không còn hệ số nén `0.65`, bàn chân tiếp xúc mặt sàn chính xác.

### Non-Goals
- Không thêm thư viện npm hay crate Rust mới ngoài workspace hiện có.
- Không thiết kế lại UI sảnh chờ, Battle Pass hay hệ thống tài khoản.
- Không thay đổi các HTTP/WS auth endpoints của `platform-api`.

### Anti-Goals
- Không để rơi FPS xuống dưới 55fps với 6–8 thú bông trên máy tầm trung (WASM 60Hz step phải <= 4ms/tick).
- Không phá vỡ determinism giữa `x86_64` và `wasm32-unknown-unknown` trong `bm-sim`.
- Không để tồn tại 2 hệ thống vật lý song song gây khác biệt hành vi giữa chơi Bot và chơi Online.

---

## 3. Approaches Considered

| Phương án | Mô tả | Trade-offs | Quyết định |
|---|---|---|---|
| **Approach A (Selected)** | **Đập bỏ `PartyPhysicsEngine` 2D trong trận đấu**, chạy 100% `WasmWorld` (`bm-sim` WASM) cho cả Local/Bot + Online; viết lại Locomotion dùng gia tốc/quán tính; đồng bộ chuẩn 28 xương + 49 clips trên toàn bộ GLB & `rigPoseMath.ts`; viết lại `StageCamera` bám nhân vật + điều khiển xoay camera chuẩn Web. | Khối lượng refactor lớn hơn, cần rebuild WASM và re-bake GLB, nhưng giải quyết tận gốc 100% các bệnh về di chuyển, animation và camera. | **CHỌN** |
| **Approach B** | Giữ `PartyPhysicsEngine` 2D cho Bot, chỉ vá mapping xương và chỉnh hệ số camera. | Nhanh nhưng chơi Bot mãi mãi là vật lý 2D giả lập, không đạt chất Party Animals. | Loại |
| **Approach C** | Bỏ `rig_poses` từ vật lý, chỉ phát animation clip cứng trên capsule. | Hoạt ảnh đều nhưng mất hoàn toàn chất Active Ragdoll đặc trưng của Party Animals. | Loại |

---

## 4. Technical Architecture Decisions

### 4.1 Canonical 28-Bone Contract (`bm-protocol` ↔ `bm-sim` ↔ `platform-web`)
- Nguồn chân lý duy nhất: `bm_protocol::RIG_BONE_NAMES` (28 xương `0..=27`).
- `rigPoseMath.ts` nâng cấp lên mảng đầy đủ `RIG28_BONE_NAMES` + `RIG28_PARENT_INDEX` và có bộ adapter tường minh cho model 12-bone legacy (`map28PoseTo12Legacy`) chỉ dùng làm fallback nếu GLB cũ chưa có đủ 28 xương — tuyệt đối không bao giờ cắt cụt `0..11` nữa.
- Toàn bộ 14 GLB nhân vật (`public/assets/bonkimals/models/*.glb`) được chuẩn hóa có đủ `SkinnedMesh` với 28 xương chuẩn + 7 shape keys + 49 animation clips 30fps (và `validate_bonkimals_assets.mjs` kiểm tra nghiêm ngặt `boneCount === 28`).

### 4.2 Physics Locomotion Overhaul (`bm-sim`)
- Thay `body.set_linvel(new_linvel, true)` trong `process_input` bằng **Force/Acceleration-Based Locomotion**:
  - Tính `desired_vel = move_dir * target_speed`.
  - Gia tốc mặt đất: `GROUND_ACCEL = 26.0 m/s²`, phanh/dừng: `GROUND_DECEL = 18.0 m/s²`, gia tốc trên không: `AIR_ACCEL = 9.0 m/s²`.
  - Áp dụng thay đổi vận tốc theo `dv = clamp(desired_vel - current_horiz_vel, max_delta)` kết hợp **surface friction multiplier** (sàn băng `friction < 0.1` giảm accel/decel xuống 22% để trượt tự nhiên!).
  - Phân bổ lực đẩy 70% vào `pelvis` và 30% vào `spine_02`/`spine_03` theo độ nghiêng tiến tới (`forward_lean`), tạo cảm giác thú bông đổ người về phía trước khi chạy và chúi/trượt khi dừng đột ngột.
  - Xóa bỏ bug `apply_pose_targets` ánh xạ nhầm `pose.head` vào `SPINE_02_SPINE_03` (`ragdoll.rs:1330-1335`); tách bạch `spine_01`, `spine_02`, `spine_03`, `neck`, `head`.
  - Tích hợp `compute_foot_ik` kết quả hoặc điều chỉnh `ankle/knee` trong `drive_active_ragdoll_with_context` để chân bám sàn và không bị cứng đơ.

### 4.3 Unifying Local/Bot Mode on `WasmWorld` (`bm_sim.wasm`)
- Mở rộng `wasm_bindings::WasmWorld` trong `bm-sim/src/lib.rs`:
  - `new_with_mode(mode_u8, map_id_u8, max_rounds, round_duration, seed, team_mode)`
  - `set_player_customization(player_id, color, accessory, team_id)`
  - `step_and_drain_events(inputs_json)` trả về `{ snapshot, events }` để client nhận `SimEvent::HitPause` và `SimEvent::ScreenShake` ngay cả khi chơi Offline/Bot!
- Tạo `LocalWasmMatchRunner` (`platform-web/src/features/bonkimals/lib/localWasmMatchRunner.ts`) thay thế `PartyPhysicsEngine` trong `useRoomMatchLoop.ts`.
- Giữ `PartyPhysicsEngine` làm fallback khẩn cấp chỉ khi trình duyệt không hỗ trợ WebAssembly (không dùng mặc định nữa).

### 4.4 Animation & Visual Alignment (`PlushieRigV2` & `StageActorManager`)
- Tách rõ **3 chế độ blend** sạch sẽ trong `PlushieRigV2.updateFrame`:
  - Khi có `rigPoses` (28 bones từ Rapier3D): `rigPoses` điều khiển trực tiếp 28 xương gameplay với độ mượt `physicsWeight` theo trạng thái (Idle/Run: 0.75–0.85 physics + 0.15–0.25 GLB clip crispness; Stunned/Ragdoll/KO: 1.0 physics). **Tắt `applyProceduralActionPose` đè lên các xương đã có `rigPoses`** để tránh cộng dồn góc xoay gây méo tay chân.
  - Khi không có `rigPoses` (Lobby/Title): Chạy `AnimationMixer` (49 clips trong GLB) + `VerletSpringSolver` cho tai/đuôi/má.
- Trong `StageActorManager.ts`:
  - Sửa `heightOffset = actor.z` (tỷ lệ 1:1 thay vì `actor.z * 0.65`).
  - Khi có `rigPoses` vật lý thật, **tắt chassis waddle/roll giả** trên `rig.group.rotation.x/z` (chỉ giữ cho chế độ không có `rigPoses`), vì `pelvis` trong `rigPoses` đã chứa độ nghiêng và lắc lư vật lý thật!

### 4.5 Party Animals Web Camera Overhaul (`StageCamera.ts` & `BonkimalsStage.tsx`)
- **Camera Target & Framing:**
  - `focusX/focusZ` truyền tọa độ thực của local player (`pos.sx`, `pos.sz`), không nhân `0.25`.
  - Trọng số framing: `0.72 * localPlayer + 0.28 * activeGroupCentroid` (kẹp trong bán kính tối đa `4.5m` quanh local player để nhân vật của mình **luôn nằm rõ trong vùng trung tâm màn hình**).
  - Tự động zoom mượt theo khoảng cách tới đối thủ gần nhất / nhóm sống sót (`orbitRadius` từ `7.2m` khi 1v1 đến `13.5m` khi 8 người tản rộng).
- **Điều khiển xoay Camera chuẩn Web (2 chế độ sạch sẽ):**
  - **Mặc định (Arena Auto-Orbit + Drag):** Không xoay khi rê chuột bình thường. Người chơi có thể:
    - Giữ **Right-Drag** (hoặc **Middle-Drag**, hoặc **Q/E camera keys** tùy chọn, hoặc touch drag trên mobile) để xoay góc camera tự do, HOẶC
    - Bật **Pointer Lock** bằng nút/phím tắt (`Alt` hoặc double-click sân) để lia chuột tự do kiểu TPS.
  - Khi ở chế độ không khóa chuột, **Click trái (Tap = Đấm, Hold = Túm)** và **Click phải (Tap = Đá, Hold+Kéo > 6px = Xoay Camera)** phân tách rõ bằng ngưỡng drag `6px` — vừa giữ trọn combo chuột Party Animals, vừa xoay camera cực kỳ dễ dàng trên trình duyệt!
  - Thêm nút/phím `R-Reset` hoặc tự động canh nhẹ góc nhìn mượt khi không kéo.

---

## 5. Verification Strategy
- **Backend Rust:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown`.
- **WASM Rebuild:** `cd platform-web && npm run build:wasm`.
- **Frontend Web:** `npm run check:deps`, `npm run typecheck`, `npm run lint`, `npm test -- --run`, `npm run build`.
- **3D Asset QA:** `node scripts/blender/validate_bonkimals_assets.mjs`.
