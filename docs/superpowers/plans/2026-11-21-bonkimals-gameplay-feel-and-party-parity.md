# Kế Hoạch Nâng Cấp Cốt Lõi Gameplay Bonkimals — Chuẩn Party Animals & Fall Guys
> **File:** `platform-api/docs/superpowers/plans/2026-11-21-bonkimals-gameplay-feel-and-party-parity.md`
> **Framework:** Superpowers (brainstorming → writing-plans → TDD → verification-loop → code-review)
> **Mục tiêu:** Nâng tầm toàn diện cảm giác điều khiển (Locomotion Feel), độ nặng của đòn đánh (Combat Crunch), vật lý ragdoll và âm thanh cho Bonkimals đạt chuẩn thương mại.
> **Kiến trúc:** Pure Rust Simulation (`bm-sim` + `bm-protocol`) ↔ Web/WASM Three.js Client (`platform-web`).

---

## 🎯 Tổng Quan Kiến Trúc & Ranh Giới Kỹ Thuật

```mermaid
flowchart LR
    subgraph Rust_Simulation["bm-sim (Rust 60Hz / WASM)"]
        A["Coyote Timer & Jump Buffer"] --> B["RigBuilder Pelvis COM"]
        B --> C["Hit Pause 40ms & Time Dilation"]
        C --> D["Centrifugal Throw Physics"]
    end
    subgraph Network_Sync["bm-protocol & Realtime"]
        E["Delta Snapshot (28 Bones)"]
        F["SimEvent::HitPause + ScreenShake"]
    end
    subgraph Web_Client["platform-web (Three.js 60fps)"]
        G["PlushieRigV2 (28 Bones)"]
        H["StageCamera Spring Bounding-Sphere"]
        I["SpatialAudioEngine (.ogg Foley & Voices)"]
        J["PlushieMaterial (Fuzz/Subsurf/Rim)"]
    end
    Rust_Simulation --> Network_Sync
    Network_Sync --> Web_Client
```

---

## 📋 Phân Rã Kế Hoạch Chi Tiết (Task Breakdown)

### Sprint 1: Cốt Lõi Locomotion & Cảm Giác Điều Khiển (P0 - Ship Blocker)

#### [ ] Task 1.1: Coyote Time (120ms) & Jump Buffering (100ms)
- **Vấn đề:** Khi chạy ra khỏi mép bục hoặc khi chuẩn bị tiếp đất, người chơi bấm phím Nhảy thường bị "hụt", gây ức chế (so với sự mượt mà của Fall Guys).
- **Files bị ảnh hưởng:**
  - `platform-api/games/bonkimals/bm-sim/src/ragdoll.rs` (Thêm trường `coyote_timer: f32`, `jump_buffer_timer: f32` vào `PlayerPhysics`).
  - `platform-api/games/bonkimals/bm-sim/src/lib.rs` (Cập nhật logic `handle_movement_input` và nhịp `tick`).
  - `platform-web/src/features/bonkimals/hooks/useBonkimalsInput.ts` (Client-side buffer event).
- **Kịch bản kiểm thử TDD:**
  - File test: `platform-api/games/bonkimals/bm-sim/tests/test_coyote_jump_buffer.rs`
  - *Test 1:* `test_coyote_time_allows_jump_within_120ms()`: Nhân vật chạy khỏi sàn phẳng (không còn tiếp đất), sau 80ms gửi lệnh Jump $\rightarrow$ Nhảy thành công.
  - *Test 2:* `test_coyote_time_expires_after_120ms()`: Sau 150ms gửi lệnh Jump $\rightarrow$ Không nhảy, rơi tự do.
  - *Test 3:* `test_jump_buffering_triggers_immediately_on_landing()`: Đang trên không, cách đất 0.3m gửi Jump $\rightarrow$ Ngay khi chạm đất tự động bật nảy.
- **Lệnh xác minh:**
  ```bash
  cd platform-api && cargo test -p bm-sim --test test_coyote_jump_buffer
  ```
- **Definition of Done (DoD):** Cả 3 test case pass, người chơi nhảy ở mép vực không còn cảm giác bị rơi tụt vô lý.

---

#### [ ] Task 1.2: Variable Jump Height (Nhấn Nhả vs Giữ Nút)
- **Vấn đề:** Hiện tại mọi cú nhảy đều có cùng vận tốc cố định `JUMP_IMPULSE = 8.0`, không có sự phân cấp kỹ năng căn độ cao.
- **Files bị ảnh hưởng:**
  - `platform-api/games/bonkimals/bm-sim/src/ragdoll.rs` (`jump_hold_timer: f32`, `is_holding_jump: bool`).
  - `platform-api/games/bonkimals/bm-sim/src/lib.rs` (Áp dụng lực đẩy gia tăng nếu nút nhảy được giữ liên tục trong tối đa 180ms).
- **Kịch bản kiểm thử TDD:**
  - File test: `platform-api/games/bonkimals/bm-sim/tests/test_variable_jump.rs`
  - *Test 1:* `test_tap_jump_reaches_short_apex()`: Nhấn nhả 1 tick $\rightarrow$ Apex cao ~1.2m.
  - *Test 2:* `test_hold_jump_reaches_full_apex()`: Giữ phím trong 180ms $\rightarrow$ Apex cao ~2.2m (gấp 1.8 lần tap).
- **Lệnh xác minh:**
  ```bash
  cd platform-api && cargo test -p bm-sim --test test_variable_jump
  ```
- **Definition of Done (DoD):** Độ cao nhảy phản hồi tỷ lệ thuận với thời gian giữ phím.

---

#### [ ] Task 1.3: Cân Chỉnh Trọng Tâm Hông (Pelvis COM) & Giảm Air Control
- **Vấn đề:** Nhân vật di chuyển bị "bồng bềnh" (floaty) và đổi hướng 180° giữa không trung quá dễ dàng, mất đi cảm giác quán tính thú bông nhồi bông.
- **Files bị ảnh hưởng:**
  - `platform-api/games/bonkimals/bm-sim/src/ragdoll.rs` (`RigBuilder` tăng khối lượng `pelvis` lên 55% tổng trọng lượng rig; hạ thấp `center_of_mass` thêm -0.15m).
  - `platform-api/games/bonkimals/bm-sim/src/lib.rs` (Khi `!is_grounded`, nhân vector điều khiển với hệ số `AIR_CONTROL_FACTOR = 0.45`).
- **Kịch bản kiểm thử TDD:**
  - File test: `platform-api/games/bonkimals/bm-sim/tests/test_inertia_and_air_control.rs`
  - *Test 1:* `test_pelvis_com_prevents_top_heavy_toppling()`: Khi đứng yên va chạm nhẹ, nhân vật lắc lư tự hồi phục về thẳng đứng thay vì đổ kềnh.
  - *Test 2:* `test_air_control_is_damped_compared_to_ground()`: Gia tốc trên không giảm 55% so với mặt đất.
- **Lệnh xác minh:**
  ```bash
  cd platform-api && cargo test -p bm-sim --test test_inertia_and_air_control
  ```
- **Definition of Done (DoD):** Bước chạy có độ bám sàn và độ đầm, nhảy trên không có quán tính rõ rệt.

---

### Sprint 2: Độ "Đã Tay" Của Chiến Đấu & Quăng Ném (P0 - Impact Crunch)

#### [ ] Task 2.1: Hit Pause (Freeze Frame 40ms) & Micro Camera Shake
- **Vấn đề:** Khi đấm trúng đích, hoạt ảnh lướt qua quá nhanh khiến cú đấm trông như chạm sượt, không có trọng lực như Party Animals.
- **Files bị ảnh hưởng:**
  - `platform-api/games/bonkimals/bm-sim/src/lib.rs` (Phát `SimEvent::HitPause { duration_ms: 40, intensity: f32 }`).
  - `platform-api/games/bonkimals/bm-realtime/src/match_actor.rs` (Broadcast event cho các client trong phòng).
  - `platform-web/src/features/bonkimals/three/StageCamera.ts` (`triggerFovPunch` + `triggerScreenShake`).
  - `platform-web/src/features/bonkimals/three/PlushieRigV2.ts` (Tạm dừng nội suy chuyển động 1-2 frames).
- **Kịch bản kiểm thử TDD:**
  - File test backend: `platform-api/games/bonkimals/bm-sim/tests/test_hit_pause.rs`
  - File test frontend: `platform-web/src/features/bonkimals/three/__tests__/stageCameraImpact.test.ts`
  - *Test 1:* Đòn đánh gây sát thương > 20 damage sinh ra đúng 1 event `HitPause`.
  - *Test 2:* `StageCamera.ts` kích hoạt rung màn hình với biên độ tỷ lệ với sát thương.
- **Lệnh xác minh:**
  ```bash
  cd platform-api && cargo test -p bm-sim --test test_hit_pause
  cd platform-web && npm test -- src/features/bonkimals/three/__tests__/stageCameraImpact.test.ts
  ```
- **Definition of Done (DoD):** Cú đấm nặng hoặc dropkick trúng đích tạo cảm giác dừng hình đanh thép kèm rung nhẹ camera.

---

#### [ ] Task 2.2: Cơ Chế Quăng Ném Ly Tâm (Centrifugal Overhead Throw)
- **Vấn đề:** Khi vác đối thủ trên đầu (`CarryOverhead`), thao tác ném đối thủ chỉ bay theo vector thẳng đơn điệu, không tạo được pha quay vòng tròn quăng văng xa qua lan can võ đài.
- **Files bị ảnh hưởng:**
  - `platform-api/games/bonkimals/bm-sim/src/ragdoll.rs` (Theo dõi vận tốc góc quay `angular_velocity_yaw` của người ném).
  - `platform-api/games/bonkimals/bm-sim/src/lib.rs` (Cộng thêm lực ly tâm `spin_impulse` vào đối thủ khi nhả nút Grab/Throw).
- **Kịch bản kiểm thử TDD:**
  - File test: `platform-api/games/bonkimals/bm-sim/tests/test_throw_physics.rs`
  - *Test 1:* `test_static_throw_lands_within_3m()`: Đứng yên ném $\rightarrow$ Đối thủ bay ~3 mét.
  - *Test 2:* `test_spinning_throw_lands_beyond_6m()`: Xoay vòng liên tục rồi ném $\rightarrow$ Đối thủ bay xa > 6 mét theo đường parabol.
- **Lệnh xác minh:**
  ```bash
  cd platform-api && cargo test -p bm-sim --test test_throw_physics
  ```
- **Definition of Done (DoD):** Người chơi có thể xoay chuột/joystick để lấy đà quăng đối thủ bay xa ra khỏi võ đài.

---

### Sprint 3: Độ Hoàn Thiện Animation & Vật Lý Khớp (P1 - Rig Polish)

#### [ ] Task 3.1: Limb Self-Collision & Soft Joint Limits
- **Vấn đề:** Các chi đôi khi đâm xuyên vào nhau hoặc bị gập góc bất tự nhiên khi ngã từ trên cao.
- **Files bị ảnh hưởng:**
  - `platform-api/games/bonkimals/bm-sim/src/ragdoll.rs` (Bật collision groups giữa cẳng tay, đùi và thân mình; tinh chỉnh góc giới hạn của đầu gối và khuỷu tay).
- **Kịch bản kiểm thử TDD:**
  - File test: `platform-api/games/bonkimals/bm-sim/tests/test_self_collision.rs`
  - *Test 1:* Khi rơi tự do từ độ cao 5m, không có collider nào của chi bị xuyên qua thân mình (`interpenetration_depth < 0.01`).
- **Lệnh xác minh:**
  ```bash
  cd platform-api && cargo test -p bm-sim --test test_self_collision
  ```
- **Definition of Done (DoD):** Khớp tay chân uốn cong tự nhiên, ngã lăn đè lên nhau không bị xé hình.

---

#### [ ] Task 3.2: Shape Keys Biểu Cảm Khuôn Mặt (7 Facial Keys)
- **Vấn đề:** Mặt thú bông bị đơ một biểu cảm duy nhất trong suốt trận đấu.
- **Files bị ảnh hưởng:**
  - `platform-web/src/features/bonkimals/three/PlushieRigV2.ts` (Kết nối morph targets: `blink`, `eyes_x`, `eyes_happy`, `mouth_open`, `mouth_ouch`, `squash`, `stretch`).
  - `platform-web/src/features/bonkimals/three/animation/PlushieAnimationController.ts`.
- **Kịch bản kiểm thử TDD:**
  - File test: `platform-web/src/features/bonkimals/three/animation/__tests__/PlushieAnimationController.test.ts`.
  - *Test 1:* Khi dính đòn (Stun/KO) $\rightarrow$ Morph `mouth_ouch` = 1.0, `eyes_x` = 1.0.
  - *Test 2:* Khi thắng trận (Celebrate) $\rightarrow$ Morph `eyes_happy` = 1.0.
- **Lệnh xác minh:**
  ```bash
  cd platform-web && npm test -- src/features/bonkimals/three/animation/__tests__/PlushieAnimationController.test.ts
  ```
- **Definition of Done (DoD):** Khuôn mặt nháy mắt tự nhiên và biến đổi biểu cảm ngộ nghĩnh theo diễn biến trận đấu.

---

### Sprint 4: Hệ Thống Âm Thanh Foley & Giọng Thú Bông (P0 - Audio Experience)

#### [ ] Task 4.1: Tích Hợp Audio Foley Thực Tế & Spatial SFX Engine
- **Vấn đề:** Âm thanh hiện tại là WebAudio Synth rè rè, không mang lại cảm giác đồ chơi bông va chạm vui nhộn như Party Animals/Fall Guys.
- **Files bị ảnh hưởng:**
  - `platform-web/public/sfx/bonkimals/` (Thêm các file âm thanh chất lượng cao: `punch_heavy.ogg`, `slap_light.ogg`, `body_thud.ogg`, `jump_boing.ogg`, `water_splash.ogg`, `fall_whistle.ogg`).
  - `platform-web/src/features/bonkimals/lib/sound.ts` (Facade nạp và phát audio buffers).
  - `platform-web/src/features/bonkimals/engine/audio/SpatialAudioEngine.ts` (Tính toán stereo panning và volume attenuation theo khoảng cách 3D).
- **Kịch bản kiểm thử TDD:**
  - File test: `platform-web/src/features/bonkimals/lib/__tests__/sound.test.ts`
  - *Test 1:* Nạp buffer âm thanh không crash khi ở chế độ Mute hoặc khi thiếu web audio permission.
  - *Test 2:* Va chạm ở góc xa bên phải phát âm thanh lệch loa phải đúng tỷ lệ.
- **Lệnh xác minh:**
  ```bash
  cd platform-web && npm test -- src/features/bonkimals/lib/__tests__/sound.test.ts
  ```
- **Definition of Done (DoD):** Mỗi đòn đánh, cú ngã, tiếng nhảy đều có âm thanh va chạm vui tai, sống động.

---

#### [ ] Task 4.2: Giọng Thú Bông Ngộ Nghĩnh Riêng Cho Từng Loài
- **Vấn đề:** Nhân vật không phát ra âm thanh tiếng thở, tiếng kêu khi bị đánh văng.
- **Files bị ảnh hưởng:**
  - `platform-web/src/features/bonkimals/theme.ts` (Thêm thuộc tính `voicePitch: number` vào `PlushieDef`).
  - `platform-web/src/features/bonkimals/lib/sound.ts` (`playPlushieGrunt(species, action)`).
- **Kịch bản kiểm thử TDD:**
  - *Test:* Bơ Corgi phát âm thanh trầm ấm, Mochi Thỏ phát âm thanh the thé cao độ khi vung tay hoặc bị rơi xuống vực.
- **Definition of Done (DoD):** Tăng tính nhân vật và sự hài hước đặc trưng của thể loại party brawler.

---

### Sprint 5: Camera Bounding-Sphere Thông Minh & Spectator Mode (P1)

#### [ ] Task 5.1: Spring-Damped Bounding-Sphere Camera Framing
- **Vấn đề:** Camera đôi khi bị quá xa khi chỉ còn 2 người đấu tay đôi, hoặc bị cắt mất nhân vật ở góc màn hình khi 8 người tản rộng.
- **Files bị ảnh hưởng:**
  - `platform-web/src/features/bonkimals/three/StageCamera.ts` (Tính toán `THREE.Sphere` bao quanh tất cả tọa độ người chơi còn sống).
- **Kịch bản kiểm thử TDD:**
  - File test: `platform-web/src/features/bonkimals/three/__tests__/stageCameraFraming.test.ts`
  - *Test 1:* Khi 8 người chơi phân tán $\rightarrow$ Camera zoom out mượt về khoảng cách `distance = 18.0`.
  - *Test 2:* Khi chỉ còn 2 người chơi trong bán kính 2m $\rightarrow$ Camera tự động zoom in kịch tính về `distance = 7.5`.
- **Lệnh xác minh:**
  ```bash
  cd platform-web && npm test -- src/features/bonkimals/three/__tests__/stageCameraFraming.test.ts
  ```
- **Definition of Done (DoD):** Mọi hành động chiến đấu luôn nằm trọn trong khung hình một cách điện ảnh nhất.

---

#### [ ] Task 5.2: Spectator Cam Kết Hợp Ghost Toy
- **Vấn đề:** Người chơi bị loại muốn theo dõi trực tiếp các pha gay cấn của người sống sót với góc nhìn cận cảnh.
- **Files bị ảnh hưởng:**
  - `platform-web/src/features/bonkimals/components/GhostToyHUD.tsx` (Thêm nút chuyển đổi chế độ xem: `[Phím C] Đổi Góc Nhìn`).
  - `platform-web/src/features/bonkimals/three/StageCamera.ts` (Chế độ `SpectateTarget(playerId)`).
- **Definition of Done (DoD):** Người chết có thể chọn tự do bay quấy rối bằng Ghost Toy hoặc chuyển sang góc nhìn camera bám theo đối thủ đang đứng đầu.

---

## 🛡️ Verification Gate & Parity Commands (Kiểm Thử Toàn Diện)

Trước khi nghiệm thu bất kỳ task nào, agent **bắt buộc** phải chạy vượt qua 100% các cổng kiểm tra sau:

### 1. Backend Rust (`platform-api/`):
```bash
cd platform-api
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown
```

### 2. Frontend Web (`platform-web/`):
```bash
cd platform-web
npm run check:deps
npm run typecheck
npm run lint
npm test -- --run
npm run build
```
