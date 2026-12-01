# Bonkimals Final 5 Signature Party Animals Mechanics Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.
> **Model Enforcement Rule:** Implementation runs on **Gemini 4 Neon (Medium)**; **Gemini 4 Argon (Medium)** is strictly reserved for read-only final code review.

**Goal:** Hoàn thiện 5 cơ chế đặc trưng cuối cùng của Party Animals: (1) Rút Stamina liên tục khi Túm giữ & Bám mép vực kèm tự động tuột tay khi hết sức + Ghost ném đồ phá sân theo quỹ đạo parabol, (2) Đồng bộ Online Multiplayer `KillFeed` & `SimEvent` (`hit_pause`/`screen_shake`/`item_used`/`skill_triggered`), (3) Hiệu ứng quay chậm kết liễu hiệp đấu (Final KO Slow-Motion 0.75s), (4) Chỉ báo Độ bền / Số đạn vũ khí & Ngòi bom trên HUD, và (5) Cảnh báo Hazard 1.5s trước khi kích hoạt.

**Architecture:** Mở rộng `bm-sim` (Rust/WASM) với `STAMINA_GRAB_DRAIN_PER_SEC` (`14.0`), `STAMINA_LEDGE_DRAIN_PER_SEC` (`20.0`), auto-release khi `stamina <= 0.0`, và `GhostThrowable` trong `process_ghost_input` (spawn vật phẩm ném parabol `banana`/`water_balloon` vào sàn đấu). Trên `platform-web`, thống nhất đường ống `SimEvent` + `KillFeed` giữa nhánh Online WebSocket và Local WASM, thêm `slowMoTimer`/`timeScale` vào `VfxSystem`, hiển thị `heldItemUses` & `bombFuseSec` trên `MatchHudOverlay`, và thêm hazard telegraphing banner/3D ring.

**Tech Stack:** Rust (`bm-sim`, `wasm-bindgen`), TypeScript (`platform-web`, React 18, MUI v5, Three.js, Vitest).

**Spec:** [`platform-api/docs/superpowers/BONKIMALS_GAP_MASTER.md`](../BONKIMALS_GAP_MASTER.md)

## Global Constraints

- Không cài thêm crate Rust hay gói npm mới.
- Bảo toàn 100% tính tất định (determinism) của `bm-sim` trên cả native và `wasm32-unknown-unknown`.
- Tôn trọng `prefers-reduced-motion` (tắt slow-mo camera zoom khi bật reduced motion), Light/Dark mode, và màn hình 320px.
- Toàn bộ CI parity Rust & Web phải pass 100% trước khi Argon review.

## Review Focus

- **Auto-Release khi cạn Stamina:** Khi đang túm đối thủ (`left_grab`/`right_grab`) hoặc bám mép (`LedgeGrabState::Hang`) mà `stamina` tụt về `0.0`, `bm-sim` phải tự động giải phóng khớp túm (`release_hand_grab`) hoặc chuyển `LedgeGrabState::Fall` để tránh ôm/bám vô hạn.
- **Ghost Throwable Cooldown & Arena Bounds:** Ghost khi nhấn `HAUNT` ở ngoài rìa chỉ ném tối đa 1 vật phẩm mỗi `haunt_cooldown` (3.5s) hướng về phía tâm sàn hoặc `look_yaw`, không gây tràn `ground_items`.
- **Online Event Parity:** Nhánh Online (`useBonkimalsSocket.ts` + `useRoomMatchLoop.ts`) phải sinh `killFeed` và forward `hit_pause`/`screen_shake`/`item_used`/`skill_triggered` đồng nhất với Local WASM.
- **Final KO Slow-Mo Reset:** `VfxSystem.triggerFinalKoSlowMo()` phải tự hồi `timeScale` về `1.0` sau `0.75s` (và ngay lập tức về `1.0` khi bắt đầu vòng mới hoặc khi `reducedMotion === true`).

---

### Task 1: Grab/Ledge Stamina Drain Auto-Release & Ghost Parabolic Throwables (`bm-sim` + WASM)

**Files:**
- Modify: `platform-api/games/bonkimals/bm-sim/src/ragdoll.rs`
- Modify: `platform-api/games/bonkimals/bm-sim/src/lib.rs`
- Modify: `platform-web/src/features/bonkimals/wasm/*` (via `npm run build:wasm`)
- Create: `platform-api/games/bonkimals/bm-sim/tests/test_stamina_drain_and_ghost_throw.rs`

- [x] **Step 1: Write failing TDD tests** (`test_holding_grab_drains_stamina_and_auto_releases_at_zero`, `test_ledge_hanging_drains_stamina_and_drops_to_fall_at_zero`, `test_ghost_haunt_launches_parabolic_throwable_toward_arena`)
- [x] **Step 2: Run test to verify RED failure**
- [x] **Step 3: Implement `STAMINA_GRAB_DRAIN_PER_SEC = 14.0`, `STAMINA_LEDGE_DRAIN_PER_SEC = 20.0`, auto-release on `stamina <= 0.0`, and ghost parabolic throwable spawn in `process_ghost_input`**
- [x] **Step 4: Run Rust tests, wasm32 check & rebuild `bm_sim.wasm` into `platform-web`**
- [x] **Step 5: Commit**

---

### Task 2: Online Multiplayer `KillFeed` & `SimEvent` (`hit_pause`, `screen_shake`, `item_used`, `skill_triggered`) Parity

**Files:**
- Modify: `platform-web/src/features/bonkimals/hooks/useBonkimalsSocket.ts`
- Modify: `platform-web/src/features/bonkimals/hooks/useRoomMatchLoop.ts`
- Test: `platform-web/src/features/bonkimals/hooks/__tests__/killFeedAndEvents.test.ts`

- [x] **Step 1: Write failing tests for online event dispatching (`dispatchServerCombatEvent`) & online kill feed sync**
- [x] **Step 2: Run test to verify RED failure**
- [x] **Step 3: Wire `hit_pause`, `screen_shake`, `item_used`, `skill_triggered` callbacks in `useBonkimalsSocket.ts` and Online `diffEliminationsToKillFeed` + `impactPulse` in `useRoomMatchLoop.ts`**
- [x] **Step 4: Run test to verify GREEN pass & Commit**

---

### Task 3: Final KO Slow-Motion (`0.75s` at `0.25x` Time Scale) in `VfxSystem` & `BonkimalsStage`

**Files:**
- Modify: `platform-web/src/features/bonkimals/three/VfxSystem.ts`
- Modify: `platform-web/src/features/bonkimals/three/BonkimalsStage.tsx`
- Test: `platform-web/src/features/bonkimals/three/__tests__/stageActorAudioVfxParity.test.ts`

- [x] **Step 1: Write failing tests for `VfxSystem.triggerFinalKoSlowMo`, `getEffectiveTimeScale`, and reduced-motion bypass**
- [x] **Step 2: Run test to verify RED failure**
- [x] **Step 3: Implement `triggerFinalKoSlowMo(durationSec = 0.75, scale = 0.25)` in `VfxSystem.ts` and trigger automatically in `BonkimalsStage.tsx` when `aliveCount` drops from `>= 2` to `<= 1` during `SCRAMBLE` / entering `RESOLVE`**
- [x] **Step 4: Run test to verify GREEN pass & Commit**

---

### Task 4 & Task 5: Weapon Durability/Ammo & Bomb Fuse HUD + Hazard 1.5s Telegraphing Banner

**Files:**
- Modify: `platform-web/src/features/bonkimals/hooks/useRoomMatchLoop.ts`
- Modify: `platform-web/src/features/bonkimals/components/MatchHudOverlay.tsx`
- Test: `platform-web/src/features/bonkimals/components/__tests__/hudAndPodiumParity.test.tsx`

- [x] **Step 1: Write failing tests for `heldItemUses` / `heldItemMaxUses` / `bombFuseSec` badge and `hazardTelegraph` warning banner**
- [x] **Step 2: Run test to verify RED failure**
- [x] **Step 3: Implement `resolveHeldItemHudMeta`, `resolveHazardTelegraph`, weapon uses/fuse pill (`hud-weapon-ammo-badge`), and hazard telegraph warning pill (`hud-hazard-telegraph-banner`) in `MatchHudOverlay.tsx` & `useRoomMatchLoop.ts`**
- [x] **Step 4: Run full Rust + Web CI parity gates, commit, and dispatch `argon-reviewer` for read-only approval**
