# Bonkimals Last-Chance Refactor Plan — Pure Party Animals Core

Date: 2026-11-25
Scope: `platform-api/games/bonkimals/*` + `platform-web/src/features/bonkimals/*`

## 1. Verified Root Causes
1. **Floor & Coordinate Desync (3 conflicting spaces):**
   - `ArenaRenderer.ts` renders a circular cylinder (`radius = 5.6m`) with top surface at `Y = 1.65m`, whereas `partyPhysicsEngine.ts` uses rectangular `[0.5..11.5] x [0.5..7.5]` bounds (corner radius `6.52m > 5.6m`, allowing actors to stand 1m off the platform) and `bm-sim` uses `ColliderBuilder::cuboid(6.0, 0.5, 4.0)` instead of a cylinder.
   - `bm-sim` outputs centered coordinates `[-6..6, y_up, -4..4]`, while `StageActorManager.ts` calls `worldToScene(x - 6, y - 4)` again, shifting online/WASM actors by `(-6, -4)` off the stage and lifting `Y` by `1.65 + y_up * 0.65`.
   - `StageCamera.ts` looks at `Y = 0.8` while the stage deck is at `Y = 1.65`.
2. **Jitter, Twisted Bones & Missing GLB Clips:**
   - `bm-protocol` / `bm-sim` / `maps/anim/manifest.json` use the 28-bone skeleton (`pelvis, spine_01..03, neck, head, clavicle_l...`), whereas `rigPoseMath.ts` still reads the legacy 12-bone order (`pelvis, spine, chest, head...`), mapping `spine_03` onto `head` and `neck` onto `upper_arm_l`.
   - `public/assets/bonkimals/models/bo.glb` currently contains only 1 default action (`Bonkimals_Rig_28Action`) instead of the canonical 30fps clip set, and `validate_bonkimals_assets.mjs` fails on bone[1].
   - `plushieGlbLoader.ts` and `WeaponAttachmentLoader.ts` hardcode `/assets/bonkimals/...` instead of `resolveAssetUrl(...)`, causing 404 fallbacks on Vercel where `public/assets/` is gitignored and served from Cloudflare R2.
   - Double RAF loops + inverted `atan2(pvx, pvy)` vs `atan2(dy, dx)` + procedural `bdy` bounce cause constant foot sliding and jitter.
3. **Gameplay Drift from Party Animals:**
   - Quick Play (`BOT-PARTY`) runs the 3,394-line fake 2D `PartyPhysicsEngine` (with MOBA AoE Ultimates and RPG Chaos Cards) instead of the real Rapier3D Active Ragdoll (`bm-sim` WASM `WasmWorld`).

## 2. Approved Architecture Decisions
- **Single Mode:** Pure **Last Stand Brawler** (First to 3 Crowns) across 4 signature 3D physics arenas (`steaming_dimsum_table`, `cotton_peaks` Ice Breaker, `floating_ducky_tub`, `bouncy_arena`). Delete `Color Rush`, `Gummy Candy Rush`, `Chaos Cards`, and `MOBA Ultimates`.
- **Single Physics Engine:** 100% unified on `bm-sim` (Rapier3D Active Ragdoll) — native Rust on server (`bm-realtime`) and compiled WASM (`WasmWorld`) for instant Quick Play vs Bots (`BOT-PARTY` / `LOCAL-*`). Delete `partyPhysicsEngine.ts` and all legacy 2D arena components.
- **Full 4-Screen Party Animals Redesign:**
  1. **3D Locker Main Menu (`/bonkimals`)**: Spotlight turntable with your active plushie on stage, inline `< / >` species & accessory switcher, clean party CTAs, no fake hardcoded leaderboard.
  2. **3D Party Lineup Room Lobby (`/bonkimals/rooms/:code`)**: Shared 3D stage lineup showing all players & bots standing together (single WebGL context), bottom customization & 4-arena picker.
  3. **Minimalist Match HUD & Grounded Camera**: Stage surface standardized at `Y = 0.0`, camera centered on `Y = 0.0` with dynamic duel zoom, top timer + Crown tracker, compact player-adjacent stamina ring.
  4. **3D Championship Podium**: Real 3D Top-3 plushie podium celebration with crowns and confetti.

## 3. Step-by-Step Execution Tasks
1. **Phase 1 — Subtractive Cleanup**: Remove legacy 2D arenas, `ObliqueArena25D`, `ChaosCardOverlay`, `PartyCupManager`, `partyPhysicsEngine.ts`, `arenaBotAi.ts`, `chaos/*`, `mash/*`, and obsolete mode options.
2. **Phase 2 — Unified Rapier3D & Cylindrical Floor (`Y = 0.0`)**:
   - Update `bm-sim` knockout arenas to cylindrical floor colliders (`radius = 5.6m`, shrinking in Sudden Death), remove random Chaos Card triggers in Last Stand, and expose round-advance/config helpers on `WasmWorld` if needed; rebuild `wasm` + `ts-rs`.
   - Standardize `ArenaRenderer.ts` floor top at `Y = 0.0`, remove `worldToScene` `(-6, -4)` offset, and wire `LocalWasmMatchRunner` into `useRoomMatchLoop.ts`.
3. **Phase 3 — 28-Bone Contract, Baked GLBs, R2 Resolver & Zero-Jitter Locomotion**:
   - Align `rigPoseMath.ts` with the 28-bone `RIG_BONE_NAMES` hierarchy.
   - Rebuild 28-bone `.glb` models with full 30fps canonical clips and `minY = 0.0` grounding; update and pass `validate_bonkimals_assets.mjs`.
   - Route `plushieGlbLoader.ts` & `WeaponAttachmentLoader.ts` through `resolveAssetUrl(...)` and check R2 sync status (`npm run assets:check`).
   - Fix `StageActorManager.ts` yaw/velocity alignment and eliminate double smoothing.
4. **Phase 4 — Party Animals Combat Feel (`bm-sim` + Input)**:
   - Tune wobbly momentum, weighty L/R punches, charged punch, committed physics Dropkick, Headbutt/Roll, physical Grab/Carry/Toss over the ledge, Ledge Hang/Climb, and smart Last Stand bot behavior.
5. **Phase 5 — 4-Screen UI/UX Overhaul**:
   - Refactor `BonkimalsLobbyPage.tsx`, `BonkimalsRoomPage.tsx`, `LobbySettingsPanel.tsx`, `MatchHudOverlay.tsx`, `BonkimalsStage.tsx` (`title` / `lobby` / `match` / `podium`), and `ResultsPodium.tsx`.
6. **Phase 6 — Verification Gates**:
   - Run full Rust CI parity (`fmt`, `clippy -D warnings`, `cargo test --workspace`, `wasm32` check).
   - Run `npm run verify:ci` in `platform-web` and live browser verification across all 4 screens.
