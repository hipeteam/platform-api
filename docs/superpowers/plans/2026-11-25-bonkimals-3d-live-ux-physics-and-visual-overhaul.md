# Bonkimals 3D Live Movement, Controls, Animal Visuals & UI Overhaul — Detailed Superpowers Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:subagent-driven-development` (recommended) or `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Eliminate every live-observed Bonkimals 3D physics/ragdoll collapse bug, movement/controls/camera defect, ugly 3D animal geometry/shading/VFX artifact, leftover dual render mode (`GLB | Geo`), and UI overlap across Lobby, Room Lobby, In-Match HUD, Pause Modal, and Victory Podium.

**Architecture:** Fix root causes in strict dependency order across both repositories (`platform-api/games/bonkimals/bm-sim` + `platform-web/src/features/bonkimals`). Layer 1 stabilizes the deterministic 28-bone Rapier3D simulation and regenerates `bm_sim_bg.wasm`. Layer 2 restores full camera follow, aligns control hints 1:1 with `useBonkimalsInput.ts`, and unlocks `Bot AI: 0` solo practice. Layer 3 removes the leftover `GLB | Geo` dev toggle (unifying `'3d-glb'`), fixes the black-box `"BONK!"` sprite, and clears leftover match props. Layer 4 upgrades 3D plushie visual craft, grounding, studio bounce lighting, and arena backdrop. Layer 5 polishes all 4 UI screens. Layer 6 locks everything down with a Playwright live-feel E2E gate.

**Tech Stack:** Rust (`bm-sim`, `rapier3d` `enhanced-determinism`, `wasm-pack`), TypeScript, React 18, MUI v5, Three.js (`THREE.WebGLRenderer`, `PlushieRigV2`), Blender Python/MCP asset pipeline (`scripts/blender/`), Vitest, Playwright.

**Spec / Live Browser Audit Evidence (2026-11-25, `1280×800`, `http://localhost:3000/bonkimals` & `/bonkimals/rooms/BOT-PARTY`):**
1. **Ragdoll Frame-1 Explosion & Countdown Collapse:** `bm-sim/src/ragdoll.rs:55-60` sets `player_collision_groups()` to `InteractionGroups::new(self_group, Group::ALL)` (self-collision **ON**), while `bm-sim/src/lib.rs:1306` initializes `self_collision_active: false`. On standing ticks, `should_enable_self_collision == false` equals `player.self_collision_active == false` (`lib.rs:4629`), so self-collision is **never disabled**. Overlapping colliders (`PELVIS`↔`SPINE_02`, `HEAD`↔`SPINE_03`, `THIGH_L`↔`THIGH_R`) explode on Frame 1, triggering `CONTACT_FORCE_EVENTS` (`>= 12.0`), causing instant 72% stun, flat-on-back spawns, and double-KOs during `3..2..1` countdown.
2. **Race-to-3-Crowns Ends Early (`1-1` / `2-0`):** `bm-sim/src/lib.rs:682-683` sets `max_rounds = 3` equal to `win_target = 3`; `round_number > max_rounds` (`lib.rs:5995`) ends the match after 3 total rounds even if nobody reached 3 crowns.
3. **Camera Follow Crushed to 20%:** `StageCamera.ts:275-276` multiplies `targetX` and `targetZCenter` by `0.2` and clamps to `±1.1m` / `±0.9m`, letting players slide off-edge out of frame.
4. **Controls vs Key-Hints Contradiction:** `DesktopKeyHints.tsx:36,45-46` lists `"Giữ RMB / E Túm & Ném"`, `"Cuộn chuột / L Húc đầu / Lăn né"`, and `"LMB / J Giữ đấm mạnh"`, contradicting `useBonkimalsInput.ts` (LMB hold = Grab, RMB drag = Camera Orbit, RMB tap = Kick, LMB+RMB = Throw, `C`/`B`/`Ctrl`/`MMB` = Headbutt, `L` is unbound). Ghost banner also says `"SPACE/H"` while `H` toggles key hints.
5. **Leftover `GLB | Geo` Toggle & Black-Box `"BONK!"`:** `BonkimalsLobbyPage.tsx:309-341` and `RoomTopBar.tsx:138-159` still expose a dev-only `GLB | Geo` switcher (`useRenderMode.ts:18-21`), where `Geo` crashes shader compilation (`PlushieMaterial.ts:87` vs `:120`). `VfxSystem.ts:101-102` fills the `BONK!` sprite with opaque `#000000` instead of transparent `clearRect`.
6. **Ugly 3D Animals, Floating Feet & Bare Arena:** Lumpy SDF silhouettes, jagged belly/muzzle seams, tiny 2px eyes on `Bếp`, melted eyes on `Bơ`/`Cốm`, upright ears on `Bơ` despite *"Tai cụp"* copy; feet float above the Z-fighting turntable & podium cubes; confetti/steamer props persist behind room lobby; background is bare grey blocks.
7. **UI Overlaps:** `/bonkimals` `"Tên hiển thị"` overlaps input border and bottom bar wraps onto 2 cramped rows; Room Lobby side panels cover outer 3D characters, duplicate `BOT-PARTY`, truncate description, lock `Bot AI` min at `1`, and have `"Đua 3 👑 )"`; Pause modal clips footer buttons at `1280×800`; `"BONK! CHIẾN THÔI!"` lingers behind round-end modal; Podium `#1` nameplate covers crown, `#2` wears unearned crown, `#1`/`#2` pills overlap avatars.

## Global Constraints

- **Pure Rust + WASM Determinism:** `bm-sim` must pass native `cargo test` and `cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown`; `platform-web/src/features/bonkimals/wasm/bm_sim_bg.wasm` must be rebuilt via `npm run build:wasm` after any `bm-sim` change.
- **Zero New Dependencies:** Do not add any npm or Cargo dependency (Ponytail Ladder of Laziness).
- **UI Stack:** MUI v5 + React 18 + existing `src/theme.ts` tokens only; no Tailwind/shadcn; must support Light/Dark mode, `320px` mobile width, keyboard focus, and `prefers-reduced-motion`.
- **Single 3D Render Mode:** Unify strictly on `'3d-glb'` (`PlushieRigV2`); do not expose `Geo` / `2.5d` toggles in UI.
- **Heavy Assets → Cloudflare R2:** Any updated `.glb` files live in `public/assets/` (gitignored), checked via `npm run assets:check` (< 8.5 GB quota), and synced via `npm run assets:sync` (manifest committed).
- **Local CI Parity Mandatory:** Rust (`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `wasm32` check) and Web (`npm run verify:ci`).

## Review Focus

1. **Frame-1 Standing Stability Across All 4 Maps:** Spawning 2 players on `SteamingDimsumTable`, `CottonPeaks`, `FloatingDuckyTub`, and `BouncyArena` and stepping 240 ticks (3s countdown + 1s idle) yields `dizzy == 0.0`, `ko_remaining == 0.0`, `!is_eliminated`, and upright pelvis `up.y > 0.85`.
2. **Sustained Upright Locomotion:** Holding cardinal movement `(±1, 0)` and `(0, ±1)` for 45 ticks moves the animal > `1.0m` in the commanded direction with `pelvis up.y > 0.75` and `dizzy == 0.0`.
3. **Single Unified `'3d-glb'` Mode:** Stale `localStorage` values (`'3d-geo'`, `'2.5d'`) always normalize to `'3d-glb'`; zero `GLB | Geo` toggle buttons exist in Lobby or Room TopBar.
4. **Control Legend Truthfulness:** Every keycap in `DesktopKeyHints` and `GhostToyHUD` matches an active handler in `useBonkimalsInput.ts` (zero phantom `L`, zero `Giữ RMB` for grab, zero `H` haunt conflict).
5. **Viewport Containment (`1280×800` & `320px`):** Pause Modal footer buttons (`"Hướng dẫn 45s"`, `"Rời phòng"`), Room Lobby center 3D lineup, Lobby bottom bar, and Victory Podium crown/nameplate/avatar rows render cleanly with zero clipping or overlap.

---

### Task 1: Fix 28-Bone Ragdoll Frame-1 Explosion, Countdown Freeze & Race-to-3-Crowns Cap (`bm-sim` + WASM)

**Files:**
- Modify: `platform-api/games/bonkimals/bm-sim/src/ragdoll.rs:55-67,300-395,615-725`
- Modify: `platform-api/games/bonkimals/bm-sim/src/lib.rs:675-690,1390-1405,4610-4640,5870-6030`
- Rebuild: `platform-web/src/features/bonkimals/wasm/bm_sim_bg.wasm` + `bm_sim.js`
- Test: `platform-api/games/bonkimals/bm-sim/src/lib.rs` (`#[cfg(test)] mod tests`)

**Interfaces:**
- Consumes: `RigHandles::set_self_collision_enabled(&self, collider_set: &mut ColliderSet, enabled: bool)`, `BMPhase::Countdown`, `SimWorld::step_with_events`
- Produces:
  - `pub fn player_collision_groups(slot: u32) -> InteractionGroups` returning self-collision **OFF** by default (`InteractionGroups::new(self_group, Group::ALL & !self_group)`).
  - `RigHandles::set_self_collision_enabled` enabling self-collision only on distal limb bones (`forearm_l`, `hand_l`, `forearm_r`, `hand_r`, `shin_l`, `foot_l`, `shin_r`, `foot_r`) against `pelvis`/`spine_02`/`head` during KO/Ragdoll so overlapping spine/pelvis/thigh colliders never self-explode.
  - `SimWorld::new_with_mode` & `set_win_target(win_target: u32)` setting `max_rounds = win_target.saturating_mul(3).max(9)` so `"Đua 3 👑"` plays until a player actually reaches 3 crowns.

- [ ] **Step 1: Write 3 failing Rust unit tests in `platform-api/games/bonkimals/bm-sim/src/lib.rs`**

```rust
#[test]
fn test_spawn_stability_all_active_maps() {
    let maps = [
        BMMapId::SteamingDimsumTable,
        BMMapId::CottonPeaks,
        BMMapId::FloatingDuckyTub,
        BMMapId::BouncyArena,
    ];
    for map_id in maps {
        let mut world = SimWorld::new_with_mode(
            BMGameMode::PlushieKnockout,
            map_id,
            3,
            90.0,
            42,
            false,
        );
        let p1 = Uuid::from_u128(1);
        let p2 = Uuid::from_u128(2);
        world.add_player(p1, "P1".into(), "bo".into(), true, Vector3::new(-2.0, 1.08, 0.0));
        world.add_player(p2, "P2".into(), "miu".into(), false, Vector3::new(2.0, 1.08, 0.0));
        world.start_match();

        for _ in 0..240 {
            world.step(&[]);
        }

        for pid in [p1, p2] {
            let p = world.players.get(&pid).expect("player exists");
            assert_ne!(p.state, BMPlayerState::Eliminated, "map {:?} eliminated on idle", map_id);
            assert_eq!(p.dizzy, 0.0, "map {:?} self-stunned on spawn: dizzy={}", map_id, p.dizzy);
            assert_eq!(p.ko_remaining, 0.0, "map {:?} self-KO on spawn", map_id);
            let pelvis = world.rigid_body_set.get(p.rig.pelvis).expect("pelvis body");
            assert!(pelvis.translation().y > 0.25, "map {:?} fell through floor: y={}", map_id, pelvis.translation().y);
            let up = pelvis.rotation().transform_vector(&Vector3::y());
            assert!(up.y > 0.85, "map {:?} collapsed on spawn: up.y={}", map_id, up.y);
        }
    }
}

#[test]
fn test_upright_walk_all_cardinal_directions() {
    let mut world = SimWorld::new_with_mode(BMGameMode::PlushieKnockout, BMMapId::BouncyArena, 3, 90.0, 7, false);
    let p1 = Uuid::from_u128(1);
    let p2 = Uuid::from_u128(2);
    world.add_player(p1, "P1".into(), "bo".into(), true, Vector3::new(0.0, 1.08, 0.0));
    world.add_player(p2, "P2".into(), "miu".into(), false, Vector3::new(3.0, 1.08, 0.0));
    world.start_match();
    for _ in 0..200 { world.step(&[]); } // finish countdown

    let start_pos = *world.rigid_body_set.get(world.players[&p1].rig.pelvis).unwrap().translation();
    for seq in 1..=45 {
        world.step(&[ClientInput {
            player_id: p1, sequence: seq, tick: world.tick, flags: 0,
            move_x: 1.0, move_z: 0.0, look_yaw: 0.0, look_pitch: 0.0, timestamp_ms: 0,
        }]);
    }
    let after_x = *world.rigid_body_set.get(world.players[&p1].rig.pelvis).unwrap().translation();
    let up_x = world.rigid_body_set.get(world.players[&p1].rig.pelvis).unwrap().rotation().transform_vector(&Vector3::y());
    assert!(after_x.x - start_pos.x > 1.0, "expected +X movement > 1.0m, got {}", after_x.x - start_pos.x);
    assert!(up_x.y > 0.75, "player tumbled while walking +X: up.y={}", up_x.y);
    assert_eq!(world.players[&p1].dizzy, 0.0);
}

#[test]
fn test_race_to_three_crowns_does_not_end_at_two_zero() {
    let mut world = SimWorld::new_with_mode(BMGameMode::PlushieKnockout, BMMapId::BouncyArena, 3, 90.0, 99, false);
    assert_eq!(world.win_target, 3);
    assert!(world.max_rounds >= 9, "safety round cap must allow draws/alternating wins up to 3 crowns");
}
```

- [ ] **Step 2: Run targeted `bm-sim` tests to confirm RED**

Run: `cargo test -p bm-sim test_spawn_stability_all_active_maps test_upright_walk_all_cardinal_directions test_race_to_three_crowns`
Expected: FAIL (self-collision causes instant dizzy/collapse on spawn and `max_rounds == 3`).

- [ ] **Step 3: Implement physics stability, countdown guard, and crown cap in `ragdoll.rs` & `lib.rs`**

1. `bm-sim/src/ragdoll.rs:55-60`: change `player_collision_groups(slot: u32)` to return `InteractionGroups::new(self_group, Group::ALL & !self_group)` (self-collision OFF by default, matching `PlayerPhysics.self_collision_active == false`).
2. `bm-sim/src/ragdoll.rs` (`set_self_collision_enabled`): only toggle self-collision on distal limb colliders (`FOREARM_L`, `HAND_L`, `FOREARM_R`, `HAND_R`, `SHIN_L`, `FOOT_L`, `SHIN_R`, `FOOT_R`) while keeping core torso/head/thigh colliders free of self-overlap impulses.
3. `bm-sim/src/lib.rs` (`step_physics` / `BMPhase::Countdown`): when `self.phase == BMPhase::Countdown`, bypass hazard forces (`update_hazards`), bypass bot combat/movement, bypass out-of-bounds elimination, and damp pelvis velocity (`linvel *= 0.85`, `angvel *= 0.80`) while keeping upright PD torque active.
4. `bm-sim/src/lib.rs:682-683` & `set_win_target`: set `win_target: max_rounds.max(1)` and `max_rounds: max_rounds.saturating_mul(3).max(9)` (and in `set_win_target`, update `self.max_rounds = self.max_rounds.max(win_target.saturating_mul(3).max(9))`).

- [ ] **Step 4: Run `bm-sim` tests, check `wasm32`, and rebuild WASM**

Run:
```powershell
Set-Location c:\laragon\www\platform-api
cargo test -p bm-sim
cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown
Set-Location c:\laragon\www\platform-web
npm run build:wasm
```
Expected: All `bm-sim` tests PASS, `wasm32` compiles with 0 errors, `bm_sim_bg.wasm` rebuilt.

- [ ] **Step 5: Commit Task 1**

```bash
git add games/bonkimals/bm-sim/src/ragdoll.rs games/bonkimals/bm-sim/src/lib.rs
git commit -m "fix(bm-sim): disable default ragdoll self-collision, stabilize countdown, and fix race-to-3-crowns cap"
```

**DoD:** All 4 active maps spawn upright with `dizzy == 0`, cardinal WASD walks smoothly without self-tripping, and `"Đua 3 👑"` only finishes when a player reaches 3 crowns.

---

### Task 2: Fix Camera Follow Clamp, Control Legend Truthfulness & `Bot AI: 0` Solo Practice

**Files:**
- Modify: `platform-web/src/features/bonkimals/three/StageCamera.ts:274-277`
- Modify: `platform-web/src/features/bonkimals/components/DesktopKeyHints.tsx:20-48`
- Modify: `platform-web/src/features/bonkimals/components/GhostToyHUD.tsx` + any `"SPACE/H"` ghost prompt in `BonkimalsMatchOverlays.tsx`
- Modify: `platform-web/src/features/bonkimals/components/lobby-settings/LobbyMatchRulesSection.tsx:49`
- Test: `platform-web/src/features/bonkimals/three/__tests__/stageCameraFollow.test.ts`
- Test: `platform-web/src/features/bonkimals/__tests__/useBonkimalsInput.test.ts`

**Interfaces:**
- Consumes: `useBonkimalsInput.ts` bindings (`LMB` tap = Punch, `LMB` hold / `Q` / `E` = Grab, `LMB+RMB` = Throw, `RMB` tap = Kick, `RMB` drag = Orbit Camera, `Space+RMB`/`K` = Dropkick, `C`/`B`/`Ctrl`/`MMB` = Headbutt, `Shift+C/Ctrl` = Roll, `J` hold = Charged Punch)
- Produces: Uncrushed `StageCamera.updateMatch` rim clamp (`±3.8m` X, `±3.2m` Z), truthful `buildDesktopKeyHintItems()`, and `minBots = 0` in `LobbyMatchRulesSection.tsx`.

- [ ] **Step 1: Write failing Vitest tests for camera follow and key-hint parity**

In `stageCameraFollow.test.ts`:
```ts
it('tracks local player near arena rim without crushing focus to 20%', () => {
  const stageCam = new StageCamera();
  const camera = new THREE.PerspectiveCamera(38, 16 / 9, 0.1, 120);
  const shake = new THREE.Vector3();
  for (let i = 0; i < 60; i += 1) {
    stageCam.updateMatch(camera, 1 / 60, {
      minX: 3.5, maxX: 4.2, minZ: -0.5, maxZ: 0.5,
      activeCount: 2, focusX: 4.2, focusZ: 0.0, hasFocus: true,
    }, shake);
  }
  expect(camera.position.x).toBeGreaterThan(2.5);
});
```

In `useBonkimalsInput.test.ts`:
```ts
it('DesktopKeyHints matches actual useBonkimalsInput bindings with zero phantom keys', () => {
  const items = buildDesktopKeyHintItems({});
  const keycaps = items.map((i) => i.keycap).join(' | ');
  expect(keycaps).not.toContain('Giữ RMB');
  expect(keycaps).not.toMatch(/\/\s*L\b/);
  expect(keycaps).toContain('Giữ LMB');
  expect(keycaps).toContain('C / Ctrl');
});
```

- [ ] **Step 2: Run Vitest to confirm RED**

Run: `npx vitest run src/features/bonkimals/three/__tests__/stageCameraFollow.test.ts src/features/bonkimals/__tests__/useBonkimalsInput.test.ts`
Expected: FAIL (`camera.position.x <= 1.1`, `keycaps` contains `'Giữ RMB'` and `'/ L'`).

- [ ] **Step 3: Implement camera follow fix, truthful key hints, Ghost HUD fix, and `Bot AI: 0`**

1. `StageCamera.ts:274-277`: replace `targetX * 0.2` (`±1.1`) / `targetZCenter * 0.2` (`±0.9`) with `targetX = Math.max(-3.8, Math.min(3.8, targetX))` and `targetZCenter = Math.max(-3.2, Math.min(3.2, targetZCenter))`.
2. `DesktopKeyHints.tsx:33-47`: update items to match `useBonkimalsInput.ts` 1:1 and auto-minimize after `6_000ms`:
   - `WASD` Di chuyển · `Shift` Nước rút · `Space` Nhảy
   - `LMB / J` Đấm (Giữ `J` đấm mạnh)
   - `Giữ LMB / Q·E` Túm · `LMB + RMB` Ném
   - `RMB` Đá / Kéo xoay góc nhìn · `Space + RMB / K` Phi thân đá
   - `C / Ctrl` Húc đầu · `Shift + C` Lăn né
3. Search and replace `"SPACE/H"` in `GhostToyHUD.tsx` / `BonkimalsMatchOverlays.tsx` with `"SPACE"` so `H` exclusively toggles key hints.
4. `LobbyMatchRulesSection.tsx:49`: change `const minBots = isLocalBotRoom ? 1 : 0;` to `const minBots = 0;` and display `(Tập tự do)` next to `Bot AI: 0`.

- [ ] **Step 4: Run Vitest to verify GREEN**

Run: `npx vitest run src/features/bonkimals/three/__tests__/stageCameraFollow.test.ts src/features/bonkimals/__tests__/useBonkimalsInput.test.ts src/features/bonkimals/components/__tests__/GhostToyHUD.test.ts`
Expected: All PASS.

- [ ] **Step 5: Commit Task 2**

```bash
git add src/features/bonkimals/three/StageCamera.ts src/features/bonkimals/components/DesktopKeyHints.tsx src/features/bonkimals/components/GhostToyHUD.tsx src/features/bonkimals/components/BonkimalsMatchOverlays.tsx src/features/bonkimals/components/lobby-settings/LobbyMatchRulesSection.tsx
git commit -m "fix(bonkimals): restore rim camera follow, align key hints with real controls, and allow 0-bot practice"
```

**DoD:** Camera smoothly follows player near arena rim, key-hints 100% truthful, `Bot AI: 0` playable for solo practice.

---

### Task 3: Remove Leftover `GLB | Geo` Dual-Mode Toggle, Fix Transparent `"BONK!"` Sprite & Clear Post-Match Props

**Files:**
- Modify: `platform-web/src/features/bonkimals/pages/BonkimalsLobbyPage.tsx:308-341`
- Modify: `platform-web/src/features/bonkimals/components/room/RoomTopBar.tsx:138-159`
- Modify: `platform-web/src/features/bonkimals/lib/useRenderMode.ts:1-49`
- Modify: `platform-web/src/features/bonkimals/three/VfxSystem.ts:93-122` (add `clearAllParticles(): void`)
- Modify: `platform-web/src/features/bonkimals/three/BonkimalsStage.tsx:450-545`
- Test: `platform-web/src/features/bonkimals/__tests__/bonkimalsHelpers.test.ts`
- Test: `platform-web/src/features/bonkimals/three/__tests__/stageActorAudioVfxParity.test.ts`

**Interfaces:**
- Consumes: `useRenderMode()`, `VfxSystem`, `ArenaRenderer`
- Produces:
  - `normalizeStoredRenderMode(raw: string | null): '3d-glb'` always returning `'3d-glb'`.
  - `VfxSystem.clearAllParticles(): void` hiding & resetting confetti, rings, fluff, dust, and `BONK!` text sprites.
  - Transparent comic `"BONK!"` canvas texture (`clearRect`, `font` set before `strokeText`).

- [ ] **Step 1: Write failing Vitest tests for unified `'3d-glb'` mode & transparent `BONK!` texture**

In `bonkimalsHelpers.test.ts`:
```ts
it('normalizes all legacy render mode values to unified 3d-glb', () => {
  expect(normalizeStoredRenderMode('2.5d')).toBe('3d-glb');
  expect(normalizeStoredRenderMode('3d-geo')).toBe('3d-glb');
  expect(normalizeStoredRenderMode(null)).toBe('3d-glb');
});
```

In `stageActorAudioVfxParity.test.ts`:
```ts
it('renders BONK sprite on transparent canvas with font configured before strokeText', () => {
  const ops: string[] = [];
  const fakeCtx = {
    clearRect: (...args: number[]) => ops.push(`clearRect:${args.join(',')}`),
    fillRect: () => ops.push('fillRect'),
    strokeText: () => ops.push(`strokeText:${fakeCtx.font}`),
    fillText: () => ops.push('fillText'),
    fillStyle: '', strokeStyle: '', lineWidth: 0, font: '', textAlign: '', textBaseline: '', lineJoin: '',
  };
  // spy document.createElement('canvas').getContext -> fakeCtx, construct new VfxSystem(new THREE.Scene())
  expect(ops).not.toContain('fillRect');
  expect(ops.some((o) => o.startsWith('clearRect:0,0,256,128'))).toBe(true);
  expect(ops.some((o) => o.startsWith('strokeText:900 68px'))).toBe(true);
});
```

- [ ] **Step 2: Run Vitest to confirm RED**

Run: `npx vitest run src/features/bonkimals/__tests__/bonkimalsHelpers.test.ts src/features/bonkimals/three/__tests__/stageActorAudioVfxParity.test.ts`
Expected: FAIL (`'3d-geo'` returned instead of `'3d-glb'`; `fillRect` called on `#000000`).

- [ ] **Step 3: Remove `GLB | Geo` switchers, unify `useRenderMode`, fix `BONK!` sprite & lobby cleanup**

1. Delete the `import.meta.env.DEV` `GLB | Geo` switcher blocks from `BonkimalsLobbyPage.tsx:308-341` and `RoomTopBar.tsx:138-159` (and remove unused `LayersIcon` / `ViewInArIcon` imports).
2. `useRenderMode.ts`: simplify `normalizeStoredRenderMode` to always return `'3d-glb'`.
3. `VfxSystem.ts:96-115`: replace `fillRect(0, 0, 256, 128)` with `clearRect(0, 0, 256, 128)`, set `font = '900 68px Inter, sans-serif'`, `textAlign = 'center'`, `textBaseline = 'middle'`, `lineJoin = 'round'`, `strokeStyle = '#0f172a'`, `lineWidth = 12` **before** `strokeText('BONK!', 128, 64)`, then `fillStyle = '#ffd43b'`, `fillText('BONK!', 128, 64)`. Add `clearAllParticles(): void`.
4. `BonkimalsStage.tsx`: track `prevMode`; whenever `prevMode !== activeMode` and `activeMode` becomes `'lobby'` or `'title'`, call `vfx.clearAllParticles()` and clear active match hazards/items so confetti and steamer lids disappear immediately.

- [ ] **Step 4: Run Vitest to verify GREEN**

Run: `npx vitest run src/features/bonkimals/__tests__/bonkimalsHelpers.test.ts src/features/bonkimals/three/__tests__/stageActorAudioVfxParity.test.ts`
Expected: All PASS.

- [ ] **Step 5: Commit Task 3**

```bash
git add src/features/bonkimals/pages/BonkimalsLobbyPage.tsx src/features/bonkimals/components/room/RoomTopBar.tsx src/features/bonkimals/lib/useRenderMode.ts src/features/bonkimals/three/VfxSystem.ts src/features/bonkimals/three/BonkimalsStage.tsx
git commit -m "fix(bonkimals): remove leftover GLB/Geo toggle, fix transparent BONK sprite, and clear lobby props"
```

**DoD:** Zero `GLB | Geo` toggle in dev/prod, `"BONK!"` renders as crisp transparent comic text, returning to lobby clears all match particles/props.

---

### Task 4: Upgrade 3D Animal Visuals, Glossy 3D Eyes, Floppy Corgi Ears, Grounded Feet & Studio Lighting

**Files:**
- Modify: `platform-web/scripts/blender/rig_sdf_plushies.mjs` / `bake_bonkimals_glb.py` (smooth subdivision, crisp separate 3D glossy button eyes + catchlights, clean non-dithered belly/muzzle UV islands, floppy ear tips for `bo.glb`, distinct silhouettes for `bep`/`com`/`miu`/`mochi`)
- Modify: `platform-web/src/features/bonkimals/three/BonkimalsStage.tsx` (ground feet cleanly via rest-pose bounding-box offset; fix turntable disc Z-fighting with `+0.012m` elevation + `polygonOffset`)
- Modify: `platform-web/src/features/bonkimals/three/StagePipeline.ts:124-156` & `PlushieRigVisuals.ts:28-72` (soft procedural `PMREMGenerator` warm pastel bounce environment, `envMapIntensity: 0.22` on fur, `0.9` on glossy eyes/beak/crown)
- Modify: `platform-web/src/features/bonkimals/three/ArenaRenderer.ts` (stylized pastel toy-studio background walls/banners replacing bare grey blocks; ground idle weapons to `floorY`)
- Sync: `npm run assets:check` → `npm run assets:sync` (Cloudflare R2 convention for `.glb` > 1 MB)
- Test: `platform-web/scripts/blender/validate_bonkimals_assets.mjs` + `platform-web/src/features/bonkimals/three/__tests__/wave5ThreePipeline.test.ts`

**Interfaces:**
- Consumes: `bonkimals-3d-pipeline` 28-bone rig contract, `PlushieRigV2`, `StagePipeline`, `ArenaRenderer`
- Produces:
  - `computeGroundedFootOffset(group: THREE.Object3D): number` in `BonkimalsStage.tsx` ensuring feet touch `floorY` / podium `topY` within `±0.02m`.
  - Smooth, glossy-eyed `.glb` models passing `validate_bonkimals_assets.mjs`.

- [ ] **Step 1: Run baseline asset validation & write failing grounding/material unit tests**

Run `node c:\laragon\www\platform-web\scripts\blender\validate_bonkimals_assets.mjs` to log baseline metrics.
In `wave5ThreePipeline.test.ts`, add:
```ts
it('grounds lobby and podium rigs within 0.02m of surface and configures glossy eye roughness <= 0.12', () => {
  // assert EyeButtonGloss / EyeIrisGloss roughness <= 0.12 and envMapIntensity >= 0.5
  // assert computeGroundedFootOffset snaps a mesh with minY = 0.14 down by -0.14
});
```

- [ ] **Step 2: Run Vitest to confirm RED**

Run: `npx vitest run src/features/bonkimals/three/__tests__/wave5ThreePipeline.test.ts`
Expected: FAIL (`computeGroundedFootOffset` not exported; `EyeIrisGloss` `roughness === 0.14`, `envMapIntensity === 0.0`).

- [ ] **Step 3: Upgrade 3D animal geometry/eyes, grounding, studio lighting & arena backdrop**

1. **Blender / GLB Asset Upgrade (core roster `bo`, `miu`, `mochi`, `bep`, `com`, `bong`, `hatde`, `bu`):**
   - Apply smooth subdivision (`Subsurf level 2`) and clean UV islands (no dithered vertex-color stair-stepping on belly oval/muzzle).
   - Add dedicated **3D glossy button-eye hemispheres** (`EyeButtonGloss`) + white specular catchlight spheres (`EyeCatchlight`) — eliminating tiny 2px eyes on `Bếp` and melted eyes on `Bơ`/`Cốm`.
   - Tilt/droop ear tips on `bo.glb` (`Bơ - Corgi`) to match *"Tai cụp nảy tưng tưng"*.
   - Validate all `.glb` with `node scripts/blender/validate_bonkimals_assets.mjs`, check quota via `npm run assets:check`, then sync via `npm run assets:sync`.
2. **Grounding & Turntable Z-Fighting (`BonkimalsStage.tsx`):** export `computeGroundedFootOffset(group)` using rest-pose `Box3().setFromObject(group).min.y` to snap feet cleanly onto turntable and podium tops; raise inner turntable mat by `+0.012m` with `polygonOffset: true`.
3. **Studio Toy Lighting (`StagePipeline.ts` & `PlushieRigVisuals.ts`):** generate lightweight procedural warm-pastel `PMREMGenerator` environment (`envMapIntensity: 0.22` on `MattePlushFur`, `0.9` + `roughness: 0.08` on `EyeButtonGloss`/`EyeIrisGloss`).
4. **Arena Backdrop & Weapon Grounding (`ArenaRenderer.ts`):** replace bare grey background monoliths with pastel rounded studio arches/banners and clamp idle ground weapons cleanly onto `floorY`.

- [ ] **Step 4: Run asset validator and Vitest suite to verify GREEN**

Run:
```powershell
Set-Location c:\laragon\www\platform-web
node scripts/blender/validate_bonkimals_assets.mjs
npx vitest run src/features/bonkimals/three/__tests__/wave5ThreePipeline.test.ts
```
Expected: Validator exits 0; all tests PASS.

- [ ] **Step 5: Commit Task 4**

```bash
git add scripts/blender/ src/features/bonkimals/three/ src/data/assets-manifest.json
git commit -m "feat(bonkimals): upgrade 3D animal visuals, glossy 3D eyes, grounded feet, and toy-studio lighting"
```

**DoD:** Animals look smooth and cute with glossy 3D eyes, accurate Corgi ears, grounded feet with zero turntable Z-fighting, and grounded weapons.

---

### Task 5: Polish Lobby, Room Lobby, In-Match Banner, Pause Modal & Victory Podium UI

**Files:**
- Modify: `platform-web/src/features/bonkimals/pages/BonkimalsLobbyPage.tsx` (fix `"Tên hiển thị"` label overlap; balanced single/clean bottom dock without cramped 2-line wrap)
- Modify: `platform-web/src/features/bonkimals/components/lobby-settings/LobbyCharacterPanel.tsx:72,89` (narrower `md: 256` width so center 3D lineup is unobstructed; remove `noWrap` on `activePlushie.desc` so text never truncates with `"..."`)
- Modify: `platform-web/src/features/bonkimals/components/LobbySettingsPanel.tsx` (remove duplicate `BOT-PARTY` room-code badge from right card; fix `"Bắt đầu trận (Đua 3 👑)"` trailing space)
- Modify: `platform-web/src/features/bonkimals/components/PauseSettingsModal.tsx:62-82` (add `maxHeight: 'calc(100dvh - 48px)'` on `PaperProps.sx` + `overflowY: 'auto'` on `DialogContent` + tighter `spacing={1.25}` so `"Hướng dẫn 45s"` & `"Rời phòng"` stay visible at `1280×800`)
- Modify: `platform-web/src/features/bonkimals/components/BonkimalsMatchOverlays.tsx` & `CountdownOverlay.tsx` (unmount `"BONK! CHIẾN THÔI!"` immediately when `phase !== 'SCRAMBLE' && phase !== 'COUNTDOWN'`)
- Modify: `platform-web/src/features/bonkimals/three/BonkimalsStage.tsx:576,593-615` & `ResultsPodium.tsx` (lift `#1` overhead nameplate Y by `+0.38m` above crown; only render crown on `slot.rank === 1 && winner.crowns > 0`; separate `#1`/`#2` pill from circular avatar with `gap: 0.75` and zero negative margin)
- Test: `platform-web/src/features/bonkimals/components/__tests__/lobbyAndLockerParity.test.tsx`
- Test: `platform-web/src/features/bonkimals/components/__tests__/hudAndPodiumParity.test.tsx`
- Test: `platform-web/src/features/bonkimals/__tests__/pauseSettingsModal.test.tsx`

**Interfaces:**
- Consumes: Existing MUI v5 theme tokens (`src/theme.ts`), `ResultsPodium`, `LobbySettingsPanel`, `PauseSettingsModal`
- Produces: Clean, non-overlapping layouts across all 4 Bonkimals screens at `1280×800` and `320px` mobile.

- [ ] **Step 1: Write failing component tests pinning each live UI defect**

- `lobbyAndLockerParity.test.tsx`: assert Room Lobby start button text is exactly `"Bắt đầu trận (Đua 3 👑)"` (no space before `)`), right settings card does NOT render a duplicate room-code copy button, and active plushie description is not clipped by `noWrap`.
- `hudAndPodiumParity.test.tsx`: assert `BONK! CHIẾN THÔI!` is absent during `RESOLVE`, and runner-up with `crowns: 0` does not receive `'crown'` accessory.
- `pauseSettingsModal.test.tsx`: assert `PaperProps` / dialog container enforces `maxHeight` and scrollable `DialogContent`.

- [ ] **Step 2: Run Vitest to confirm RED**

Run: `npx vitest run src/features/bonkimals/components/__tests__/lobbyAndLockerParity.test.tsx src/features/bonkimals/components/__tests__/hudAndPodiumParity.test.tsx src/features/bonkimals/__tests__/pauseSettingsModal.test.tsx`
Expected: FAIL.

- [ ] **Step 3: Implement all 4-screen UI layout fixes**

Apply the exact targeted edits listed in **Files** across `BonkimalsLobbyPage.tsx`, `LobbyCharacterPanel.tsx`, `LobbySettingsPanel.tsx`, `PauseSettingsModal.tsx`, `BonkimalsMatchOverlays.tsx`, `BonkimalsStage.tsx`, and `ResultsPodium.tsx`.

- [ ] **Step 4: Run Vitest + full frontend CI parity (`npm run verify:ci`)**

Run: `Set-Location c:\laragon\www\platform-web; npm run verify:ci`
Expected: `check:deps`, `typecheck`, `lint`, `vitest`, and `vite build` all PASS with 0 errors.

- [ ] **Step 5: Commit Task 5**

```bash
git add src/features/bonkimals/
git commit -m "fix(bonkimals-ui): polish lobby, room panels, pause modal overflow, banner lifecycle, and victory podium"
```

**DoD:** Zero overlapping labels, zero clipped modal buttons at `1280×800`, unobstructed center 3D lineup, clean podium crown/nameplate/avatar layout.

---

### Task 6: Live Browser E2E Regression Gate (`Playwright` + Full Cross-Repo CI Parity)

**Files:**
- Create: `platform-web/tests/playwright/bonkimals-live-feel.spec.ts`

**Interfaces:**
- Consumes: Vite preview/dev server (`http://localhost:3000/bonkimals`)
- Produces: Automated Playwright E2E spec verifying live 3D movement, zero countdown KO, unified `'3d-glb'` mode, truthful key hints, and clean `1280×800` + `320px` UI.

- [ ] **Step 1: Write Playwright E2E spec `platform-web/tests/playwright/bonkimals-live-feel.spec.ts`**

Assertions:
1. Open `/bonkimals` at `1280×800`: zero console errors; zero `Geo` toggle button visible; `"Tên hiển thị"` input renders cleanly.
2. Click `Chơi Nhanh (Đấu Bot)` → verify no duplicate `BOT-PARTY` badge → click `-` to set `Bot AI: 0` → click `Bắt đầu trận (Đua 3 👑)`.
3. Wait through `3..2..1` countdown (3.5s): assert `"Giãy thoát"` never appears and stamina stays `100`.
4. Hold `W`, `D`, `S`, `A` (`400ms` each) + press `Space`: assert player remains alive (`!eliminated`), `DesktopKeyHints` contains `Giữ LMB` and `C / Ctrl`, and `H` toggles hints.
5. Press `Escape` to open Pause Modal at `1280×800`: assert `"Hướng dẫn 45s"` and `"Rời phòng"` are visible/reachable inside viewport.

- [ ] **Step 2: Run Full Rust CI Parity, Web CI Parity & Playwright Live-Feel E2E**

Run:
```powershell
Set-Location c:\laragon\www\platform-api
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown

Set-Location c:\laragon\www\platform-web
npm run verify:ci
npx playwright test tests/playwright/bonkimals-live-feel.spec.ts
```
Expected: All Rust CI checks, Web CI checks, and Playwright E2E tests PASS.

- [ ] **Step 3: Commit Task 6**

```bash
git add tests/playwright/bonkimals-live-feel.spec.ts
git commit -m "test(bonkimals): add Playwright live-feel E2E regression suite"
```

**DoD:** Full cross-repo CI parity green and Playwright live-feel E2E spec green.
