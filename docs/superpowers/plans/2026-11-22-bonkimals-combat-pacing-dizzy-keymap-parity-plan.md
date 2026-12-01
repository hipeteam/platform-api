# Bonkimals Combat Pacing, Dizzy/Wake-Up Mash, Animation States & Hotkey Parity Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.
> **Model Enforcement Rule:** Implementation MUST be executed exclusively by **Gemini 4 Neon (Medium)** (`gemini-4-neon-medium`). **Gemini 4 Argon** is strictly reserved for planning, coordination, and code review (zero code authoring by Argon).

**Goal:** Khắc phục triệt để 6 khoảng hở chiều sâu gameplay giữa `bm-sim` (Rust/WASM) và `platform-web` về Thời gian hiệp đấu (90s + Sudden Death 30s cuối), Tích lũy choáng (Dizzy curve & chống Chain-KO), Giải choáng chủ động (Active Wake-Up / Grab-Break Mashing & Lay tỉnh đồng đội), Đồng bộ đủ 23 trạng thái Animation (bao gồm `ko_front`/`ko_back`/`get_up_*`/`dizzy_stagger`/`crouching`/`carrying`), và Bộ Hotkey chuẩn Party Animals PC (`Block`, `Crouch`, `Wake-Up`, `Multi-key Mash`).

**Architecture:** Chuẩn hóa hằng số nhịp độ trận đấu và đường cong choáng trong `bm-sim` (`DEFAULT_ROUND_DURATION_SECS = 90.0`, `DIZZY_DECAY_DELAY_SECS = 2.5`, reset `KO_WAKEUP_DIZZY = 0.0` kèm `KO_count` scaling `3.0s -> 6.2s` và Weight-Class Dizzy Resistance, mở rộng `MASH` giảm cả `stun_timer`, `freeze_timer`, `taser_timer`, `ko_remaining` và thoát `grab`). Trên `platform-web`, nối thông `buildHudFromRoomSnapshot` để xuất trạng thái `mash` thật từ snapshot WASM/Server, ánh xạ đầy đủ 23 `BMPlayerState` sang hệ thống Animation 3D, và bổ sung đầy đủ cờ `BMInputFlags.BLOCK`, `CROUCH`, `WAKE_UP`, `MASH` vào `useBonkimalsInput.ts` & `DesktopKeyHints.tsx`.

**Tech Stack:** Rust (`bm-sim`, `bm-protocol`, `wasm-bindgen`), TypeScript (`platform-web`, React 18, MUI v5, Three.js, Vitest).

**Spec:** [`platform-api/docs/superpowers/BONKIMALS_GAP_MASTER.md`](../BONKIMALS_GAP_MASTER.md)

## Global Constraints

- **Model Rule:** 100% code & TDD tests được thực hiện bởi **Gemini 4 Neon (Medium)** (`gemini-4-neon-medium`); **Gemini 4 Argon** chỉ lập kế hoạch và review `git diff`.
- Không thêm dependency mới trong `Cargo.toml` hoặc `package.json`.
- Giữ nguyên tính tất định (determinism) của `bm-sim` và tương thích ngược với toàn bộ test suites hiện có.
- Mọi thay đổi trong `bm-sim` phải được rebuild sang `platform-web/src/features/bonkimals/wasm/` bằng `npm run build:wasm`.

## Review Focus

- **Giải choáng (Active Wake-Up & Grab-Break Mash):** Khi người chơi bị `ko_remaining > 0`, `state == 'stunned' | 'ragdoll'`, hoặc đang bị đối thủ túm (`isBeingGrabbed`), `buildHudFromRoomSnapshot` phải trả về đối tượng `mash: { presses, required, remaining }` khác `null` để bật `ActiveMashOverlay` và cho phép nháy phím `Space` / `LMB` / `J` / `K` / `WASD` gửi `BMInputFlags.MASH` rút ngắn thời gian choáng thực tế.
- **Chống Chain-KO (Anti-Infinite Stunlock):** Khi tỉnh dậy sau khi hết `ko_remaining`, `player.dizzy` phải về `0.0` (`KO_WAKEUP_DIZZY = 0.0`) kèm `1.5s` bất tử (`KO_WAKEUP_INVULN_SECS`), đồng thời thời gian ngất tăng dần theo `ko_count` (`3.0s`, `3.8s`, `4.6s`, `5.4s`, tối đa `6.0s`).
- **Không rơi trạng thái Animation về `'idle'`:** `mapBmPlayerState` trong `snapshotToLiveFrame.ts` phải giữ nguyên hoặc map chính xác cả 23 trạng thái `BMPlayerState` (`ko_front`, `ko_back`, `ko_side`, `dizzy_stagger`, `crouching`, `climbing`, `carrying`, `carried`, `celebrate`, v.v.) và `resolveClipNameForAction` trong `rigPoseMath.ts` phải chọn đúng clip `.bin` (`get_up_front`, `get_up_back`, `ko_sleep`, `carry_overhead`, `stunned_loop`, `climb`).
- **Đỡ đòn (`BLOCK`), Cúi né (`CROUCH`) & Lay đồng đội (`WAKE_UP`):** Giữ phím Đỡ (`Control` / `B`) phải bật `BMInputFlags.BLOCK` trong `heldFlags`; nhấn phím Cúi (`Z`) phải bắn `BMInputFlags.CROUCH`; nhấn `F` khi không cầm vũ khí (hoặc đứng cạnh đồng đội bị KO) phải gửi `BMInputFlags.WAKE_UP`.

---

## Track 1: Combat Pacing, Dizzy/KO Curve & Active Mash Mechanics (`bm-sim` Rust + WASM)

### Task 1: Chuẩn Hóa Thời Gian Hiệp 90s, Đường Cong Tích Lũy Choáng (Weight-Class Dizzy & Anti-Chain-KO) & Giải Choáng Đa Trạng Thái

**Files:**
- Modify: `platform-api/games/bonkimals/bm-sim/src/ragdoll.rs`
- Modify: `platform-api/games/bonkimals/bm-sim/src/lib.rs`
- Modify: `platform-api/games/bonkimals/bm-protocol/src/lib.rs`
- Modify: `platform-web/src/features/bonkimals/wasm/*` (via `npm run build:wasm`)
- Create: `platform-api/games/bonkimals/bm-sim/tests/test_dizzy_wakeup_and_pacing.rs`

**Interfaces:**
- Consumes: `add_player_dizzy_from`, `enter_ko_sleep`, `process_input`, `WeightClass`, `RoomConfig::default`.
- Produces:
  - `pub const DEFAULT_ROUND_DURATION_SECS: f32 = 90.0;` (đồng bộ `RoomConfig::default().round_duration_seconds = 90.0` trong `bm-protocol`).
  - `pub const KO_WAKEUP_DIZZY: f32 = 0.0;` (xóa bỏ tình trạng tỉnh dậy vẫn còn 40 dizzy gây chain-KO; cập nhật test cũ nếu có assert `KO_WAKEUP_DIZZY`).
  - `pub const DIZZY_DECAY_DELAY_SECS: f32 = 2.2;` và `pub const DIZZY_DECAY_PER_SEC: f32 = 10.0;`.
  - `pub const WEIGHT_DIZZY_MULT: [f32; 3] = [1.12, 1.0, 0.85];` (Light nhận `1.12x` dizzy, Medium `1.0x`, Heavy chỉ nhận `0.85x` dizzy).
  - Trong `process_input`: khi nhận `BMInputFlags::MASH`:
    - Nếu `ko_remaining > 0.0`: giảm `ko_remaining = (ko_remaining - 0.16).max(0.05)` và `stun_timer = ko_remaining`, cộng `mash_accumulator += 1.0`.
    - Nếu `freeze_timer > 0.0 || taser_timer > 0.0`: giảm `freeze_timer = (freeze_timer - 0.14).max(0.0)`, `taser_timer = (taser_timer - 0.14).max(0.0)`, cộng `mash_accumulator += 0.8`.
    - Nếu `stun_timer > 0.0 || state == BMPlayerState::Ragdoll | BMPlayerState::Stunned`: giảm `stun_timer = (stun_timer - 0.12).max(0.0)` và cộng `mash_accumulator += 1.0` (khi `mash_accumulator >= 4.0`, tự thoát grab hoặc chuyển ngay sang `Recovering` nếu `stun_timer <= 0.15`).

- [x] **Step 1: Write failing tests in `platform-api/games/bonkimals/bm-sim/tests/test_dizzy_wakeup_and_pacing.rs`**
  - `test_weight_class_scales_dizzy_accumulation_heavy_resists_more_than_light()`
  - `test_ko_wakeup_resets_dizzy_to_zero_with_invulnerability_and_scales_ko_duration_by_ko_count()`
  - `test_mashing_reduces_ko_stun_and_freeze_timers_significantly_faster()`
- [x] **Step 2: Run test to verify it fails**
  - Run: `cargo test -p bm-sim --test test_dizzy_wakeup_and_pacing`
- [x] **Step 3: Implement Dizzy resistance, Anti-Chain-KO reset, Multi-state MASH reduction, and 90s default duration**
- [x] **Step 4: Run all Rust tests & rebuild WASM into `platform-web`**
  - Run: `cargo test -p bm-sim && cargo test -p bm-protocol`
  - Run in `platform-web`: `npm run build:wasm`
- [x] **Step 5: Commit**

---

## Track 2: Full 23-State Animation Sync, Active Mash HUD Wiring, Match Duration Selector & Hotkeys (`platform-web`)

### Task 2: Đồng Bộ Đủ 23 `BMPlayerState` & Directional Get-Up / Carry / Crouch / Stagger Clips

**Files:**
- Modify: `platform-web/src/features/bonkimals/transport/roomSnapshot.ts`
- Modify: `platform-web/src/features/bonkimals/lib/snapshotToLiveFrame.ts`
- Modify: `platform-web/src/features/bonkimals/three/rigPoseMath.ts`
- Modify: `platform-web/src/features/bonkimals/three/animation/PlushieAnimationController.ts`
- Test: `platform-web/src/features/bonkimals/three/__tests__/rigPose28Mapping.test.ts`

**Interfaces:**
- Consumes: `BMPlayerState` (`protocol.generated.ts`), `resolveClipNameForAction`, `computePhysicsBlendWeight`.
- Produces:
  - Mở rộng `BMPlayerState` và `ALL_BM_PLAYER_STATES` trong `roomSnapshot.ts` & `snapshotToLiveFrame.ts` bao phủ đủ 23 trạng thái: `'idle' | 'running' | 'jumping' | 'dashing' | 'slapping' | 'grabbing' | 'throwing' | 'tumbling' | 'ragdoll' | 'recovering' | 'stunned' | 'ledge_hanging' | 'ledge_climbing' | 'eliminated' | 'ghost' | 'crouching' | 'climbing' | 'carrying' | 'carried' | 'ko_front' | 'ko_back' | 'ko_side' | 'dizzy_stagger' | 'celebrate'`.
  - Trong `resolveClipNameForAction` (`rigPoseMath.ts`):
    - `'ko_front' | 'ko_back' | 'ko_side'` → `{ clipName: 'ko_sleep', loop: true }`
    - `'recovering' | 'recover'` → chọn `'get_up_front'` hoặc `'get_up_back'`
    - `'carrying'` → `{ clipName: 'carry_overhead', loop: true }`
    - `'carried'` → `{ clipName: 'stunned_loop', loop: true }`
    - `'crouching'` → `{ clipName: 'idle_bored', loop: true }`
    - `'climbing' | 'ledge_climbing'` → `{ clipName: 'climb', loop: false }`
    - `'ledge_hanging'` → `{ clipName: 'hang', loop: true }`
    - `'dizzy_stagger'` → `{ clipName: 'stunned_loop', loop: true }`
  - Trong `computePhysicsBlendWeight`: `'ko_front' | 'ko_back' | 'ko_side' | 'carried'` trả về `1.0` (100% ragdoll physics).

- [x] **Step 1: Write failing tests in `platform-web/src/features/bonkimals/three/__tests__/rigPose28Mapping.test.ts`**
  - Kiểm tra `mapBmPlayerState` bảo toàn cả 23 trạng thái (không đánh rơi `ko_front`, `ko_back`, `carrying`, `carried`, `crouching`, `dizzy_stagger` về `'idle'`).
  - Kiểm tra `resolveClipNameForAction` trả về đúng clip `.bin` cho `ko_front` (`ko_sleep`), `carrying` (`carry_overhead`), `ledge_hanging` (`hang`), `ledge_climbing` (`climb`), `recovering` (`get_up_front`).
- [x] **Step 2: Run test to verify it fails**
  - Run: `npm test -- --run src/features/bonkimals/three/__tests__/rigPose28Mapping.test.ts`
- [x] **Step 3: Implement 23-state mapping and clip resolution**
- [x] **Step 4: Run test to verify it passes**
  - Run: `npm test -- --run src/features/bonkimals/three/__tests__/rigPose28Mapping.test.ts`
- [x] **Step 5: Commit**

---

### Task 3: Nối Thông Giải Choáng (`mash` HUD + Multi-Key Mash) & Bộ Hotkey Chuẩn Party Animals (`Block`, `Crouch`, `Wake-Up`)

**Files:**
- Modify: `platform-web/src/features/bonkimals/hooks/useRoomMatchLoop.ts`
- Modify: `platform-web/src/features/bonkimals/hooks/useBonkimalsInput.ts`
- Modify: `platform-web/src/features/bonkimals/lib/bonkimalsKeymap.ts`
- Modify: `platform-web/src/features/bonkimals/components/DesktopKeyHints.tsx`
- Test: `platform-web/src/features/bonkimals/hooks/__tests__/mouseOrbitVsKick.test.ts`

**Interfaces:**
- Consumes: `BMInputFlags` (`MASH`, `BLOCK`, `CROUCH`, `WAKE_UP`), `buildHudFromRoomSnapshot`.
- Produces:
  - Trong `buildHudFromRoomSnapshot` (`useRoomMatchLoop.ts`):
    - Tính toán `mash` thực tế cho `myPlayer`: khi `!eliminated` và `(koRemaining > 0 || myPlayer.state === 'stunned' || myPlayer.state === 'ragdoll' || myPlayer.state === 'carried' || myPlayer.state === 'ko_front' || myPlayer.state === 'ko_back' || myPlayer.state === 'ko_side')`, trả về:
      ```ts
      mash: {
        presses: Math.min(8, Math.max(0, Math.round((4.0 - Math.min(4.0, koRemaining || 1.5)) * 2))),
        required: 8,
        remaining: Number((koRemaining > 0 ? koRemaining : 1.5).toFixed(1)),
      }
      ```
      (thay vì `mash: null`!).
    - Truyền đủ `plushie_type: p.plushie_type, color: p.color ?? null, accessory: p.accessory ?? 'none'` vào từng phần tử `placements` trong `buildHudFromRoomSnapshot` để `ResultsPodium` hiển thị đúng ngoại hình từng đấu thủ.
  - Trong `useBonkimalsInput.ts`:
    - Khi `state.mashActive === true`: nhấn `Space`, `j`, `k`, `q`, `e`, `w`, `a`, `s`, `d`, hoặc `Click chuột trái (button === 0)` đều tự động gọi `emitAction('mash')` (bắn `BMInputFlags.MASH`) để người chơi nháy phím giải choáng dễ dàng như Party Animals!
    - Khi giữ `Control` hoặc phím `b`: bật `heldFlags |= BMInputFlags.BLOCK | BMInputFlags.HEADBUTT` (và tắt `BMInputFlags.BLOCK` khi nhả phím) để kích hoạt cơ chế Đỡ đòn (Guard) trong `bm-sim`.
    - Khi nhấn phím `z`: bắn `pulseFlag(BMInputFlags.CROUCH, 140)` để Bật/Tắt Cúi né đòn (Crouch) trong `bm-sim`.
    - Khi nhấn phím `f`: gửi `pulseFlag(BMInputFlags.THROW | BMInputFlags.WAKE_UP, 140)` để vừa hỗ trợ Bỏ vũ khí (khi đang cầm đồ), vừa hỗ trợ Lay tỉnh đồng đội đang bị KO ở gần (`do_wake_up_ally`)!
  - Cập nhật `DesktopKeyHints.tsx` hiển thị gọn gàng các phím tắt chuẩn Party Animals.

- [x] **Step 1: Write failing tests in `platform-web/src/features/bonkimals/hooks/__tests__/mouseOrbitVsKick.test.ts`**
  - `buildHudFromRoomSnapshot populates non-null mash prompt when local player is knocked out or stunned and preserves placement plushie metadata`
  - `when mashActive is true, pressing Space, J, or LMB emits mash action flag`
  - `holding Control sets BMInputFlags.BLOCK, pressing Z pulses BMInputFlags.CROUCH, and pressing F pulses BMInputFlags.WAKE_UP`
- [x] **Step 2: Run test to verify it fails**
  - Run: `npm test -- --run src/features/bonkimals/hooks/__tests__/mouseOrbitVsKick.test.ts`
- [x] **Step 3: Implement active mash HUD calculation, placement metadata, and Block/Crouch/WakeUp/Mash hotkeys**
- [x] **Step 4: Run test to verify it passes**
  - Run: `npm test -- --run src/features/bonkimals/hooks/__tests__/mouseOrbitVsKick.test.ts`
- [x] **Step 5: Commit**

---

### Task 4: Chuẩn Hóa Thời Lượng Hiệp Mặc Định 90s & Bộ Chọn Thời Gian Hiệp (`60s / 90s / 120s`) Trong Phòng Chờ

**Files:**
- Modify: `platform-web/src/features/bonkimals/lib/localWasmMatchRunner.ts`
- Modify: `platform-web/src/features/bonkimals/components/LobbySettingsPanel.tsx`
- Modify: `platform-web/src/features/bonkimals/hooks/useRoomMatchLoop.ts`
- Modify: `platform-web/src/features/bonkimals/pages/BonkimalsRoomPage.tsx`
- Test: `platform-web/src/features/bonkimals/components/__tests__/lobbyAndLockerParity.test.tsx`

**Interfaces:**
- Consumes: `LocalWasmMatchConfig.roundDurationSec`, `LobbySettingsPanelProps`.
- Produces:
  - `export const DEFAULT_PARTY_ROUND_DURATION_SEC = 90;` và `export const ROUND_DURATION_OPTIONS: readonly number[] = [60, 90, 120];`.
  - Trong `LocalWasmMatchRunner.create`: đổi `const roundDuration = config.roundDurationSec ?? 90;` (thay vì `60`) để khớp hoàn hảo với thiết kế 60s tự do + 30s Sudden Death của `bm-sim`.
  - Trong `LobbySettingsPanel.tsx`: thêm hàng chọn **Thời gian hiệp (`60s Nhanh` / `90s Chuẩn` / `120s Dài`)** (`data-testid="lobby-round-duration-selector"`) với prop tùy chọn `roundDurationSec?: number; onSelectRoundDuration?: (sec: number) => void;` (mặc định `90`).

- [x] **Step 1: Write failing tests in `platform-web/src/features/bonkimals/components/__tests__/lobbyAndLockerParity.test.tsx`**
  - Kiểm tra `DEFAULT_PARTY_ROUND_DURATION_SEC === 90` và `LobbySettingsPanel` render các chip chọn thời gian hiệp `60s`, `90s`, `120s`, gọi `onSelectRoundDuration` khi click.
- [x] **Step 2: Run test to verify it fails**
  - Run: `npm test -- --run src/features/bonkimals/components/__tests__/lobbyAndLockerParity.test.tsx`
- [x] **Step 3: Update default round duration to 90s in `localWasmMatchRunner.ts` and add duration selector in `LobbySettingsPanel.tsx` & `BonkimalsRoomPage.tsx`**
- [x] **Step 4: Run test to verify it passes**
  - Run: `npm test -- --run src/features/bonkimals/components/__tests__/lobbyAndLockerParity.test.tsx`
- [x] **Step 5: Commit**
