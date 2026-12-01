# Kế hoạch Triển khai Party Animals Parity — Weight Classes, Directional Hit React, Spectate Camera

> **Dành cho nhân viên agent:** KỸ NĂNG CON BẮT BUỘC: Sử dụng superpowers:subagent-driven-development (khuyên dùng) hoặc superpowers:executing-plans để triển khai kế hoạch task-by-task. Các bước sử dụng cú pháp checkbox (`- [ ]`) cho theo dõi.

**Mục tiêu:** Triển khai 3 tính năng cốt_lifornial để Bonkimals đạt chuẩn party brawler của Party Animals: (1) Weight Classes — trọng lượng plushie ảnh hưởng knockback/nhảy/vác ném, (2) Directional Hit React — hướng đòn ảnh hưởng hướng bay và stun, (3) Spectate Camera — người bị loại xem lại trận qua camera bám theo người sống sót.

**Kiến trúc:** Mở rộng `bm-sim` (Rust) cho weight classes và directional hit react, mở rộng `platform-web` (TypeScript/Three.js) cho spectate camera mode. Mỗi tính năng được implement độc lập, có test riêng, không phụ thuộc lẫn nhau về giao diện công khai.

**Công nghệ:** Rust (bm-sim, rapier3d), TypeScript (platform-web, Three.js, vitest)

**Đặc tả:** `docs/superpowers/plans/2026-11-21-bonkimals-gameplay-feel-and-party-parity.md` (cả platform-api và platform-web)

## Ràng buộc Toàn Cầu

- Không thêm dependency mới ngoài những gì workspace đã khai báo (Rust) / package.json (web)
- Tuân thủ API contract tương thích với `platform-web` (JSON casing, WebSocket envelope, status codes)
- Không log secrets, không expose raw SQL / panic chi tiết
- Mỗi task phải có test TDD: viết test fail → implement → test pass
- Chạy `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` sau mỗi task backend
- Chạy `npm run typecheck`, `npm run lint`, `npm test -- --run` sau mỗi task frontend

## Tập trung Review

- Weight class constants phải được gán cho tất cả 14 plushie trong `theme.ts` (web) và `bm-sim` (backend) đồng nhất
- Directional hit react phải giữ nguyên `SimEvent` envelope hiện tại (HitPause, ScreenShake) mà không thay đổi schema
- Spectate camera mode không làm gián đoạn `updateMatch` signature hiện tại
- Không thay đổi `SimEvent::HitPause` `duration_ms` (80ms) đã khóa bởi regression test

---

### Task 1: Weight Classes — Backend constants & player mass

**Tệp:**
- Sửa: `platform-api/games/bonkimals/bm-sim/src/lib.rs:26-43` (thêm weight class constants)
- Sửa: `platform-api/games/bonkimals/bm-sim/src/ragdoll.rs:464-545` (thêm trường `weight_class` vào `PlayerPhysics`)
- Sửa: `platform-api/games/bonkimals/bm-sim/src/lib.rs:1039-1123` (gán weight_class khi `add_player`)
- Kiểm thử: `platform-api/games/bonkimals/bm-sim/tests/test_weight_classes.rs`

**Giao diện:**
- Nhận dụng: `PlayerPhysics` struct, `add_player` method, các constant tồn tại (`MOVE_SPEED`, `JUMP_IMPULSE`, `THROW_IMPULSE`)
- Sản xuất: `enum WeightClass { Light, Medium, Heavy }`, hằng `WEIGHT_CLASS_MULT: [f32; 3]`, trường `player.weight_class`, truy cập công khai `player_weight_class(id) -> Option<WeightClass>`

- [ ] **Bước 1: Viết kiểm thử fail** `test_weight_class_affects_mass_and_knockback()` — plushie "bu" (nặng) bị knockback ít hơn plushie "mochi" (nhẹ) khi nhận cùng impulse
- [ ] **Bước 2: Chạy kiểm thử để xác nhận fail** `cargo test -p bm-sim --test test_weight_classes`
- [ ] **Bước 3: Triển khai** `enum WeightClass` + hằng số trong `lib.rs`, trường `weight_class` trong `ragdoll.rs`, gán giá trị khi `add_player`, áp dụng hệ số vào `apply_rig_impulse` và knockback trong `execute_combat_move`
- [ ] **Bước 4: Chạy kiểm thử để xác nhận pass** `cargo test -p bm-sim --test test_weight_classes`
- [ ] **Bước 5: Commit**

### Task 2: Weight Classes — Frontend theme & audio pitch mapping

**Tệp:**
- Sửa: `platform-api/games/bonkimals/bm-sim/src/lib.rs` (export `WeightClass` qua protocol nếu cần)
- Sửa: `platform-web/src/features/bonkimals/theme.ts` (thêm `weight_class` vào `PlushieDef`, gán cho 14 plushie)
- Sửa: `platform-web/src/features/bonkimals/lib/sound.ts` (map `weight_class` → `voicePitch` trong `playPlushieGrunt`)
- Kiểm thử: `platform-web/src/features/bonkimals/lib/__tests__/weight.test.ts`

**Giao diện:**
- Nhận dụng: `PlushieDef` interface, `sound.playPlushieGrunt`, `PLUSHIES` array
- Sản xuất: `weight_class: 'light' | 'medium' | 'heavy'` trên mỗi `PlushieDef`, âm thanh grunt thay đổi theo trọng lượng

- [ ] **Bước 1: Viết kiểm thử fail** — `PlushieDef` có `weight_class`, `playPlushieGrunt` sử dụng pitch khác nhau cho light vs heavy
- [ ] **Bước 2: Chạy kiểm thử để xác nhận fail** `npm test -- src/features/bonkimals/lib/__tests__/weight.test.ts`
- [ ] **Bước 3: Triển khai** thêm field vào interface + 14 entries, cập nhật `playPlushieGrunt`
- [ ] **Bước 4: Chạy kiểm thử để xác nhận pass** `npm test -- src/features/bonkimals/lib/__tests__/weight.test.ts`
- [ ] **Bước 5: Commit**

### Task 3: Directional Hit React — Backend knockback direction & stun

**Tệp:**
- Sửa: `platform-api/games/bonkimals/bm-sim/src/lib.rs:2335-2386` (vùng áp impulse và stun cho target trong `execute_combat_move`)
- Kiểm thử: `platform-api/games/bonkimals/bm-sim/tests/test_directional_hit_react.rs` (tồn tại, cần mở rộng)

**Giao diện:**
- Nhận dụng: `execute_combat_move`, `force_dir`, `dizzy_gain`, `SimEvent::HitPause`
- Sản xuất: `target` bay theo hướng `force_dir` chính xác (không bị đảo ngược), stun time tỷ lệ với damage và hướng (đòn từ phía sau gây stun lâu hơn)

- [ ] **Bước 1: Viết kiểm thử fail** `test_hit_from_back_causes_longer_stun()` — đòn từ phía sau (dot < 0) gây stun > đòn từ phía trước
- [ ] **Bước 2: Chạy kiểm thử để xác nhận fail** `cargo test -p bm-sim --test test_directional_hit_react`
- [ ] **Bước 3: Triển khai** tính toán `hit_dir` relative to target facing, áp dụng stun multiplier, xác bảo impulse theo đúng hướng
- [ ] **Bước 4: Chạy kiểm thử để xác nhận pass** `cargo test -p bm-sim --test test_directional_hit_react`
- [ ] **Bước 5: Commit**

### Task 4: Spectate Camera — Backend spectator target API

**Tệp:**
- Sửa: `platform-api/games/bonkimals/bm-realtime/src/match_actor.rs` (thêm message `SpectateTarget { player_id, target_id }`)
- Sửa: `platform-api/games/bonkimals/bm-sim/src/lib.rs` (thêm `spectate_target(player_id, target_id) -> Option<()>`)
- Kiểm thử: `platform-api/games/bonkimals/bm-sim/tests/test_spectate_target.rs`

**Giao diện:**
- Nhận dụng: `BMWorld`, `players` map, `player_rig_positions`
- Sản xuất: `pub fn spectate_target(&mut self, spectator_id: Uuid, target_id: Uuid) -> Option<()>`, lưu vào `spectator_targets: BTreeMap<Uuid, Uuid>`, công khai `spectator_target_for(id) -> Option<Uuid>`

- [ ] **Bước 1: Viết kiểm thử fail** — `spectate_target` lưu ánh xạ, `spectator_target_for` trả về đúng, invalid target trả về None
- [ ] **Bước 2: Chạy kiểm thử để xác nhận fail** `cargo test -p bm-sim --test test_spectate_target`
- [ ] **Bước 3: Triển khai** `spectator_targets` field + method + WebSocket message
- [ ] **Bước 4: Chạy kiểm thử để xác nhận pass** `cargo test -p bm-sim --test test_spectate_target`
- [ ] **Bước 5: Commit**

### Task 5: Spectate Camera — Frontend StageCamera spectate mode + GhostToyHUD

**Tệp:**
- Sửa: `platform-web/src/features/bonkimals/three/StageCamera.ts` (thêm `spectateTarget(playerId)`, mode `Spectate`)
- Sửa: `platform-web/src/features/bonkimals/components/GhostToyHUD.tsx` (thêm nút "Đổi góc nhìn" / phím C)
- Sửa: `platform-web/src/features/bonkimals/hooks/useBonkimalsSocket.ts` (gửi `SpectateTarget` qua WebSocket)
- Kiểm thử: `platform-web/src/features/bonkimals/three/__tests__/stageCameraSpectate.test.ts`

**Giao diện:**
- Nhận dụng: `StageCamera.updateMatch`, `GhostToyHUD`, socket send
- Sản xuất: `StageCamera.spectateTarget(id: string)`, camera bám theo target position, GhostToyHUD hiển thị nút chuyển chế độ

- [ ] **Bước 1: Viết kiểm thử fail** — `StageCamera` có method `spectateTarget`, camera position bám theo target khi mode spectate bật
- [ ] **Bước 2: Chạy kiểm thử để xác nhận fail** `npm test -- src/features/bonkimals/three/__tests__/stageCameraSpectate.test.ts`
- [ ] **Bước 3: Triển khai** spectate mode trong `StageCamera`, nút trong `GhostToyHUD`, socket message
- [ ] **Bước 4: Chạy kiểm thử để xác nhận pass** `npm test -- src/features/bonkimals/three/__tests__/stageCameraSpectate.test.ts`
- [ ] **Bước 5: Commit**

### Task 6: Facial Morph Targets — PlushieRigV2 shape keys

**Tệp:**
- Sửa: `platform-web/src/features/bonkimals/three/PlushieRigV2.ts` (kết nối morph targets: blink, eyes_x, eyes_happy, mouth_open, mouth_ouch, squash, stretch)
- Sửa: `platform-web/src/features/bonkimals/three/animation/PlushieAnimationController.ts` (trigger morph theo action state)
- Kiểm thử: `platform-web/src/features/bonkimals/three/animation/__tests__/PlushieAnimationController.test.ts` (mở rộng)

**Giao diện:**
- Nhận dụng: `PlushieRigV2`, `PlushieAnimationController`, `MORPH_TARGET_NAMES` từ `rigPoseMath`
- Sản xuất: `applyMorphWeights(weights: Record<string, number>)` trên `PlushieRigV2`, animation controller set `mouth_ouch=1.0` khi stunned/ko

- [ ] **Bước 1: Viết kiểm thử fail** — stunned state → `mouth_ouch` = 1.0, `eyes_x` = 1.0; celebrate → `eyes_happy` = 1.0
- [ ] **Bước 2: Chạy kiểm thử để xác nhận fail** `npm test -- src/features/bonkimals/three/animation/__tests__/PlushieAnimationController.test.ts`
- [ ] **Bước 3: Triển khai** morph target wiring + animation controller mapping
- [ ] **Bước 4: Chạy kiểm thử để xác nhận pass** `npm test -- src/features/bonkimals/three/animation/__tests__/PlushieAnimationController.test.ts`
- [ ] **Bước 5: Commit**

## Verification Gate (trước khi kết thúc plan)

**Backend:**
```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown
```

**Frontend:**
```bash
npm run typecheck
npm run lint
npm test -- --run
```

**Definition of Done:** Tất cả 6 task có checkbox `[x]`, tất cả test pass, không có lint error mới, `git diff` không chứa secret.

---

**Kế hoạch hoàn tất và lưu tại `docs/superpowers/plans/2026-11-25-bonkimals-party-animals-parity-sprint6.md`. Vui lòng xem xét kế hoạch. Phương pháp thực thi nào bạn thích?**

- **Subagent-driven** — Một subagent mới triển khai từng task và reviewer mới kiểm tra trước khi task tiếp theo bắt đầu. Chi tiết nhất; phù hợp khi các task có giao diện ràng buộc chặt (weight class phải đồng nhất backend/frontend).
- **Native** — Tôi triển khai mọi task trong phiên này, rồi review toàn branch ở cuối. Nhanh nhất; phù hợp khi kế hoạch đã rõ ràng và các task ít phụ thuộc lẫn nhau.

**Kế hoạch có nắm bắt những gì bạn muốn không, và phương pháp nào chúng ta nên dùng?**
