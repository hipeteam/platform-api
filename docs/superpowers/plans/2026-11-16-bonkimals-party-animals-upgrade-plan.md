# Bonkimals "Party Animals" Upgrade — Plan v8.1 (WBS Edition)

> **Status**: Core Gameplay Loop WBS defined. Phases 1-2, 4, Tier 1 complete. Frontend v2 integration + Core Gameplay implementation pending.
> **Date**: 2026-11-16
> **Scope**: Frontend (platform-web) + Backend (platform-api)

---

## 1. Executive Summary

### 1.1 Vision
Transform Bonkimals from a simple mini-game hub into **"Party Animals"** — a cozy plushie toybox experience with 8 living plushie characters, 12×8 Gummy Tile grid, bump/slap/grab physics, stamina/emotes, 3 game modes with Party Cup tournament rotation, bonkimals.v2 protocol with extended actions, and two-tier network (Tier 1 local/bot + CrossTabChannel + Host-Authoritative Relay; Tier 2 bonkimals.v2 backend).

### 1.2 Current State (as of 2026-11-16)

| Area | Status | Details |
|------|--------|---------|
| **Backend Party Cup Engine** | ✅ Complete | `app/services/bonkimals/party_cup/engine.py` — 3-mode tournament, cumulative scoring, auto-advance, persistence |
| **Backend Room Store** | ✅ Complete | `app/services/bonkimals/rooms.py` — PartyCupEngine integration, reconnection, terminal sync |
| **Backend API Routes** | ✅ Complete | `app/routes/bonkimals.py` — `StartMatchRequestV2.party_cup` flag |
| **Backend Tests** | ✅ 85 passing | Full coverage: room lifecycle, match flow, v2 actions, Party Cup |
| **Frontend Phase 1.1** | ✅ Complete | Simplified Lobby: mode emblems (🎯🥊🍬), removed plushie/color selection |
| **Frontend Phase 1.2** | ✅ Complete | `Plushie360Preview`: `autoSpin=false`, inertia damping (ω×=0.90), back-face details, reset button |
| **Frontend Phase 2** | ✅ Complete | `useRenderMode` (2.5D/3D toggle + localStorage), `plushie3DBuilder` (Three.js rigs + accessories), `Plushie360Preview3D` (manual drag, studio lighting) |
| **Frontend Phase 2 Integration** | ✅ Complete | `BonkimalsRoomPage`: render toggle, mode/map picker (6 maps), plushie/color/accessory customization, skill toggle |
| **Accessory System** | ✅ Complete | 6 accessories (`crown`, `sunglasses`, `headphones`, `sprout`, `ribbon`, `none`) — types, theme, 2.5D sprites, 3D meshes |
| **Maps** | ✅ Complete | 6 maps defined in `types.ts` with metadata per mode (18 context entries) |
| **Physics Engine** | ✅ Complete | `engine/partyPhysicsEngine.ts` — 60Hz fixed-timestep, all 3 modes + Party Cup, stamina, bump/slap/grab/throw/ledge-grab, skills, chaos cards, active mash |
| **Phase 4 Arena Integration** | ✅ Complete | All 3 arenas + `ResultsPodium` accept `plushieIdOverride`, `customColor`, `selectedAccessory` |
| **Tier 1 Network** | ✅ Complete | `CrossTabChannel` (BroadcastChannel), `HostAuthoritativeRelay` (30Hz sim), `bonkimalsLocalClient` (local/bot/multi-tab) |
| **TypeScript/Build/Lint** | ✅ All pass | Zero errors |

### 1.3 Gaps Identified (Core Gameplay Loop)

| Gap | Description | Risk |
|-----|-------------|------|
| **Shader Pipeline** | No custom shaders for plushie materials (subsurface scattering, fuzz, stitching) | Visual quality |
| **Animation System** | Three.js rigs built but no animation mixer/clip integration in render loop | Motion quality |
| **Plushie Skills** | 8 skills defined in physics engine, no frontend visual/audio feedback | Gameplay depth |
| **Map Implementation** | 6 maps defined in types, no runtime map loading/rendering in arenas | Level variety |
| **Chaos Cards** | System exists in physics, no UI/card deck/visuals | Variety/replayability |
| **Active Mash** | Minigame logic in physics, no UI overlay for button-mash recovery | Polish |
| **Ghost Toy (Spectator)** | Not implemented — dead players become ghost toys with limited interaction | Spectator retention |
| **Party Cup Client UI** | Tournament bracket, intermission screens, cumulative scoreboard missing | Tournament UX |
| **Audio System** | No autoplay-safe audio context, no SFX for bump/slap/grab/skill/chaos | Juice/feedback |
| **Accessibility** | Color-blind palettes, reduced-motion prefs, ARIA labels not implemented | Compliance |
| **Frontend v2 Protocol** | `bonkimalsRealtimeClient.ts` still uses v1 WebSocket, no v2 action handlers | Multiplayer |
| **Backend Tier 2** | `/ws/v2` bonkimals.v2 protocol not implemented | Multiplayer |

---

## 2. Work Breakdown Structure (WBS) — Core Gameplay Loop

### 2.1 WBS Coding Scheme
```
HC.<EPIC>.<FEATURE>.<TASK>
```
- **EPIC**: SHADER, ANIM, SKILL, MAP, CHAOS, MASH, GHOST, CUP, AUDIO, A11Y, NET2
- **FEATURE**: Logical subsystem
- **TASK**: Atomic, estimable, testable work unit (1-4 hours)

### 2.2 EPIC: SHADER — Shader Pipeline & Plushie Materials

| Task ID | Task Name | Description | Acceptance Criteria | Est. Hours | Dependencies |
|---------|-----------|-------------|---------------------|------------|--------------|
| HC.SHADER.PIPELINE.01 | Create shader chunk library | `src/features/bonkimals/three/shaders/chunks/` — `fuzz.glsl`, `subsurface.glsl`, `stitching.glsl`, `rim.glsl` | Chunks compile, reusable via `onBeforeCompile` | 2 | — |
| HC.SHADER.PIPELINE.02 | Implement `PlushieMaterial` class | Extends `MeshStandardMaterial`, injects chunks, uniforms: `fuzzDensity`, `subsurfaceStrength`, `stitchScale`, `rimPower` | Material renders plushie look in isolation | 3 | HC.SHADER.PIPELINE.01 |
| HC.SHADER.PIPELINE.03 | Integrate into `plushie3DBuilder.ts` | Replace `MeshStandardMaterial` with `PlushieMaterial` for all body parts | All 8 plushies render with plush material | 2 | HC.SHADER.PIPELINE.02 |
| HC.SHADER.PIPELINE.04 | Add color-blind safe palette uniforms | `uniform vec3 colorBlindPalette[12]`; switch via `renderMode` context | Palette swaps at runtime, no shader recompile | 1 | HC.SHADER.PIPELINE.02 |
| HC.SHADER.PIPELINE.05 | Reduced-motion shader variant | `uniform float reducedMotion`; disable fuzz animation, subsurface pulsation | `prefers-reduced-motion` respected | 1 | HC.SHADER.PIPELINE.02 |
| HC.SHADER.PIPELINE.06 | Write shader unit tests | Jest + `three-render-test` — snapshot renders for each plushie + accessory combo | CI passes, visual regression baseline | 2 | HC.SHADER.PIPELINE.03 |

**EPIC SHADER Total: ~11 hours**

---

### 2.3 EPIC: ANIM — Animation System Integration

| Task ID | Task Name | Description | Acceptance Criteria | Est. Hours | Dependencies |
|---------|-----------|-------------|---------------------|------------|--------------|
| HC.ANIM.MIXER.01 | Add `AnimationMixer` to `Plushie360Preview3D` | Create mixer per plushie, clip actions for `idle`, `walk`, `run`, `jump`, `stunned`, `celebrate`, `bump`, `slap`, `grab` | Mixer updates in render loop, clips play | 2 | HC.SHADER.PIPELINE.03 |
| HC.ANIM.MIXER.02 | Implement animation state machine | `PlushieAnimationController` class: states ↔ transitions, crossfade (0.15s), priority (stun > skill > move > idle) | Smooth transitions, no popped frames | 3 | HC.ANIM.MIXER.01 |
| HC.ANIM.MIXER.03 | Sync animation to physics state | In `partyPhysicsEngine.ts` step callback, emit `animationState` per player; `Plushie360Preview3D` consumes | Animation matches physics (run when moving, stun when hit) | 2 | HC.ANIM.MIXER.02, HC.PHYSICS.INTEGRATION.01 |
| HC.ANIM.MIXER.04 | Accessory animation offsets | Crown bounces on jump, headphones sway on run, sprout grows on celebrate | Accessories animate with body | 1 | HC.ANIM.MIXER.01 |
| HC.ANIM.MIXER.05 | Reduced-motion animation path | `prefers-reduced-motion` → skip crossfade, snap to target state, disable idle breathing | No motion sickness triggers | 1 | HC.ANIM.MIXER.02 |
| HC.ANIM.MIXER.06 | Write animation integration tests | Verify state transitions, crossfade durations, mixer cleanup on unmount | CI passes | 1 | HC.ANIM.MIXER.03 |

**EPIC ANIM Total: ~10 hours**

---

### 2.4 EPIC: SKILL — Plushie-Specific Skills (Frontend Visuals/Audio)

| Task ID | Task Name | Description | Acceptance Criteria | Est. Hours | Dependencies |
|---------|-----------|-------------|---------------------|------------|--------------|
| HC.SKILL.DEF.01 | Define skill data schema | `src/features/bonkimals/types.ts` — `HCPlushieSkill` interface: `id`, `name`, `description`, `cooldown`, `duration`, `vfxKey`, `sfxKey`, `effectFn` | Type-safe, matches physics engine skills | 1 | — |
| HC.SKILL.DEF.02 | Implement 8 skill definitions | Bunny: `QuickHop` (dash), Bear: `HoneyShield` (block), Cat: `Catnap` (stun nearby), Dog: `BarkBoost` (team speed), Fox: `Illusion` (teleport), Panda: `BambooHeal` (AoE heal), Lion: `Roar` (knockback), Raccoon: `TrashPort` (steal item) | All 8 defined with unique VFX/SFX keys | 2 | HC.SKILL.DEF.01 |
| HC.SKILL.VFX.01 | Create VFX particle system | `src/features/bonkimals/three/vfx/ParticleSystem.ts` — reusable emitter, pool, shaders for sparkles, puff, ring, trail | Particle system renders at 60fps, pool reuses objects | 3 | HC.SHADER.PIPELINE.03 |
| HC.SKILL.VFX.02 | Map skills to VFX configs | Each skill → particle config (count, size, color, lifetime, gravity, texture) | Distinct visual identity per skill | 2 | HC.SKILL.VFX.01, HC.SKILL.DEF.02 |
| HC.SKILL.UI.01 | Skill HUD component | `SkillHUD.tsx` — shows skill icon, cooldown ring, keybind (Q), disabled state when stunned/out of stamina | Updates in real-time, accessible (ARIA) | 2 | HC.SKILL.DEF.02 |
| HC.SKILL.UI.02 | Skill activation feedback | Screen shake (reduced-motion safe), camera pulse, skill name popup | Juice without motion sickness | 1 | HC.SKILL.VFX.02 |
| HC.SKILL.INTEGRATION.01 | Wire skill activation in `BonkimalsRoomPage` | On `skill` action from physics/network → trigger VFX, SFX, HUD cooldown | End-to-end skill flow works | 2 | HC.SKILL.UI.01, HC.NET2.PROTOCOL.01 |

**EPIC SKILL Total: ~13 hours**

---

### 2.5 EPIC: MAP — Runtime Map Loading & Rendering

| Task ID | Task Name | Description | Acceptance Criteria | Est. Hours | Dependencies |
|---------|-----------|-------------|---------------------|------------|--------------|
| HC.MAP.DATA.01 | Create map data files | `src/features/bonkimals/maps/*.json` — 6 maps: tile types, spawn points, hazards, conveyors, ledge positions | JSON validates against schema, loads at runtime | 2 | — |
| HC.MAP.DATA.02 | Map schema & loader | `HCMapSchema` (Zod), `loadMap(mapId)` → `HCMapData` with typed tile grid | Type-safe, error handling for missing maps | 1 | HC.MAP.DATA.01 |
| HC.MAP.RENDER.01 | 2.5D map renderer | `MapRenderer2D.tsx` — renders 12×8 grid from `HCMapData`, tile sprites (gummy, cotton, bouncy, velvet, candy, marshmallow), hazard overlays | Matches design mockups, 60fps | 3 | HC.MAP.DATA.02 |
| HC.MAP.RENDER.02 | 3D map renderer | `MapRenderer3D.tsx` — Three.js `InstancedMesh` for tiles, height offsets per tile type, hazard meshes | Parity with 2.5D, performant (1 draw call per tile type) | 4 | HC.MAP.DATA.02, HC.SHADER.PIPELINE.03 |
| HC.MAP.PHYSICS.01 | Physics-map integration | `partyPhysicsEngine.ts` consumes `HCMapData` — tile friction, bounce, conveyor velocity, hazard damage, ledge grab points | Physics respects map geometry | 2 | HC.MAP.DATA.02 |
| HC.MAP.PICKER.01 | Map preview thumbnails | Generate 128×128 renders for each map (offscreen canvas) for mode picker UI | Thumbnails match runtime look | 1 | HC.MAP.RENDER.01 |
| HC.MAP.PICKER.02 | Map picker integration | `BonkimalsRoomPage` loads selected map data, passes to arenas | Map selection works end-to-end | 1 | HC.MAP.RENDER.01 |

**EPIC MAP Total: ~14 hours**

---

### 2.6 EPIC: CHAOS — Chaos Card System

| Task ID | Task Name | Description | Acceptance Criteria | Est. Hours | Dependencies |
|---------|-----------|-------------|---------------------|------------|--------------|
| HC.CHAOS.DEF.01 | Define chaos card data | `HCChaosCard` interface: `id`, `name`, `description`, `rarity`, `duration`, `effectFn`, `vfxKey`, `sfxKey` | 12+ cards defined (gravity flip, speed boost, shrink, giant, reverse controls, sticky floor, etc.) | 2 | — |
| HC.CHAOS.DECK.01 | Deck management | `ChaosDeck` class: shuffle, draw, discard, reshuffle when empty, weighted by rarity | Deterministic with seed, testable | 1 | HC.CHAOS.DEF.01 |
| HC.CHAOS.UI.01 | Chaos card UI | `ChaosCardOverlay.tsx` — shows active card, countdown timer, effect description | Accessible, reduced-motion safe | 2 | HC.CHAOS.DEF.01 |
| HC.CHAOS.VFX.01 | Chaos card VFX | Full-screen post-process (gravity flip → invert Y, shrink → scale, etc.) using Three.js `EffectComposer` | Visuals match card effects | 3 | HC.CHAOS.DEF.01, HC.SHADER.PIPELINE.03 |
| HC.CHAOS.INTEGRATION.01 | Wire into physics engine | `partyPhysicsEngine.ts` calls `ChaosDeck.draw()` on chaos events, applies `effectFn` | Cards trigger at correct intervals | 2 | HC.CHAOS.DECK.01, HC.PHYSICS.INTEGRATION.01 |

**EPIC CHAOS Total: ~10 hours**

---

### 2.7 EPIC: MASH — Active Mash Minigame

| Task ID | Task Name | Description | Acceptance Criteria | Est. Hours | Dependencies |
|---------|-----------|-------------|---------------------|------------|--------------|
| HC.MASH.UI.01 | Mash overlay component | `ActiveMashOverlay.tsx` — large button prompt (Space/Click), progress ring, success/fail flash | Appears on stun, fills in 2s, accessible | 2 | — |
| HC.MASH.LOGIC.01 | Mash input handler | Tracks rapid presses, computes fill rate, emits `mashComplete(success)` | Tunable difficulty, no false positives | 1 | HC.MASH.UI.01 |
| HC.MASH.INTEGRATION.01 | Wire into physics stun state | On `stunned` enter → show overlay; on `mashComplete` → reduce stun duration or cancel | End-to-end stun recovery works | 1 | HC.MASH.LOGIC.01, HC.PHYSICS.INTEGRATION.01 |

**EPIC MASH Total: ~4 hours**

---

### 2.8 EPIC: GHOST — Ghost Toy (Spectator Mode)

| Task ID | Task Name | Description | Acceptance Criteria | Est. Hours | Dependencies |
|---------|-----------|-------------|---------------------|------------|--------------|
| HC.GHOST.DEF.01 | Ghost toy data | `HCGhostToy` interface: `id`, `plushieId`, `color`, `accessory`, `hauntCooldown`, `booPower` | Extends plushie customization | 1 | — |
| HC.GHOST.PHYSICS.01 | Ghost physics behavior | In `partyPhysicsEngine.ts`: no collision with living, can `haunt` (slow nearby), `boo` (stun), `possess` (temp control object) | Distinct from living physics | 2 | HC.PHYSICS.INTEGRATION.01 |
| HC.GHOST.RENDER.01 | Ghost visuals | Semi-transparent plushie material, floating animation, particle trail | Clearly spectator, not confused with living | 2 | HC.SHADER.PIPELINE.03, HC.ANIM.MIXER.01 |
| HC.GHOST.UI.01 | Spectator HUD | Shows ghost toy controls, haunt/boo cooldowns, "Return to Lobby" button | Usable, accessible | 1 | HC.GHOST.PHYSICS.01 |
| HC.GHOST.INTEGRATION.01 | Death → ghost transition | On elimination in Knockout/Candy Rush → spawn ghost toy, preserve customization | Seamless transition | 1 | HC.GHOST.PHYSICS.01 |

**EPIC GHOST Total: ~7 hours**

---

### 2.9 EPIC: CUP — Party Cup Client UI

| Task ID | Task Name | Description | Acceptance Criteria | Est. Hours | Dependencies |
|---------|-----------|-------------|---------------------|------------|--------------|
| HC.CUP.UI.01 | Tournament bracket component | `PartyCupBracket.tsx` — 3-mode flow diagram, current mode highlighted, mode icons | Matches design, responsive | 2 | — |
| HC.CUP.UI.02 | Intermission screen | `PartyCupIntermission.tsx` — 10s countdown, cumulative scores, "Next: Plushie Knockout", ready check | Auto-advances, manual ready | 2 | HC.CUP.UI.01 |
| HC.CUP.UI.03 | Cumulative scoreboard | `PartyCupScoreboard.tsx` — per-player totals, mode breakdown, tie-breaker indicator | Updates live per mode | 2 | HC.CUP.UI.01 |
| HC.CUP.UI.04 | Final results podium | Extend `ResultsPodium` for Party Cup — shows tournament winner, mode MVPs, confetti | Celebration feel | 2 | HC.CUP.UI.03 |
| HC.CUP.INTEGRATION.01 | Wire into `BonkimalsRoomPage` | On `party_cup` match → render bracket/intermission/scoreboard between modes | Full tournament UX | 2 | HC.CUP.UI.01-04, HC.NET2.PROTOCOL.01 |

**EPIC CUP Total: ~10 hours**

---

### 2.10 EPIC: AUDIO — Autoplay-Safe Audio System

| Task ID | Task Name | Description | Acceptance Criteria | Est. Hours | Dependencies |
|---------|-----------|-------------|---------------------|------------|--------------|
| HC.AUDIO.CTX.01 | Audio context manager | `AudioContextManager.ts` — lazy init on first user gesture, `resume()` on interaction, `suspend()` on hidden | No autoplay policy violations | 2 | — |
| HC.AUDIO.SFX.01 | SFX asset pipeline | Place `.ogg`/`.mp3` in `public/sfx/bonkimals/`: bump, slap, grab, throw, skill[8], chaos[12], mash, ghost, ui_click, ui_hover | Assets optimized (<50kb each), licensed | 2 | — |
| HC.AUDIO.SFX.02 | SFX player | `playSFX(key, options?)` — spatial (3D) or UI (2D), volume, pitch variation, pooling | Low latency, no overlapping cutoff | 2 | HC.AUDIO.CTX.01, HC.AUDIO.SFX.01 |
| HC.AUDIO.MUSIC.01 | Adaptive music | 3 tracks (lobby, match, party_cup) + stems (tension, calm) — crossfade on state change | Seamless transitions, reduced-motion = ambient only | 3 | HC.AUDIO.CTX.01 |
| HC.AUDIO.INTEGRATION.01 | Wire SFX to physics events | `partyPhysicsEngine.ts` emits `audioEvent` → `playSFX` in room page | Every bump/slap/grab/skill has sound | 2 | HC.AUDIO.SFX.02, HC.PHYSICS.INTEGRATION.01 |

**EPIC AUDIO Total: ~11 hours**

---

### 2.11 EPIC: A11Y — Accessibility Compliance

| Task ID | Task Name | Description | Acceptance Criteria | Est. Hours | Dependencies |
|---------|-----------|-------------|---------------------|------------|--------------|
| HC.A11Y.COLOR.01 | Color-blind safe palettes | 12 `PLUSHIE_COLORS` → 3 variants (protan, deutan, tritan) using `color-blind` npm (build-time) | WCAG AA contrast, distinct in all 3 types | 2 | — |
| HC.A11Y.COLOR.02 | Palette selector in settings | `ColorBlindModeSelect` — Off/Protan/Deutan/Tritan, persists to localStorage | Applies to plushies, tiles, UI | 1 | HC.A11Y.COLOR.01 |
| HC.A11Y.MOTION.01 | Reduced-motion global context | `useReducedMotion()` hook → `prefers-reduced-motion` media query, disables: fuzz animation, screen shake, crossfade, particle bursts | All motion respects setting | 2 | — |
| HC.A11Y.ARIA.01 | ARIA labels & roles | All interactive elements: `role`, `aria-label`, `aria-describedby`, `aria-live` for score/mash announcements | Passes axe-core audit | 3 | — |
| HC.A11Y.FOCUS.01 | Focus management | Visible focus rings, logical tab order, trap focus in modals (intermission, results) | Keyboard navigable | 1 | HC.A11Y.ARIA.01 |
| HC.A11Y.TEST.01 | Automated a11y tests | Jest + `axe-core` + `jest-axe` in CI for all Bonkimals pages | Zero violations | 1 | HC.A11Y.ARIA.01 |

**EPIC A11Y Total: ~10 hours**

---

### 2.12 EPIC: NET2 — Backend Tier 2 (bonkimals.v2 Protocol)

| Task ID | Task Name | Description | Acceptance Criteria | Est. Hours | Dependencies |
|---------|-----------|-------------|---------------------|------------|--------------|
| HC.NET2.PROTOCOL.01 | Define v2 message schema | `app/schemas/bonkimals_v2.py` — Pydantic models for `ClientActionV2`, `ServerSnapshotV2`, `PartyCupStateV2` | Matches frontend `HCActionType` + new fields | 2 | — |
| HC.NET2.WS.01 | WebSocket v2 endpoint | `app/routes/bonkimals_v2.py` — `/ws/v2/bonkimals/{room_code}` with auth, reconnection, heartbeat | Upgrades from v1, 10Hz server snapshots | 3 | HC.NET2.PROTOCOL.01 |
| HC.NET2.ROOM.01 | v2 room manager | `V2RoomManager` — handles `party_cup` state, delegates to `PartyCupEngine`, broadcasts snapshots | Single source of truth | 3 | HC.NET2.WS.01 |
| HC.NET2.ACTIONS.01 | v2 action handlers | `handle_v2_action()` — routes `skill`, `chaos_card`, `mash`, `grab`, `throw`, `ledge_grab` to engine | All new actions processed | 2 | HC.NET2.ROOM.01 |
| HC.NET2.STATE.01 | 30Hz simulation / 10Hz snapshot | Server runs physics at 30Hz, broadcasts `ServerSnapshotV2` at 10Hz with interpolation data | Deterministic, low bandwidth | 3 | HC.NET2.ROOM.01 |
| HC.NET2.RECONNECT.01 | Reconnection & state sync | On reconnect → send full `ServerSnapshotV2` + missed action log → client reconciles | Seamless reconnection | 2 | HC.NET2.STATE.01 |
| HC.NET2.TEST.01 | Backend v2 integration tests | `pytest` — multi-client room, party cup flow, reconnection, action validation | 90%+ coverage | 2 | HC.NET2.ACTIONS.01 |

**EPIC NET2 Total: ~17 hours**

---

### 2.13 EPIC: NET2-CLIENT — Frontend v2 Protocol Integration

| Task ID | Task Name | Description | Acceptance Criteria | Est. Hours | Dependencies |
|---------|-----------|-------------|---------------------|------------|--------------|
| HC.NET2C.CLIENT.01 | Update `bonkimalsRealtimeClient.ts` | New `BonkimalsV2Client` class — `/ws/v2`, message parser, action sender, snapshot listener | Replaces v1 client for multiplayer | 3 | HC.NET2.PROTOCOL.01 |
| HC.NET2C.ACTIONS.01 | v2 action creators | `createSkillAction()`, `createGrabAction()`, `createThrowAction()`, `createMashAction()`, `createChaosCardAction()` | Type-safe, matches backend schema | 2 | HC.NET2C.CLIENT.01 |
| HC.NET2C.STATE.01 | Client-side prediction + reconciliation | `V2ClientPredictor` — applies inputs locally, corrects on server snapshot | Smooth local feel, no desync | 3 | HC.NET2C.CLIENT.01 |
| HC.NET2C.STAMINA.01 | Stamina UI per player | `StaminaBar.tsx` — shows current/max, regenerates, flashes on low | Updates from `ServerSnapshotV2` | 1 | HC.NET2C.STATE.01 |
| HC.NET2C.TEAMS.01 | Team indicators | Color Rush: team colors (Red/Blue), Knockout: FFA (no teams), Candy Rush: team colors | Updates per mode | 1 | HC.NET2C.STATE.01 |
| HC.NET2C.INTEGRATION.01 | Wire into `BonkimalsRoomPage` | Switch client based on `isMultiplayer` prop, pass v2 actions from physics | Multiplayer works end-to-end | 2 | HC.NET2C.CLIENT.01, HC.NET2C.STATE.01 |

**EPIC NET2-CLIENT Total: ~12 hours**

---

## 3. Summary & Sequencing

### 3.1 Total Estimated Effort
| Epic | Hours |
|------|-------|
| SHADER | 11 |
| ANIM | 10 |
| SKILL | 13 |
| MAP | 14 |
| CHAOS | 10 |
| MASH | 4 |
| GHOST | 7 |
| CUP | 10 |
| AUDIO | 11 |
| A11Y | 10 |
| NET2 (Backend) | 17 |
| NET2-CLIENT (Frontend) | 12 |
| **TOTAL** | **129 hours** |

### 3.2 Recommended Sequencing (Critical Path)
```
1. SHADER.PIPELINE (01-03) → ANIM.MIXER (01-03) → MAP.RENDER (01-02)
                                    ↓
2. SKILL.DEF + VFX + UI (parallel with ANIM)
                                    ↓
3. MAP.DATA + PHYSICS.INTEGRATION → CHAOS + MASH + GHOST (parallel)
                                    ↓
4. CUP.UI + AUDIO + A11Y (parallel)
                                    ↓
5. NET2 (Backend) → NET2-CLIENT (Frontend)
```

### 3.3 Parallelization Opportunities
- **SHADER** and **MAP.DATA** can start simultaneously (no deps)
- **SKILL.VFX** depends on **SHADER.PIPELINE.03** but **SKILL.DEF** can start immediately
- **CHAOS**, **MASH**, **GHOST** all depend on **PHYSICS.INTEGRATION** but are independent of each other
- **CUP**, **AUDIO**, **A11Y** are UI polish — can run in parallel after core gameplay renders
- **NET2** backend and **NET2-CLIENT** frontend can develop against mock schemas in parallel

### 3.4 Milestone Gates
| Milestone | Criteria | Target |
|-----------|----------|--------|
| **M1: Visual Foundation** | SHADER + ANIM + MAP render in 2.5D/3D | Week 1 |
| **M2: Core Gameplay** | SKILL + CHAOS + MASH + GHOST functional in physics | Week 2 |
| **M3: Tournament UX** | CUP UI + AUDIO + A11Y complete | Week 3 |
| **M4: Multiplayer v2** | NET2 backend + NET2-CLIENT integrated, 4-player test | Week 4 |

---

## 4. Risk Register

| Risk | Impact | Likelihood | Mitigation |
|------|--------|------------|------------|
| Three.js shader compilation errors on mobile | High | Medium | Test on Chrome Android/Safari iOS early; fallback to 2.5D |
| Physics desync in v2 multiplayer | High | Medium | Deterministic fixed-timestep, server-authoritative, reconciliation tests |
| Audio autoplay policy blocks SFX | Medium | High | AudioContextManager with gesture unlock, silent fallback |
| Scope creep on chaos cards/skills | Medium | High | Freeze designs at M1, timebox each to 2h max |
| Accessibility audit failures late | Medium | Low | Integrate axe-core in CI from M1 |

---

## 5. Definition of Done (Per Task)

- [ ] TypeScript compiles (`npm run typecheck`)
- [ ] ESLint passes (`npm run lint -- --max-warnings=0`)
- [ ] Unit tests pass (`npm run test -- --passWithNoTests`)
- [ ] Visual regression test passes (where applicable)
- [ ] Accessibility audit passes (axe-core, where applicable)
- [ ] No console errors/warnings in dev tools
- [ ] Works in both 2.5D and 3D render modes
- [ ] Respects `prefers-reduced-motion`
- [ ] Works with color-blind palette overrides
- [ ] Documented in JSDoc/TSDoc for public APIs

---

## 6. Appendix: File Map for New Code

```
platform-web/src/features/bonkimals/
├── three/
│   ├── shaders/
│   │   ├── chunks/
│   │   │   ├── fuzz.glsl
│   │   │   ├── subsurface.glsl
│   │   │   ├── stitching.glsl
│   │   │   └── rim.glsl
│   │   ├── PlushieMaterial.ts
│   │   └── index.ts
│   ├── vfx/
│   │   ├── ParticleSystem.ts
│   │   ├── SkillVFXConfigs.ts
│   │   └── ChaosVFXConfigs.ts
│   ├── maps/
│   │   ├── MapRenderer2D.tsx
│   │   ├── MapRenderer3D.tsx
│   │   └── index.ts
│   ├── animation/
│   │   ├── PlushieAnimationController.ts
│   │   └── index.ts
│   └── audio/
│       ├── AudioContextManager.ts
│       ├── SFXPlayer.ts
│       └── index.ts
├── maps/
│   ├── gummy_plains.json
│   ├── cotton_peaks.json
│   ├── bouncy_arena.json
│   ├── velvet_valley.json
│   ├── sweet_canyon.json
│   └── marshmallow_maze.json
├── components/
│   ├── SkillHUD.tsx
│   ├── ActiveMashOverlay.tsx
│   ├── ChaosCardOverlay.tsx
│   ├── PartyCupBracket.tsx
│   ├── PartyCupIntermission.tsx
│   ├── PartyCupScoreboard.tsx
│   ├── StaminaBar.tsx
│   ├── TeamIndicators.tsx
│   ├── GhostToyHUD.tsx
│   └── ColorBlindModeSelect.tsx
├── engine/
│   ├── physics/
│   │   └── PartyPhysicsEngine.ts (existing)
│   ├── v2/
│   │   ├── BonkimalsV2Client.ts
│   │   ├── V2ClientPredictor.ts
│   │   ├── V2ActionCreators.ts
│   │   └── index.ts
│   └── local/ (existing Tier 1)
├── lib/
│   ├── useReducedMotion.ts
│   ├── useColorBlindPalette.ts
│   └── index.ts
├── types.ts (extended)
├── theme.ts (extended)
└── pages/
    ├── BonkimalsLobbyPage.tsx (existing)
    └── BonkimalsRoomPage.tsx (existing)

platform-api/app/
├── routes/
│   ├── bonkimals.py (existing v1)
│   └── bonkimals_v2.py (new)
├── schemas/
│   └── bonkimals_v2.py (new)
├── services/
│   └── bonkimals/
│       ├── rooms.py (existing)
│       ├── party_cup/
│       │   └── engine.py (existing)
│       └── v2/
│           ├── room_manager.py
│           ├── action_handlers.py
│           ├── snapshot_serializer.py
│           └── index.py
└── tests/
    └── app/services/bonkimals/v2/ (new)
```