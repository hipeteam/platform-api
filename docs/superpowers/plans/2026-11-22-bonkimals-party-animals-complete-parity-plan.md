# Bonkimals Complete Party Animals Parity (Gameplay, Audio Foley, Camera/Spectator & Full UI/UX Screens) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.
> **Model Enforcement Rule:** Implementation MUST be executed exclusively by **Gemini 4 Neon** workers. **Gemini 4 Argon** is strictly reserved for planning, coordination, and code review (zero code authoring by Argon).

**Goal:** Đưa toàn bộ trải nghiệm Bonkimals từ Gameplay Vật lý Active Ragdoll, Tương tác bề mặt sàn đấu, Âm thanh Foley & Giọng thú 2-Formant, Camera Khán giả/Ghost Toy cho đến 4 màn hình UI/UX (Title Screen, Room Locker, In-Match Diegetic HUD, Photo-Op Podium Awards) đạt chuẩn tiệm cận hoặc vượt trội so với Party Animals trên nền Web/WASM.

**Architecture:** Mở rộng mô phỏng vật lý Pure Rust (`bm-sim` + `bm_sim.wasm`) với Variable Jump Hold Boost thực sự, tự động bật Limb Self-Collision khi bị đánh văng, xoắn thân/giật đầu theo hướng đòn (Torso Twist & Directional Head Flinch), và hệ thống lực bề mặt đặc thù (Ice, Sticky Slime, Conveyor Belt). Trên `platform-web`, nâng cấp `SpatialAudioEngine` lên bộ tổng hợp giọng thú 2-Formant theo hạng cân + 6 lớp Foley SFX thực chiến, hoàn thiện vòng lặp giữ phím `Space` và phím `C` chuyển camera khán giả, đồng thời nâng cấp toàn diện 4 màn hình UI/UX theo ngôn ngữ thiết kế Party Animals (MUI v5 token system, 320px responsive, Light/Dark mode, `prefers-reduced-motion`).

**Tech Stack:** Rust (`bm-sim`, `rapier3d`, `wasm-bindgen`), TypeScript (`platform-web`, React 18, MUI v5, Three.js, WebAudio HRTF Spatial Engine, Vitest).

**Spec:** [`platform-api/docs/superpowers/BONKIMALS_GAP_MASTER.md`](../BONKIMALS_GAP_MASTER.md) & [`platform-api/docs/superpowers/specs/2026-11-22-bonkimals-party-animals-overhaul-design.md`](../specs/2026-11-22-bonkimals-party-animals-overhaul-design.md)

## Global Constraints

- **Model Rule:** Chỉ dùng **Gemini 4 Neon** để viết code và chạy TDD test; **Gemini 4 Argon** chỉ review `git diff` và nghiệm thu chất lượng.
- Không cài thêm crate Rust hay gói npm mới ngoài workspace hiện có (`Cargo.toml` / `package.json`).
- Bảo toàn 100% tính tất định (determinism) của `bm-sim` giữa `x86_64` và `wasm32-unknown-unknown`.
- Không phá vỡ backward compatibility của các bài test hiện có trong `bm-sim` và `platform-web`.
- Hỗ trợ màn hình 320px không cuộn ngang, hoạt động tốt trên cả Light/Dark mode và tôn trọng `prefers-reduced-motion`.
- Mọi task đều phải đi theo chu trình TDD: viết test fail (`RED`) → chạy xác nhận fail → viết code tối thiểu (`GREEN`) → chạy xác nhận pass → commit.

## Review Focus

- **Nhảy cao vs Nhảy thấp (Variable Jump Height):** Nhấn nhả nhanh `Space` (1 tick) chỉ nhảy độ cao cơ bản (`JUMP_IMPULSE`); giữ `BMInputFlags::JUMP` liên tục trong `0..MAX_JUMP_HOLD_TIME` (`0.15s`) khi đang bay lên (`vel.y > 0`) phải cộng gia tốc nâng làm độ cao đỉnh nhảy lớn hơn ít nhất 18%.
- **Self-collision khi bị KO/Stunned:** Khi người chơi chuyển sang `BMPlayerState::Stunned` hoặc `KnockedOut`, `rig.set_self_collision_enabled(&mut self.collider_set, true)` phải được bật để tay chân không xuyên qua thân mình, và tắt lại (`false`) khi hồi phục về `Idle`/`Running` để không cản trở bước chạy PD motor.
- **Tương tác bề mặt (Slime & Conveyor):** Khi đứng trên bề mặt Slime (`surface_damping > 0`), tốc độ tối đa và lực nhảy giảm rõ rệt; khi đứng trên bề mặt Conveyor (`conveyor_vel != 0`), nhân vật kể cả khi đứng yên vẫn bị trôi theo hướng băng chuyền.
- **Weight-Class Pitch & Formant Voice:** `sound.playPlushieGrunt` phải truyền đúng `effectivePitch` (`light: +0.15`, `heavy: -0.15`) xuống `spatialAudio.playSpeciesVocal` thay vì `void effectivePitch`, tạo tần số âm thanh khác biệt rõ giữa thú hạng nhẹ (`mochi`) và thú hạng nặng (`bu`).
- **Tương tác HUD khi bị loại (Ghost Toy & Spectate):** `GhostToyHUD` phải cho phép click/tap trực tiếp vào nút Phá rối (`onHaunt`), Hù (`onBoo`), và Đổi người xem (`onSpectate`), đồng thời hiển thị tên đấu thủ đang được camera theo dõi.

---

## Track 1: Gameplay & Active Ragdoll Physics (`platform-api/games/bonkimals/bm-sim`)

### Task 1: Variable Jump Hold Boost, Auto Ragdoll Self-Collision & Torso/Head Combat Torque

**Files:**
- Modify: `platform-api/games/bonkimals/bm-sim/src/ragdoll.rs`
- Modify: `platform-api/games/bonkimals/bm-sim/src/lib.rs`
- Test: `platform-api/games/bonkimals/bm-sim/tests/test_variable_jump_and_ragdoll_feel.rs`

**Interfaces:**
- Consumes: `BMInputFlags::JUMP`, `MAX_JUMP_HOLD_TIME`, `VARIABLE_JUMP_MULT`, `PlayerRig::set_self_collision_enabled`.
- Produces:
  - Hằng số `pub const VARIABLE_JUMP_HOLD_ACCEL: f32 = 16.5;`
  - Khi người chơi đang nhảy lên (`player.state == BMPlayerState::Jumping && !player.is_grounded`) và vẫn giữ `BMInputFlags::JUMP` trong khi `player.jump_hold_timer < MAX_JUMP_HOLD_TIME`, tăng `player.jump_hold_timer += FIXED_TIMESTEP` và cộng `VARIABLE_JUMP_HOLD_ACCEL * FIXED_TIMESTEP * WEIGHT_JUMP_MULT[player.weight_class as usize]` vào `vel.y`.
  - Tự động gọi `player.rig.set_self_collision_enabled(&mut self.collider_set, is_ragdoll_state)` khi trạng thái người chơi chuyển vào/ra khỏi `BMPlayerState::Stunned | BMPlayerState::KnockedOut`, lưu cờ `player.self_collision_active: bool` trên `PlayerPhysics`.
  - Khi tung đòn `Slap` / `ChargedSlap` / `Throw`, áp dụng `torso_twist_torque` lên `spine_02`; khi bị trúng đòn trong `execute_combat_move`, áp dụng `head_flinch_impulse` lên `rig.head` theo hướng đòn `force_dir`.

- [x] **Step 1: Write failing tests in `platform-api/games/bonkimals/bm-sim/tests/test_variable_jump_and_ragdoll_feel.rs`**
  - `test_holding_jump_flag_reaches_higher_apex_than_single_tap_jump()`
  - `test_stunned_and_ko_states_enable_limb_self_collision_and_restore_on_recovery()`
  - `test_heavy_punch_applies_head_flinch_impulse_along_hit_direction()`
- [x] **Step 2: Run test to verify it fails**
  - Run: `cargo test -p bm-sim --test test_variable_jump_and_ragdoll_feel`
- [x] **Step 3: Implement Variable Jump Hold Boost, Auto Self-Collision toggle, and Torso/Head Combat Torque in `bm-sim`**
- [x] **Step 4: Run test to verify it passes**
  - Run: `cargo test -p bm-sim --test test_variable_jump_and_ragdoll_feel`
- [x] **Step 5: Commit**

---

### Task 2: Surface Physics (Ice, Sticky Slime/Mud, Conveyor Belt) & Rebuild `bm_sim.wasm`

**Files:**
- Modify: `platform-api/games/bonkimals/bm-sim/src/lib.rs`
- Modify: `platform-web/src/features/bonkimals/wasm/*` (via `npm run build:wasm`)
- Test: `platform-api/games/bonkimals/bm-sim/tests/test_surface_hazards_physics.rs`

**Interfaces:**
- Consumes: `BMMapId`, `compute_inertial_velocity`, `BMWorld::step`.
- Produces:
  - `#[derive(Debug, Clone, Copy, PartialEq)] pub struct SurfacePhysicsProfile { pub friction: f32, pub speed_mult: f32, pub jump_mult: f32, pub conveyor_vel: Vector3<f32> }`
  - `pub fn surface_profile_for_map_at(map_id: BMMapId, pos: Vector3<f32>) -> SurfacePhysicsProfile`:
    - `SlipperyIceBreaker` / `CottonPeaks`: `friction = 0.03`, `speed_mult = 1.05`, `jump_mult = 1.0`, `conveyor_vel = zeros()`
    - `BobaMilkTeaFactory`: vùng băng chuyền (`pos.z.abs() < 2.2`) có `conveyor_vel = Vector3::new(1.85, 0.0, 0.0)`
    - `SweetCanyon` / `MarshmallowMaze` (vùng kẹo chảy `pos.x.hypot(pos.z) > 4.2`): `friction = 0.95`, `speed_mult = 0.58`, `jump_mult = 0.75`
  - `pub fn compute_inertial_velocity_with_surface(current: Vector3<f32>, desired: Vector3<f32>, is_grounded: bool, profile: SurfacePhysicsProfile, dt: f32) -> Vector3<f32>`

- [x] **Step 1: Write failing tests in `platform-api/games/bonkimals/bm-sim/tests/test_surface_hazards_physics.rs`**
  - `test_conveyor_surface_drifts_idle_player_along_belt()`
  - `test_sticky_slime_surface_reduces_top_speed_and_jump_height()`
  - `test_ice_surface_preserves_sliding_momentum()`
- [x] **Step 2: Run test to verify it fails**
  - Run: `cargo test -p bm-sim --test test_surface_hazards_physics`
- [x] **Step 3: Implement `SurfacePhysicsProfile`, `surface_profile_for_map_at`, and `compute_inertial_velocity_with_surface` in `bm-sim/src/lib.rs`**
- [x] **Step 4: Run Rust tests & rebuild WASM bundle into `platform-web`**
  - Run: `cargo test -p bm-sim --test test_surface_hazards_physics && cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown`
  - Run in `platform-web`: `npm run build:wasm`
- [x] **Step 5: Commit**

---

## Track 2: Multi-Formant Plushie Voices & Foley Audio Engine (`platform-web`)

### Task 3: Dual-Formant Plushie Voice Synth, Weight-Class Pitch & 6 New Tactical Foley SFX

**Files:**
- Modify: `platform-web/src/features/bonkimals/engine/audio/audioSynthPresets.ts`
- Modify: `platform-web/src/features/bonkimals/engine/audio/impactSfxSynth.ts`
- Modify: `platform-web/src/features/bonkimals/engine/audio/SpatialAudioEngine.ts`
- Modify: `platform-web/src/features/bonkimals/lib/sound.ts`
- Test: `platform-web/src/features/bonkimals/lib/__tests__/weight.test.ts`

**Interfaces:**
- Consumes: `PlushieDef.weightClass`, `PlushieDef.voicePitch`, `ImpactSfxName`, `SpeciesVocalReaction`.
- Produces:
  - Mở rộng `ImpactSfxName` thêm: `'footstep_plush' | 'cloth_rustle' | 'ice_skid' | 'slime_squelch' | 'camera_shutter' | 'exhausted_pant'`.
  - Mở rộng `SpatialAudioEngine.playSpeciesVocal(speciesId: string, reaction: SpeciesVocalReaction, pos?: SpatialVec3, pitchMultiplier?: number): void` sử dụng 2 nhánh formant (`formantHz` F1 và `formantHz * 2.15` F2) + sub-layer tiếng thở/chít theo `reaction`, nhân tần số với `pitchMultiplier ?? 1.0`.
  - Trong `sound.playPlushieGrunt(plushieDef, reaction, pos)`: truyền `effectivePitch` (`(plushieDef.voicePitch ?? 1.0) + weightPitchShift`) vào tham số thứ 4 của `spatialAudio.playSpeciesVocal(speciesId, reaction, pos, effectivePitch)`.

- [x] **Step 1: Write failing tests in `platform-web/src/features/bonkimals/lib/__tests__/weight.test.ts`**
  - Kiểm tra `sound.playPlushieGrunt` truyền `pitchMultiplier > 1.0` cho thú `light` (`mochi`) và `pitchMultiplier < 1.0` cho thú `heavy` (`bu`) xuống `spatialAudio.playSpeciesVocal`.
  - Kiểm tra `spatialAudio.playImpactSfx` hỗ trợ đủ 6 Foley SFX mới (`footstep_plush`, `cloth_rustle`, `ice_skid`, `slime_squelch`, `camera_shutter`, `exhausted_pant`) không throw lỗi.
- [x] **Step 2: Run test to verify it fails**
  - Run: `npm test -- --run src/features/bonkimals/lib/__tests__/weight.test.ts`
- [x] **Step 3: Implement Dual-Formant Vocal Synth, Weight Pitch forwarding, and 6 Foley SFX**
- [x] **Step 4: Run test to verify it passes**
  - Run: `npm test -- --run src/features/bonkimals/lib/__tests__/weight.test.ts`
- [x] **Step 5: Commit**

---

## Track 3: Camera, Interactive Spectator & Input Hold Parity (`platform-web`)

### Task 4: Sustained Jump Hold Flag & Spectator Cycle Key (`C`) in `useBonkimalsInput.ts`

**Files:**
- Modify: `platform-web/src/features/bonkimals/hooks/useBonkimalsInput.ts`
- Test: `platform-web/src/features/bonkimals/hooks/__tests__/mouseOrbitVsKick.test.ts`

**Interfaces:**
- Consumes: `BMInputFlags.JUMP`, `InputControllerState.eliminated`.
- Produces:
  - Khi `Space` được nhấn (`handleKeyDown`) lúc đang trong trận và chưa bị loại: bật `heldFlags |= BMInputFlags.JUMP` (ngoài `emitAction('jump')`), và khi nhả `Space` (`handleKeyUp`): tắt `heldFlags &= ~BMInputFlags.JUMP` để `consumeFrameFlags()` duy trì cờ `BMInputFlags.JUMP` suốt thời gian người chơi giữ phím `Space` (kích hoạt Variable Jump Height trong `bm-sim`).
  - Thêm callback tùy chọn `onCycleSpectate?: () => void` trong `UseBonkimalsInputOptions`; khi `state.eliminated === true` và người chơi nhấn phím `c` / `C`, gọi `opts.onCycleSpectate?.()`.

- [x] **Step 1: Write failing tests in `platform-web/src/features/bonkimals/hooks/__tests__/mouseOrbitVsKick.test.ts`**
  - `holding Space keeps BMInputFlags.JUMP active across multiple consumeFrameFlags calls until keyup`
  - `pressing C while eliminated triggers onCycleSpectate callback`
- [x] **Step 2: Run test to verify it fails**
  - Run: `npm test -- --run src/features/bonkimals/hooks/__tests__/mouseOrbitVsKick.test.ts`
- [x] **Step 3: Update `handleKeyDown` and `handleKeyUp` in `useBonkimalsInput.ts`**
- [x] **Step 4: Run test to verify it passes**
  - Run: `npm test -- --run src/features/bonkimals/hooks/__tests__/mouseOrbitVsKick.test.ts`
- [x] **Step 5: Commit**

---

### Task 5: StageCamera Spectate Follow Mode & Interactive `GhostToyHUD`

**Files:**
- Modify: `platform-web/src/features/bonkimals/three/StageCamera.ts`
- Modify: `platform-web/src/features/bonkimals/three/StageActorManager.ts`
- Modify: `platform-web/src/features/bonkimals/components/GhostToyHUD.tsx`
- Test: `platform-web/src/features/bonkimals/three/__tests__/stageCameraFollow.test.ts`

**Interfaces:**
- Consumes: `GroupFramingInput`, `GhostToyHUDProps`.
- Produces:
  - Trên `StageCamera`:
    - `setSpectateTarget(playerId: string | null): void`
    - `getSpectateTarget(): string | null`
    - `setSpectateFocusCoords(x: number, z: number): void` — khi `spectateTargetId !== null` và có tọa độ spectate hợp lệ, `updateMatch` ưu tiên bám mượt vào tọa độ của đấu thủ đang được spectate (`0.82 * spectateTarget + 0.18 * groupMid`).
  - Trên `GhostToyHUD.tsx`:
    - Hỗ trợ props tương tác đầy đủ: `hauntCooldownSec: number`, `spectatedPlayerName?: string | null`, `onHaunt?: () => void`, `onBoo?: () => void`, `onSpectate?: () => void` (giữ tương thích ngược với `_onHaunt`, `_onBoo`, `_onSpectate`).
    - Bật `pointerEvents: 'auto'` trên cụm nút điều khiển Ghost: nút **👻 Phá Rối [Space]**, nút **😱 Hù [E]**, và nút **🎥 Đang xem: {spectatedPlayerName} • Đổi [C]**.

- [x] **Step 1: Write failing tests in `platform-web/src/features/bonkimals/three/__tests__/stageCameraFollow.test.ts`**
  - `StageCamera follows spectated target coordinates when spectate mode is active`
  - `clearing spectate target returns camera focus to local player`
- [x] **Step 2: Run test to verify it fails**
  - Run: `npm test -- --run src/features/bonkimals/three/__tests__/stageCameraFollow.test.ts`
- [x] **Step 3: Implement spectate target tracking in `StageCamera.ts` & interactive buttons in `GhostToyHUD.tsx`**
- [x] **Step 4: Run test to verify it passes**
  - Run: `npm test -- --run src/features/bonkimals/three/__tests__/stageCameraFollow.test.ts`
- [x] **Step 5: Commit**

---

## Track 4: UI/UX & 4 Màn Hình Chuẩn Party Animals (`platform-web`)

### Task 6: Màn Hình 1 & 2 — Title Screen Quick-Mode Selector & Character Locker Weight/Stats Bars + Map Hazard Badges

**Files:**
- Modify: `platform-web/src/features/bonkimals/pages/BonkimalsLobbyPage.tsx`
- Modify: `platform-web/src/features/bonkimals/components/LobbySettingsPanel.tsx`
- Create: `platform-web/src/features/bonkimals/components/__tests__/lobbyAndLockerParity.test.tsx`

**Interfaces:**
- Consumes: `ROOM_MODE_OPTIONS`, `PLAYABLE_PLUSHIES`, `PLUSHIE_SKILLS`, `HC_MAPS`.
- Produces:
  - Trong `BonkimalsLobbyPage.tsx`:
    - Thêm dải chip chọn nhanh **Chế độ chơi (Đấu Trường / Tông Màu / Kẹo Dẻo Rush / Party Cup)** (`data-testid="lobby-quick-mode-selector"`) ngay trên màn hình Title; khi bấm **Chơi Nhanh Với Bot**, điều hướng tới phòng Bot ứng với mode đã chọn (`/bonkimals/rooms/BOT-PARTY`, `/bonkimals/rooms/BOT-COLOR_RUSH`, `/bonkimals/rooms/BOT-GUMMY_CANDY_RUSH`, `/bonkimals/rooms/BOT-PARTY_CUP`).
  - Trong `LobbySettingsPanel.tsx`:
    - Hàm `export function getPlushieStatBars(weightClass?: 'light' | 'medium' | 'heavy'): { weight: number; speed: number; knockbackResist: number; jump: number }`.
    - Hiển thị badge **Hạng Cân (`Hạng Nhẹ` / `Hạng Vừa` / `Hạng Nặng`)** + 3 thanh chỉ số trực quan (**Tốc Độ**, **Độ Đầm / Kháng Đẩy**, **Bật Nhảy**) + nút **🎲 Ngẫu Nhiên (`data-testid="locker-randomize-plushie-btn"`)** chọn ngẫu nhiên thú bông, màu sắc và phụ kiện.
    - Hàm `export function getMapHazardBadge(mapId: string, vi: boolean): string` gắn nhãn cơ chế sàn đấu (ví dụ: `🧊 Băng Trơn`, `⚙️ Băng Chuyền`, `🍮 Kẹo Dính`, `💨 Hơi Nước Đẩy`, `🎈 Đệm Bật Nảy`) ngay trên thẻ chọn Map.

- [x] **Step 1: Write failing tests in `platform-web/src/features/bonkimals/components/__tests__/lobbyAndLockerParity.test.tsx`**
  - `getPlushieStatBars returns distinct tactical profiles for light, medium, and heavy plushies`
  - `getMapHazardBadge returns localized hazard tags for arena maps`
  - `LobbySettingsPanel renders weight class badge, stat bars, and randomize button that randomizes selection`
- [x] **Step 2: Run test to verify it fails**
  - Run: `npm test -- --run src/features/bonkimals/components/__tests__/lobbyAndLockerParity.test.tsx`
- [x] **Step 3: Implement Quick-Mode Selector in `BonkimalsLobbyPage.tsx` and Weight Stats + Randomize + Map Hazard Badges in `LobbySettingsPanel.tsx`**
- [x] **Step 4: Run test to verify it passes**
  - Run: `npm test -- --run src/features/bonkimals/components/__tests__/lobbyAndLockerParity.test.tsx`
- [x] **Step 5: Commit**

---

### Task 7: Màn Hình 3 & 4 — In-Match Diegetic HUD (Charge/Grab/Exhausted/Spectate) & Photo-Op Podium Awards

**Files:**
- Modify: `platform-web/src/features/bonkimals/components/MatchHudOverlay.tsx`
- Modify: `platform-web/src/features/bonkimals/components/ResultsPodium.tsx`
- Modify: `platform-web/src/features/bonkimals/pages/BonkimalsRoomPage.tsx`
- Create: `platform-web/src/features/bonkimals/components/__tests__/hudAndPodiumParity.test.tsx`

**Interfaces:**
- Consumes: `MatchHudSnapshot`, `GhostToyHUD`, `ResultsPodiumProps`, `sound`.
- Produces:
  - Trong `MatchHudOverlay.tsx`:
    - Hiển thị thanh/vòng **Gồng Đấm (`data-testid="hud-charge-meter"`)** khi `chargeProgress > 0.05`.
    - Hiển thị badge **Trạng Thái 2 Tay Túm (`data-testid="hud-grab-hands-indicator"`)** khi `hud.grabLeft || hud.grabRight`.
    - Hiển thị cảnh báo **💦 Thở Dốc / Hết Sức (`data-testid="hud-exhausted-badge"`)** khi `hud.stamina < 20`.
    - Khi `hud.eliminated === true`, render `<GhostToyHUD />` ngay trong HUD với khả năng bấm **Phá Rối (`onTriggerAction('haunt')`)** và **Đổi Góc Nhìn Khán Giả (`onCycleSpectate`)** hiển thị tên người đang xem.
  - Trong `ResultsPodium.tsx`:
    - Mở rộng `PodiumPlacement` với các trường tùy chọn `plushie_type?: string`, `color?: string | null`, `accessory?: string`, `title_badge?: string`.
    - Hàm `export function computeMatchSuperlatives(placements: PodiumPlacement[], vi: boolean): Record<string, string>` tự động trao danh hiệu hài hước chuẩn Party Animals cho Top 3: **👑 Vua Võ Đài (Arena Champion)**, **🥊 Tay Đấm Thép (Heavy Striker)**, **🛡️ Thú Bông Bất Khuất (Iron Plushie)**.
    - Khi bấm nút **📸 Chụp ảnh (`bonkimals-podium-photo-btn`)**, phát âm thanh `sound.play('camera_shutter' as SfxName)` và hiển thị khung viền Polaroid kỷ niệm (`data-testid="bonkimals-podium-polaroid-frame"`) cùng từng nhân vật hiển thị đúng `plushie_type`/`color`/`accessory` riêng của họ.

- [x] **Step 1: Write failing tests in `platform-web/src/features/bonkimals/components/__tests__/hudAndPodiumParity.test.tsx`**
  - `MatchHudOverlay renders charge meter, grab hands indicator, exhausted warning, and interactive GhostToyHUD when eliminated`
  - `ResultsPodium computes Party Animals superlative titles, renders per-player plushie species, and activates Polaroid frame on photo-op`
- [x] **Step 2: Run test to verify it fails**
  - Run: `npm test -- --run src/features/bonkimals/components/__tests__/hudAndPodiumParity.test.tsx`
- [x] **Step 3: Implement HUD tactile indicators + GhostToyHUD wiring in `MatchHudOverlay.tsx` & `BonkimalsRoomPage.tsx`, and Superlatives + Polaroid Photo-Op in `ResultsPodium.tsx`**
- [x] **Step 4: Run test to verify it passes**
  - Run: `npm test -- --run src/features/bonkimals/components/__tests__/hudAndPodiumParity.test.tsx`
- [x] **Step 5: Commit**

---

## Track 5: Full-Stack Verification Gate & Argon Code Review

### Task 8: Full Rust & Web Local CI Parity Gate

- [x] **Step 1: Backend CI Parity (`platform-api/`)**
  ```bash
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown
  ```
- [x] **Step 2: Frontend CI Parity (`platform-web/`)**
  ```bash
  npm run verify:ci
  ```
- [x] **Step 3: Argon Final Whole-Branch Review (`git diff` audit against all 7 tasks & constraints)**
