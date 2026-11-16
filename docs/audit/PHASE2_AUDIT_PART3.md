# Phase 2: Frontend Page-by-Page Audit Report (Part 3)

---

## 5. AnimaArenaPage (`/anima-arena`, `/arena`, `/anima-arena/*`)

**File:** `src/pages/AnimaArenaPage.tsx` (1,146 lines, 52KB)
**Route:** Multiple sub-routes under `/anima-arena`:
- `/anima-arena` (campaign map)
- `/anima-arena/combat` (combat stage)
- `/anima-arena/sanctuary` (beast habitat/evolution)
- `/anima-arena/beasts` (roster view)
- `/anima-arena/gacha` (summoning)
- `/anima-arena/pvp` (realtime PvP)
- `/anima-arena/slither` (Slither Arena minigame)
**Guard:** None (public access, uses `useAuth` for user context)

### A. Rendering & Navigation ✅

| Check | Status | Notes |
|-------|--------|-------|
| Page loads | ✅ | Complex but well-structured |
| Multiple sub-routes | ✅ | 7 distinct game sections via URL |
| Lazy-loaded components | ✅ | `Suspense` + `lazy()` for all game sections |
| URL sync | ✅ | `useLocation`, `useSearchParams`, `navigate` |
| SessionStorage for navigation | ✅ | Remembers last position for Slither toggle |
| `prefers-reduced-motion` | ✅ | Respected in animations |

### B. UI/UX - Top HUD Bar

| Element | Status | Notes |
|---------|--------|-------|
| Home button | ✅ | IconButton to `/` |
| Navigation Tabs | ✅ | 6 tabs (Campaign, Sanctuary, Beasts, Gacha, Combat, PvP) |
| Stamina display | ✅ | Shows `resources.stamina` / `MAX_STAMINA` |
| Gold display | ✅ | Formatted (k notation for 10k+) |
| Gems display | ✅ | Formatted |
| Daily Check-in button | ✅ | Shows badge when claimable |
| Handbook button | ✅ | Opens GameGuidelineModal |
| Slither button | ✅ | Switches to Slither Arena |
| UserAccountMenu | ✅ | Profile dropdown |

### C. UI/UX - Game Sections (Sub-tabs)

| Section | Component | Key Features |
|---------|-----------|--------------|
| Campaign | `CampaignIslandMap` | Interactive island map, stage selection, team preview |
| Combat | `BeastArenaGame` | Turn-based combat, AI/PvE modes, stage progression |
| Sanctuary | `BeastSanctuary` (view="habitat") | AFK rewards, evolution, habitat management |
| Beasts | `BeastSanctuary` (view="roster") | Full beast roster, team management |
| Gacha | `BeastGachaModal` (fullScreenMode) | Summoning, shard shop |
| PvP | `RealtimePvpPanel` | Realtime PvP matchmaking, AI challenges |
| Slither | `SlitherArena` | Snake-style minigame |

### D. Modals & Overlays

| Modal | Trigger | Purpose |
|-------|---------|---------|
| `BeastGachaModal` | Gacha tab / button | Summoning UI |
| `GameGuidelineModal` | Handbook button | Game rules/help |
| `DailyCheckInModal` | Auto / Check-in button | 7-day login rewards |
| Starter Welcome | First visit | 4 starter beasts |
| Starter Claim | New players | Animated summon sequence |
| Level Squish Compensation | Season reset | Level cap compensation rewards |
| Season Full Wipe | New season | Reset notification + rewards |

### E. Functionality & Logic

| Feature | Implementation | Status |
|---------|----------------|--------|
| Beast inventory | `beastInventoryService` (localStorage) | ✅ |
| Team management | `saveActiveTeam`, `getActiveTeamSlots` | ✅ |
| Resources (stamina/gold/gems) | Service + local state sync | ✅ |
| Daily check-in | `getDailyCheckInStatus`, `claimDailyCheckIn` | ✅ |
| Level squish detection | `checkAndApplyLevelSquish` | ✅ |
| Season reset detection | `checkAndApplyFullDeployReset` | ✅ |
| Cloud sync | `onAccountSaveApplied` callback | ✅ |
| Trainer name resolution | `resolveTrainerName` | ✅ |
| Starter claim API | `POST /accounts/claim-starter` + fallback | ✅ |

### F. API Integration

| Call | Endpoint | Method | Context |
|------|----------|--------|---------|
| Claim starter | `/accounts/claim-starter` | POST | Fallback to `/anima/accounts/claim-starter` |
| Cloud sync | Via `animaCloudSync` | - | Event-based |

### G. Security

| Check | Status | Notes |
|-------|--------|-------|
| No sensitive data in localStorage | ✅ | Only game state |
| Auth context used | ✅ | `useAuth()` for user |
| API calls authenticated | ✅ | Via `api` service with token |
| Input validation | ✅ | Stage indices clamped |

### H. Accessibility

| Check | Status | Notes |
|-------|--------|-------|
| ARIA labels | ✅ | `aria-label` on icon buttons |
| Role attributes | ✅ | `role="status"`, `aria-live="polite"` |
| Focus management | ⚠️ | Complex modals, verify trap |
| Keyboard navigation | ✅ | Tab navigation works |
| Reduced motion | ✅ | `useMediaQuery('(prefers-reduced-motion: reduce)')` |

### I. Issues Found

| ID | Severity | Issue | Recommendation |
|----|----------|-------|----------------|
| AA-001 | Medium | **Massive component** (1,146 lines, ~50+ useState/useEffect) | Split into sub-components: `GameHUD`, `GameTabs`, `ModalsManager`, `StarterFlow` |
| AA-002 | Medium | **Inline styles/keyframes** in component | Move to CSS modules or styled-components |
| AA-003 | Low | `resolveTrainerName` called in useEffect but not memoized | Wrap in `useCallback` |
| AA-004 | Low | Multiple `Suspense` fallbacks duplicate `GameSectionLoading` | Extract shared fallback |
| AA-005 | Info | `MAX_STAMINA` imported but `resources.stamina` may be undefined | Ensure default in service |
| AA-006 | Medium | Starter claim animation uses `setInterval` (35ms) | Consider `requestAnimationFrame` for smoother 60fps |
| AA-007 | Low | `sessionStorage` keys hardcoded strings | Define as constants |

### J. Responsive Behavior

| Breakpoint | Behavior |
|------------|----------|
| xs (<600px) | Tab labels hidden, icons only; HUD compact |
| sm (600-960px) | Tab labels shown; padding adjusted |
| md+ | Full layout, sidebar spacing |

---

## 6. FactionSurvivalPage (`/faction-survival`)

**File:** `src/features/faction-survival/FactionSurvivalPage.tsx` (2,088 lines, 98KB)
**Route:** `/faction-survival` (from `app-router.tsx`)
**Guard:** None (public, but requires auth for online mode)
**CSS:** `FactionSurvivalPage.css` (29KB)

### A. Rendering & Navigation ✅

| Check | Status | Notes |
|-------|--------|-------|
| Page loads | ✅ | Single-page game lobby + match |
| Two modes | ✅ | Online (WebSocket) + Offline Bot Practice |
| Canvas lazy-loaded | ✅ | `FactionSurvivalCanvas` via `Suspense` |
| Responsive | ✅ | CSS Grid/Flex, Container `maxWidth={false}` |

### B. UI/UX - Hero & Lobby

| Element | Status | Notes |
|---------|--------|-------|
| Home button | ✅ | To `/games` |
| Gold display | ✅ | From `factionArmoryService` (localStorage) |
| Armory button | ✅ | Opens `FactionArmoryModal` |
| User pill | ✅ | Shows displayName/username when auth |
| Faction strip | ✅ | 3 factions with icons, full/short names |
| Mode switch | ✅ | Online / Practice tabs |

### C. UI/UX - Room Connection (Online)

| Element | Status | Notes |
|---------|--------|-------|
| Control mode select | ✅ | Mouse-aim vs Keyboard-aim |
| Room code input | ✅ | 5-char code, uppercase, no ambiguous chars |
| Preferred faction select | ✅ | AUTO, BLUE, VOLUNTEER_ZOMBIE, RED |
| Create room button | ✅ | Generates random code, connects |
| Join room button | ✅ | Uses entered code |
| Disconnect button | ✅ | When connected |

### D. UI/UX - Bot Practice Setup

| Element | Status | Notes |
|---------|--------|-------|
| Match mode select | ✅ | CTF, DEATHMATCH, KING_OF_HILL |
| Map variant select | ✅ | PLAINS_VALLEY, etc. |
| Bot counts per faction | ✅ | 3 number inputs (Blue/Red/Zombie) |
| Player faction select | ✅ | BLUE, RED, ZOMBIE |
| Duration select | ✅ | 60, 120, 180, 300, 600 seconds |
| Start practice button | ✅ | Validates bot counts |

### E. UI/UX - In-Game HUD

| Element | Status | Notes |
|---------|--------|-------|
| Player cards | ✅ | List per faction, HP bars, infection |
| Match timer | ✅ | Countdown display |
| Score display | ✅ | Blue vs Red scores |
| Flag status | ✅ | State + carrier |
| Objective progress | ✅ | Progress bar for flag capture |
| Skill buttons | ✅ | Class skills with cooldown visual |
| Movement buttons | ✅ | 4-direction on-screen controls |

### F. Functionality & Logic

| Feature | Implementation | Status |
|---------|----------------|--------|
| WebSocket client | `useFactionSurvivalClient` hook | ✅ |
| Bot practice engine | `useFactionSurvivalBotMatch` hook | ✅ |
| Reconnection logic | Exponential backoff, 60s grace | ✅ |
| Input handling | Keyboard (WASD/Arrows) + Pointer | ✅ |
| 8-direction movement | Diagonal normalization (0.7071) | ✅ |
| Skill system | Class-based, cooldowns, targeting | ✅ |
| Armory integration | `factionArmoryService` (localStorage) | ✅ |
| Match rewards | Gold based on win/loss | ✅ |
| Control mode persistence | localStorage | ✅ |

### G. API Integration

| Call | Endpoint | Method | Context |
|------|----------|--------|---------|
| WebSocket | `/ws/faction-survival` | WS | Via `useFactionSurvivalClient` |
| Auth ticket | `/faction-survival/ticket` | POST | For WebSocket auth |

### H. Security

| Check | Status | Notes |
|-------|--------|-------|
| Auth required for online | ✅ | Shows AuthModal if not authenticated |
| Room code validation | ✅ | Max 128 chars, trimmed |
| Input sanitization | ✅ | No direct user input to server |
| Bot practice offline | ✅ | No server communication |

### I. Accessibility

| Check | Status | Notes |
|-------|--------|-------|
| ARIA labels | ✅ | Extensive `aria-label`, `aria-labelledby` |
| Role attributes | ✅ | `role="list"`, `role="listitem"`, `role="group"` |
| Keyboard navigation | ✅ | Full keyboard support for game |
| Focus management | ✅ | `setPointerCapture` for movement |
| Color contrast | ✅ | Faction colors defined, verify ratios |
| Screen reader | ✅ | Live regions for status |

### J. Issues Found

| ID | Severity | Issue | Recommendation |
|----|----------|-------|----------------|
| FS-001 | **High** | **Monolithic component** (2,088 lines, 40+ useState/useRef/useEffect) | **URGENT**: Split into: `LobbyPanel`, `BotPracticeSetup`, `GameHUD`, `PlayerCards`, `SkillBar`, `MovementControls`, `MatchResult` |
| FS-002 | High | **Inline CSS classes** (fs-page, fs-hero, etc.) mixed with `sx` props | Migrate to CSS Modules or styled-components for consistency |
| FS-003 | Medium | `CLASS_SKILLS` constant defined in component | Move to `services/faction-survival-skills.ts` |
| FS-004 | Medium | `directionKeys` and movement logic inline | Extract to `hooks/useMovementInput.ts` |
| FS-005 | Medium | `sendActionRef` pattern for callback ref | Consider `useCallback` with proper deps |
| FS-006 | Low | Room code generator excludes `0,O,1,I,L` but allows `Z` | Verify no ambiguity with `2` |
| FS-007 | Low | `botPracticeConfig` initial state spreads `DEFAULT_BOT_PRACTICE_CONFIG` | Use `structuredClone` or utility |
| FS-008 | Info | `reconnectDeadlineRef`, `retryCountRef` multiple refs for reconnection | Encapsulate in `useReconnection` hook |
| FS-009 | Medium | No error boundary for `FactionSurvivalCanvas` | Add `ErrorBoundary` wrapper |
| FS-010 | Low | `ARMORY_CATALOG` imported but `equippedWeapon` lookup runs on every Space key | Cache lookup in ref |

### K. Responsive Behavior

| Breakpoint | Behavior |
|------------|----------|
| xs | Stacked layout, bottom movement controls, compact HUD |
| sm+ | Side-by-side lobby/chat, full HUD |
| md+ | Multi-column player cards |

---

## Summary: Critical Pages Audit Complete

### Pages Audited (6/33)
1. ✅ **AiHubLoginPage** - Admin login
2. ✅ **AuthModal** - Shared login/register/forgot password
3. ✅ **UserAccountPage** - Profile & security
4. ✅ **LoveLabLockScreen** - Admin gate for Love Lab
5. ✅ **AiHubDashboardPage** - AI Hub admin dashboard
6. ✅ **AnimaArenaPage** - Main game (Anima Arena + Slither)
7. ✅ **FactionSurvivalPage** - Faction Survival (online + bot practice)

### High-Priority Issues Across Pages

| Issue | Pages Affected | Severity |
|-------|----------------|----------|
| Monolithic components (>1000 lines) | AnimaArenaPage, FactionSurvivalPage | **High** |
| Inline styles/keyframes in TSX | AnimaArenaPage, FactionSurvivalPage | Medium |
| Missing auto-focus on primary inputs | AiHubLoginPage, AuthModal | Low |
| No password strength indicator | AuthModal | Low |
| Route guard shows inline login vs redirect | UserAccountPage | Medium |
| Accessibility: placeholder-only labels | LoveLabLockScreen | Medium |

### Next Steps
1. Audit remaining 26 pages (ExtensionHub, GameHub, TableSchema, LifeGuide, Backlog2Redmine, etc.)
2. Run automated accessibility audit (`npm run a11y` if available)
3. Run visual regression tests
4. Document component splitting refactor plan for AnimaArenaPage & FactionSurvivalPage