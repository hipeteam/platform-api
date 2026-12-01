# Bonkimals Master Perfection Plan — Lột Xác Toàn Diện Tiệm Cận Party Animals

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.
> **Model Enforcement Rule:** Implementation runs on **Gemini 4 Neon (Medium)** (`gemini-4-neon-medium`); **Gemini 4 Argon** is used strictly for review gates (zero code authoring by Argon).

**Goal:** Đóng kín toàn bộ 8 mắt xích cuối cùng được phát hiện qua đợt khám nghiệm toàn diện (Forensic Full-Stack Audit) để Bonkimals lột xác đồng bộ từ đầu đến cuối — không còn lỗi đứt mạch giữa Physics/WASM, Audio Foley/Voice, VFX/Events, Kill Feed, 12 Bản đồ, Hotkey/Bitflags, Mobile Touch và kiểm thử E2E trên trình duyệt.

**Architecture:** Khắc phục triệt để bug trùng bit `BMInputFlags.CROUCH` / `ULTIMATE` (`1 << 23`) và đồng bộ đầy đủ `KeyMap` + `RemapButtons`; xây dựng cầu nối sự kiện hoàn chỉnh từ `SimEvent` (`bm-sim` WASM & Online) sang Audio Foley/2-Formant Voice, VFX (HitStop, Trauma Shake, Weapon Particles, KO Stars/Sleep Indicator) và Live Kill Feed; mở khóa đủ 12/12 bản đồ `BMMapId` trong phòng chờ kèm thẻ cơ chế sàn đấu; hoàn thiện nút giải choáng/chiến đấu cho Mobile 320px và khóa chặt chất lượng bằng bộ Playwright E2E + Full CI Parity Gate.

**Tech Stack:** Rust (`bm-protocol`, `bm-sim`), TypeScript (`platform-web`, React 18, MUI v5, Three.js, WebAudio HRTF Spatial Engine, Vitest, Playwright).

**Spec:** [`platform-api/docs/superpowers/BONKIMALS_GAP_MASTER.md`](../BONKIMALS_GAP_MASTER.md)

## Global Constraints

- Không cài thêm crate Rust hoặc gói npm mới ngoài workspace hiện có (`Cargo.toml` / `package.json`).
- Giữ 100% tính tất định (determinism) của `bm-sim` giữa native (`x86_64`) và WebAssembly (`wasm32-unknown-unknown`).
- Không làm vỡ bất kỳ test hiện có nào (`bm-sim`, `bm-protocol`, `bm-realtime`, 41 file Vitest của Bonkimals).
- Hỗ trợ mượt mà Light/Dark mode, `prefers-reduced-motion`, và màn hình 320px không cuộn ngang.
- Mọi task tuân thủ nghiêm ngặt TDD (`RED -> GREEN -> REFACTOR -> commit`) và kết thúc bằng Full Local CI Parity + Playwright E2E Smoke Check.

## Review Focus

- **Bitmask Parity (`BMInputFlags`):** `CROUCH` phải giữ đúng `1 << 23` (khớp 100% `bm-protocol/src/lib.rs:190`), tuyệt đối không được trùng bit với `ULTIMATE`! Khi người chơi bấm `F2` (Ultimate), phải gửi cờ kỹ năng hợp lệ mà không vô tình bật/tắt `CROUCH`.
- **Audio Spam Prevention:** Các âm thanh Foley liên tục (`footstep_plush`, `ice_skid`, `slime_squelch`, `exhausted_pant`, `playPlushieGrunt`) phải có bộ chống spam theo từng `playerId` (per-actor cooldown 240ms–900ms) để không gây rè loa hay quá tải WebAudio nodes khi 8 nhân vật cùng chạy/đánh nhau.
- **Kill Feed Deduplication:** Bộ sinh `killFeed` từ snapshot diff (`diffEliminationsToKillFeed`) chỉ thêm 1 dòng cho mỗi lần một đấu thủ chuyển từ `eliminated: false -> true`, tự động reset khi sang hiệp mới (`roundNumber` thay đổi) và giữ tối đa 4 dòng mới nhất.
- **Map Unlock Safety:** Tất cả 12 bản đồ trong `BMMapId` khi hiển thị trong `LobbySettingsPanel.tsx` đều phải có `HC_MAPS` metadata, `getMapHazardBadge`, `resolveMapThemePalette`, và tải được trên cả `LocalWasmMatchRunner` lẫn `ArenaRenderer` mà không crash hay thiếu sàn.
- **KO / Stun Visual Clarity:** Sao quay trên đầu (`syncDizzyStars`) và biểu tượng ngất (`💤`) phải hiển thị đầy đủ cho cả `ko_front`, `ko_back`, `ko_side`, `dizzy_stagger`, `stunned`, `ragdoll` và `koRemaining > 0`.

---

## Phase 1: Sửa Bug Bitflags & Đồng Bộ Toàn Bộ Hotkey / Remap

### Task 1: Sửa Bug Trùng Bit `CROUCH`/`ULTIMATE` & Mở Rộng `bonkimalsKeymap.ts` + `RemapButtons.tsx`

**Files:**
- Modify: `platform-web/src/features/bonkimals/transport/roomSnapshot.ts:176-206`
- Modify: `platform-web/src/features/bonkimals/hooks/useBonkimalsInput.ts`
- Modify: `platform-web/src/features/bonkimals/lib/bonkimalsKeymap.ts`
- Test: `platform-web/src/features/bonkimals/hooks/__tests__/mouseOrbitVsKick.test.ts`

**Interfaces:**
- Consumes: `bm-protocol/src/lib.rs` `BMInputFlags` (`CROUCH = 1 << 23`, `LIGHT_ATTACK = 1 << 24`, `HEAVY_ATTACK = 1 << 25`, `PARRY = 1 << 26`).
- Produces:
  - Trong `roomSnapshot.ts`: giữ `CROUCH: 1 << 23`, bổ sung `LIGHT_ATTACK: 1 << 24`, `HEAVY_ATTACK: 1 << 25`, `PARRY: 1 << 26`, và định nghĩa `ULTIMATE: (1 << 9) | (1 << 16)` (`SKILL | CHARGED_SLAP` — không bao giờ trùng bit `CROUCH`!).
  - Trong `bonkimalsKeymap.ts`: mở rộng `RemappableAction` & `DEFAULT_KEYMAP` thêm `'block'` (`'b'`), `'crouch'` (`'z'`), `'wake_up'` (`'f'`) để người chơi tùy chỉnh được mọi phím mới trong `RemapButtons.tsx`.

- [x] **Step 1: Write failing tests in `mouseOrbitVsKick.test.ts`**
  - `BMInputFlags.ULTIMATE does not collide with BMInputFlags.CROUCH`
  - `DEFAULT_KEYMAP includes block, crouch, and wake_up remappable actions`
- [x] **Step 2: Run test to verify RED failure**
  - Run: `npm test -- --run src/features/bonkimals/hooks/__tests__/mouseOrbitVsKick.test.ts`
- [x] **Step 3: Fix `BMInputFlags` in `roomSnapshot.ts` and extend `bonkimalsKeymap.ts` / `useBonkimalsInput.ts`**
- [x] **Step 4: Run test to verify GREEN pass & Commit**

---

## Phase 2: Nối Dây 100% Foley Audio, 2-Formant Plushie Voices & Combat SimEvents

### Task 2: Kích Hoạt 6 Foley SFX & Giọng Thú 2-Formant Theo Hạng Cân Trong Vòng Lặp Gameplay (`StageActorManager.ts`)

**Files:**
- Modify: `platform-web/src/features/bonkimals/three/StageActorManager.ts`
- Create: `platform-web/src/features/bonkimals/three/__tests__/stageActorAudioVfxParity.test.ts`

**Interfaces:**
- Consumes: `sound.playPlushieGrunt`, `spatialAudio.playImpactSfx`, `PLUSHIES`, `mapId`.
- Produces:
  - Hàm thuần có thể unit-test: `export function resolveMovementSurfaceSfx(mapId: string, x: number, z: number): 'ice_skid' | 'slime_squelch' | 'footstep_plush'`
  - Trong `StageActorManager.syncMatchPlayers`:
    - Theo dõi per-actor cooldown (`lastFootstepAt`, `lastExhaustedAt`, `prevGrabActive`, `prevStaminaLow`, `prevActionState`).
    - Khi nhân vật đang chạy trên mặt đất (`speed > 1.8 && actor.z < 0.25 && !ghostLike`): phát `footstep_plush` / `ice_skid` / `slime_squelch` 3D theo nhịp `280ms`.
    - Khi vừa bật `grabLeft` hoặc `grabRight`: phát `cloth_rustle` tại vị trí 3D của nhân vật.
    - Khi `stamina < 20` chuyển từ `>= 20`: phát `exhausted_pant` (cooldown `2.2s`).
    - Khi chuyển sang trạng thái chiến đấu (`slapping`, `throwing`, `kick`, `dropkick`, `headbutt`), trúng đòn (`stunned`, `ragdoll`, `dizzy_stagger`), bị KO (`ko_front`, `ko_back`, `ko_side`), dùng chiêu (`skill`), hoặc ăn mừng (`celebrate`): gọi `sound.playPlushieGrunt(plushieDef, reaction, pos)` với đúng `weightClass` pitch!
  - Mở rộng điều kiện `vfx.syncDizzyStars` bao gồm đủ `'stunned' | 'ragdoll' | 'ko_sleep' | 'ko_front' | 'ko_back' | 'ko_side' | 'dizzy_stagger'` hoặc `(p.koRemaining ?? 0) > 0 || (p.dizzy ?? 0) >= 85`, và hiển thị nhãn `💤 {koRemaining.toFixed(1)}s` trên nameplate khi đang bị KO!

- [x] **Step 1: Write failing tests in `stageActorAudioVfxParity.test.ts`**
  - `resolveMovementSurfaceSfx returns ice_skid on cotton_peaks, slime_squelch on outer sweet_canyon/marshmallow_maze, and footstep_plush on normal floors`
  - `StageActorManager triggers playPlushieGrunt with weight-aware PlushieDef on combat/KO transitions and activates dizzy stars for ko_front/ko_back/ko_side`
- [x] **Step 2: Run test to verify RED failure**
- [x] **Step 3: Implement audio/VFX wiring and KO sleep indicator in `StageActorManager.ts`**
- [x] **Step 4: Run test to verify GREEN pass & Commit**

---

### Task 3: Nối Thông Toàn Bộ `SimEvent` (VFX, Weapon SFX, HitStop, Camera Shake) & Live Kill Feed Cho WASM + Online

**Files:**
- Modify: `platform-web/src/features/bonkimals/hooks/useRoomMatchLoop.ts`
- Modify: `platform-web/src/features/bonkimals/three/BonkimalsStage.tsx`
- Create: `platform-web/src/features/bonkimals/hooks/__tests__/killFeedAndEvents.test.ts`

**Interfaces:**
- Consumes: `SimEventLike` (`HitPause`, `ScreenShake`, `ItemUsed`, `ItemPickedUp`, `SkillTriggered`, `ChaosCard`, `RoundEnd`), `HC_WEAPONS`, `KillFeedItem`.
- Produces:
  - Hàm thuần `export function diffEliminationsToKillFeed(prevRoster, nextRoster, existingFeed, nowMs): KillFeedItem[]` tự động phát hiện đấu thủ vừa bị loại (`eliminated: false -> true`), tạo thông báo Kill Feed chuẩn Party Animals (`ring_out` / `bonk`), giữ tối đa 4 dòng mới nhất, và reset khi đổi vòng.
  - Hàm thuần `export function resolveWeaponImpactSfx(itemType: string): SfxName` map chính xác 15 loại vũ khí/đồ chơi (`frying_pan -> frying_pan_clang`, `toy_hammer -> toy_hammer`, `freeze_gun -> freeze_ray`, `taser_gun -> taser_zap`, `bomb -> bomb_boom`, `water_balloon -> water_splash`, v.v.).
  - Trong `useRoomMatchLoop.ts`: khi `LocalWasmMatchRunner` phát ra `SimEvent` (`HitPause`, `ScreenShake`, `ItemUsed`, `ItemPickedUp`, `SkillTriggered`, `ChaosCard`, `RoundEnd`), phát đúng âm thanh tương ứng + đẩy xung lực `impactTrigger` (`hitStop`, `trauma`, `koPulse`) vào `LiveRenderFrame` để `BonkimalsStage` kích hoạt rung màn hình & dừng hình thật sự!

- [x] **Step 1: Write failing tests in `killFeedAndEvents.test.ts`**
  - `diffEliminationsToKillFeed emits a KillFeedItem once when a player transitions to eliminated and caps list at 4`
  - `resolveWeaponImpactSfx maps frying_pan, toy_hammer, freeze_gun, taser_gun, and bomb to their authentic Foley SFX`
- [x] **Step 2: Run test to verify RED failure**
- [x] **Step 3: Implement Kill Feed tracker and full `SimEvent` audio/VFX bridge in `useRoomMatchLoop.ts` & `BonkimalsStage.tsx`**
- [x] **Step 4: Run test to verify GREEN pass & Commit**

---

## Phase 3: Mở Khóa Toàn Bộ 12 Bản Đồ & Hoàn Thiện Mobile Touch 320px

### Task 4: Mở Khóa Đủ 12/12 Bản Đồ `BMMapId` Trong Phòng Chờ & Kiểm Tra Độ Khớp Render 3D

**Files:**
- Modify: `platform-web/src/features/bonkimals/components/LobbySettingsPanel.tsx`
- Modify: `platform-web/src/features/bonkimals/types.ts`
- Modify: `platform-web/src/features/bonkimals/three/arenaThemes.ts`
- Test: `platform-web/src/features/bonkimals/components/__tests__/lobbyAndLockerParity.test.tsx`

**Interfaces:**
- Consumes: `HC_MAPS`, `BMMapId` (12 maps: `steaming_dimsum_table`, `floating_ducky_tub`, `gummy_spring_box`, `tet_candy_tray`, `boba_milk_tea_factory`, `toy_train_station`, `velvet_valley`, `sweet_canyon`, `marshmallow_maze`, `gummy_plains`, `cotton_peaks`, `bouncy_arena`).
- Produces:
  - Mở rộng `ARENA_MAP_IDS` trong `LobbySettingsPanel.tsx` chứa đủ 12 bản đồ `BMMapId`.
  - Đảm bảo `mapsToShow` khi ở chế độ `plushie_knockout` hoặc `party_cup` cho phép chọn toàn bộ 12 bản đồ (ưu tiên map đúng mode lên đầu), và khi ở `color_rush` / `gummy_candy_rush` hiển thị đủ toàn bộ 4 map chuyên dụng của mode đó (không bị lọc mất `gummy_plains`, `sweet_canyon`, `boba_milk_tea_factory`, `tet_candy_tray`, `toy_train_station`, `gummy_spring_box`!).
  - Cập nhật `getMapHazardBadge` có nhãn sắc nét cho cả 12/12 map (thêm `🚂 Tàu hỏa cản đường` cho `toy_train_station`, `🏮 Khay mứt xoay` cho `tet_candy_tray`, `🌈 Sàn màu sụp` cho `gummy_plains`).

- [x] **Step 1: Write failing tests in `lobbyAndLockerParity.test.tsx`**
  - `ARENA_MAP_IDS exposes all 12 canonical BMMapId maps and every map has a non-default or specific hazard badge & theme palette`
- [x] **Step 2: Run test to verify RED failure**
- [x] **Step 3: Unlock all 12 maps in `LobbySettingsPanel.tsx` and verify `arenaThemes.ts` palettes**
- [x] **Step 4: Run test to verify GREEN pass & Commit**

---

### Task 5: Nâng Cấp Điều Khiển Cảm Ứng Mobile 320px (Nút Giải Choáng Cỡ Lớn, Đỡ/Lăn, Giữ Nhảy Cao)

**Files:**
- Modify: `platform-web/src/features/bonkimals/components/MatchHudOverlay.tsx`
- Test: `platform-web/src/features/bonkimals/components/__tests__/hudAndPodiumParity.test.tsx`

**Interfaces:**
- Consumes: `isTouchMode`, `hud.mash`, `onHoldAction`, `onTriggerAction`, `BMInputFlags`.
- Produces:
  - Khi `isTouchMode === true`:
    - Nút **Nhảy** dùng `onPointerDown` → `onHoldAction(BMInputFlags.JUMP, true)` + `onTriggerAction('jump')` và `onPointerUp`/`onPointerCancel` → `onHoldAction(BMInputFlags.JUMP, false)` để Mobile cũng thực hiện được **Variable Jump Height**!
    - Khi `hud.mash !== null` (đang bị KO/choáng/bị túm): hiển thị nút chạm cỡ lớn **`⚡ NHÁY ĐỂ TỈNH!`** (`data-testid="touch-mash-wake-btn"`) gọi `onTriggerAction('mash')` trực tiếp ở vùng ngón cái phải.
    - Bổ sung nút chạm **Đỡ (`🛡️`)** giữ `BMInputFlags.BLOCK` gọn gàng không gây cuộn ngang trên chiều rộng 320px.

- [x] **Step 1: Write failing tests in `hudAndPodiumParity.test.tsx`**
  - `in touch mode, holding Jump button activates BMInputFlags.JUMP hold, and when mash is active a tactile touch-mash-wake-btn triggers mash action`
- [x] **Step 2: Run test to verify RED failure**
- [x] **Step 3: Implement Mobile Touch upgrades in `MatchHudOverlay.tsx`**
- [x] **Step 4: Run test to verify GREEN pass & Commit**

---

## Phase 4: Nghiệm Thu Toàn Diện (Full CI Parity + Playwright E2E + Argon Final Review)

### Task 6: Full Local CI Parity Gate & Playwright E2E Visual/Runtime Verification

- [x] **Step 1: Rust CI Parity (`platform-api/`)**
  ```bash
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown
  ```
- [x] **Step 2: Web CI Parity (`platform-web/`)**
  ```bash
  npm run verify:ci
  ```
- [x] **Step 3: Playwright E2E Smoke Test (`platform-web/`)**
  ```bash
  npx playwright test tests/playwright/bonkimals*.spec.ts
  ```
- [x] **Step 4: Argon Final Whole-Branch Review** (kiểm tra toàn bộ `git diff` không có lỗi logic, không spam audio, không leak memory, không có secret).
