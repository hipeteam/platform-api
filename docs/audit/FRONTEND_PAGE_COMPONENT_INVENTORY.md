# Frontend Page & Component Inventory — DevNexus Frontend

**Repository:** `C:\laragon\www\platform-web`
**Audit date:** 2026-11-13
**Source:** Direct inspection of `src/routes/app-router.tsx`, `src/pages/`, `src/features/*/pages/`, `src/features/*/components/`
**Status:** Complete inventory of all pages and major components

---

## 1. Route-Level Pages (from `src/routes/app-router.tsx`)

| Route | Page Component | Source | Lazy | Auth Guard | Description |
|-------|----------------|--------|------|------------|-------------|
| `/` | `DaylightPage` | `features/daylight` | ✓ | No | Landing page |
| `/daylight` | `DaylightPage` | `features/daylight` | ✓ | No | Daylight landing |
| `/hub` | `ExtensionHubPage` | `pages/ExtensionHubPage.tsx` | ✓ | No | Extension hub |
| `/games` | `GameHubPage` | `features/game-hub` | ✓ | No | Game hub |
| `/games/birdie-bash` | `GameHubPage` | `features/game-hub` | ✓ | No | Birdie Bash game |
| `/games/faction-survival` | `FactionSurvivalPage` | `features/faction-survival/FactionSurvivalPage.tsx` | ✓ | No | Faction Survival game |
| `__prototypes/faction-survival-art` | `ArtPrototypePage` | `features/faction-survival-art-prototype` | ✓ (dev only) | No | Art prototype |
| `__prototypes/faction-survival-map` | `MapBlockoutPage` | `features/faction-survival-map-blockout` | ✓ (dev only) | No | Map blockout prototype |
| `__prototypes/faction-survival-hud` | `HudPrototypePage` | `features/faction-survival-hud-prototype` | ✓ (dev only) | No | HUD prototype |
| `/table-schema` | `TableSchemaPage` | `pages/TableSchemaPage.tsx` | ✓ | No | Table schema viewer |
| `/tablesnap` | `TableSchemaPage` | `pages/TableSchemaPage.tsx` | ✓ | No | Table schema (alias) |
| `/backlog2redmine` | `Backlog2RedminePage` | `pages/Backlog2RedminePage.tsx` | ✓ | No | Backlog2Redmine tool |
| `/anima-arena` | `AnimaArenaPage` | `pages/AnimaArenaPage.tsx` | ✓ | No | Anima Arena (multi-tab) |
| `/anima-arena/combat` | `AnimaArenaPage` | `pages/AnimaArenaPage.tsx` | ✓ | No | Combat tab |
| `/anima-arena/sanctuary` | `AnimaArenaPage` | `pages/AnimaArenaPage.tsx` | ✓ | No | Sanctuary tab |
| `/anima-arena/beasts` | `AnimaArenaPage` | `pages/AnimaArenaPage.tsx` | ✓ | No | Beasts tab |
| `/anima-arena/pvp` | `AnimaArenaPage` | `pages/AnimaArenaPage.tsx` | ✓ | No | PvP tab |
| `/anima-arena/gacha` | `AnimaArenaPage` | `pages/AnimaArenaPage.tsx` | ✓ | No | Gacha tab |
| `/anima-arena/slither` | `AnimaArenaPage` | `pages/AnimaArenaPage.tsx` | ✓ | No | Slither tab |
| `/arena` | `AnimaArenaPage` | `pages/AnimaArenaPage.tsx` | ✓ | No | Arena (alias) |
| `/love-lab` | `ProtectedLoveLabRoute` → `LoveLabDashboard` | `features/love-lab/LoveLabDashboard.tsx` | ✓ | Role ≠ member | Love Lab dashboard |
| `/love-lab/view/:slug` | `PublicExperienceView` | `features/love-lab/PublicExperienceView.tsx` | ✓ | No | Public experience view |
| `/account` | `UserAccountPage` | `pages/UserAccountPage.tsx` | ✓ | No | User account |
| `/admin/login` | `AiHubLoginPage` | `features/ai-hub/AiHubLoginPage.tsx` | ✓ | No | AI Hub admin login |
| `/admin/ai-hub` | `AiHubDashboardPage` | `features/ai-hub/AiHubDashboardPage.tsx` | ✓ | `ProtectedAiHubRoute` | AI Hub dashboard |
| `/admin/ai-hub/users` | `AiHubUsersPage` | `features/ai-hub/AiHubUsersPage.tsx` | ✓ | `ProtectedAiHubRoute` | User management |
| `/admin/ai-hub/providers` | `AiHubProvidersPage` | `features/ai-hub/AiHubProvidersPage.tsx` | ✓ | `ProtectedAiHubRoute` | Providers management |
| `/admin/ai-hub/accounts` | `AiHubAccountsPage` | `features/ai-hub/AiHubAccountsPage.tsx` | ✓ | `ProtectedAiHubRoute` | Accounts management |
| `/admin/ai-hub/usage` | `AiHubUsagePage` | `features/ai-hub/AiHubUsagePage.tsx` | ✓ | `ProtectedAiHubRoute` | Usage analytics |
| `/admin/ai-hub/routing` | `AiHubRoutingPage` | `features/ai-hub/AiHubRoutingPage.tsx` | ✓ | `ProtectedAiHubRoute` | Routing policies |
| `/admin/ai-hub/activity` | `AiHubActivityPage` | `features/ai-hub/AiHubActivityPage.tsx` | ✓ | `ProtectedAiHubRoute` | Activity log |
| `/admin/ai-hub/gateway-keys` | `AiHubGatewayKeysPage` | `features/ai-hub/AiHubGatewayKeysPage.tsx` | ✓ | `ProtectedAiHubRoute` | Gateway keys |
| `/admin/ai-hub/quota-resets` | `PlatformQuotaResetsPage` | `features/ai-hub/PlatformQuotaResetsPage.tsx` | ✓ | `ProtectedAiHubRoute` | Platform quota resets |
| `*` | `NotFoundPage` | `pages/RouteErrorPage.tsx` | — | No | 404 page |
| Error boundary | `RouteErrorPage` | `pages/RouteErrorPage.tsx` | — | No | Error page |

**Total Route-Level Pages: 33 (including prototypes and aliases)**

---

## 2. Page Components Detail

### 2.1 Core Pages (`src/pages/`)
| File | Lines | Key Features | API Calls |
|------|-------|--------------|-----------|
| `AnimaArenaPage.tsx` | 52,658 | Multi-tab (combat, sanctuary, beasts, pvp, gacha, slither), real-time WebSocket | `/api/anima/accounts/*`, `/api/slither/*`, `/api/battle-pets/*` |
| `Backlog2RedminePage.tsx` | 22,271 | Backlog to Redmine migration tool | `/api/versions/*` |
| `ExtensionHubPage.tsx` | 13,711 | Extension marketplace UI | `/api/versions/*` |
| `RouteErrorPage.tsx` | 7,061 | Error boundary, not found | None |
| `TableSchemaPage.tsx` | 66,816 | Database schema viewer | Unknown |
| `UserAccountPage.tsx` | 27,303 | User profile, settings | `/api/auth/*`, `/api/anima/accounts/*` |

### 2.2 AI Hub Pages (`src/features/ai-hub/pages/`)
| File | Lines | Key Features | API Calls |
|------|-------|--------------|-----------|
| `AiHubAdminPages.tsx` | 4,041 | Admin layout wrapper | — |
| `AiHubDashboardPage.tsx` | 5,743 | Dashboard summary cards | `/api/ai-hub/summary` |
| `AiHubGatewayKeysPage.tsx` | 1,677 | Gateway key management | `/api/ai-hub/gateway-keys` |
| `AiHubLoginPage.tsx` | 6,129 | Admin login form | `/api/auth/login` |
| `AiHubUsersPage.tsx` | 27,470 | User CRUD, pagination, roles | `/api/ai-hub/users`, `/api/ai-hub/roles` |
| `PlatformQuotaResetsPage.tsx` | 80,590 | Quota reset management, tables | `/api/ai-hub/platform-quota-resets`, `/api/ai-hub/user-quotas/*` |

### 2.3 AI Hub Components (`src/features/ai-hub/components/`)
| File | Purpose |
|------|---------|
| `AiHubProvidersPage.tsx` | Providers management (from components/) |
| `AiHubAccountsPage.tsx` | Accounts management (from components/) |
| `AiHubUsagePage.tsx` | Usage analytics (from components/) |
| `AiHubRoutingPage.tsx` | Routing policies (from components/) |
| `AiHubActivityPage.tsx` | Activity log (from components/) |

### 2.4 Faction Survival (`src/features/faction-survival/`)
| File | Lines | Type | Purpose |
|------|-------|------|---------|
| `FactionSurvivalPage.tsx` | 98,880 | Page | Main game page, Phaser integration |
| `FactionSurvivalPage.css` | 29,695 | Styles | Game-specific styles |
| `components/` | — | Dir | Game UI components (HUD, lobby, etc.) |
| `game/` | — | Dir | Phaser game scenes, entities |
| `hooks/` | — | Dir | React hooks for game state |
| `services/` | — | Dir | API services, WebSocket |
| `api/` | — | Dir | API client functions |
| `types/` | — | Dir | TypeScript types |

### 2.5 Love Lab (`src/features/love-lab/`)
| File | Lines | Type | Purpose |
|------|-------|------|---------|
| `LoveLabDashboard.tsx` | 7,441 | Page | Admin dashboard for experiences |
| `LoveLabLockScreen.tsx` | 7,975 | Component | Password unlock screen |
| `ConfessionBuilder.tsx` | 11,601 | Component | Experience builder |
| `PublicExperienceView.tsx` | 8,562 | Page | Public recipient view |
| `MysteryGiftStudio.tsx` | 7,441 | Component | Gift creation |
| `ShareExperienceModal.tsx` | 9,995 | Component | Share modal |
| `StoryStudio.tsx` | 8,104 | Component | Story editor |
| `love-lab-auth.test.ts` | 2,308 | Test | Auth tests |

### 2.6 Pet World (`src/features/pet-world/`)
| File | Lines | Type | Purpose |
|------|-------|------|---------|
| `VirtualPetDashboard.tsx` | 7,563 | Page | Main pet dashboard |
| `PetAvatar.tsx` | 18,388 | Component | 3D/2D pet avatar |
| `pet-world.test.ts` | 2,144 | Test | Unit tests |
| `components/` | — | Dir | UI components |
| `utils/` | — | Dir | Utility functions |
| `types/` | — | Dir | TypeScript types |

### 2.7 Anima Arena (`src/features/anima-arena/`)
| File | Lines | Type | Purpose |
|------|-------|------|---------|
| `AnimaArenaPage.tsx` | 52,658 | Page | Main arena page (in src/pages/) |
| `api.ts` | 9,008 | Service | API client for anima/slither |
| `useAnimaRealtime.ts` | 47,694 | Hook | WebSocket real-time hook |
| `guest-auth.ts` | 3,798 | Service | Guest authentication |
| `beast-combat.test.ts` | 23,299 | Test | Combat logic tests |
| `gacha-rates.test.ts` | 4,632 | Test | Gacha rates tests |
| `slither-*.test.ts` | — | Tests | Slither multiplayer tests |
| `components/` | — | Dir | Arena UI components |
| `data/` | — | Dir | Static data |
| `services/` | — | Dir | Business logic |
| `types/` | — | Dir | TypeScript types |

### 2.8 Daylight (`src/features/daylight/`)
| File | Purpose |
|------|---------|
| `DaylightPage` | Landing page (lazy imported) |
| `components/background/` | Background effects |
| `components/utility/` | Utility components |
| `pages/` | Page components |
| `services/` | API services |
| `types/` | TypeScript types |

### 2.9 Game Hub (`src/features/game-hub/`)
| File | Purpose |
|------|---------|
| `GameHubPage` | Game selection hub (lazy imported) |

---

## 3. Shared Components (`src/components/`)

| Component | Purpose |
|-----------|---------|
| `Layout` | Main app layout with navigation, drawer, app bar |
| `auth/` | Authentication-related components |
| `effects/` | Visual effects (particles, animations) |

---

## 4. Services & API Clients

### 4.1 Core API Client (`src/services/api.ts`)
| Function | Backend Endpoint | Purpose |
|----------|------------------|---------|
| `getVersions(product?)` | `GET /api/versions` | List versions |
| `fetchLatest(product?)` | `GET /api/versions/latest` | Get latest version |
| `compareVersion(current, product?)` | `POST /api/versions/compare` | Compare versions |
| `getHealth()` | `GET /api/health` | Health check |
| `refreshAuthSession()` | `POST /api/auth/refresh` | Token refresh |
| `setAccessToken/clearAccessToken/getAccessToken` | — | Token management |
| Axios interceptors | — | Auth header injection, 401 retry |

### 4.2 Feature API Clients
| Service File | Backend Endpoints | Purpose |
|--------------|-------------------|---------|
| `src/services/battlePetsApi.ts` | `/api/battle-pets/*` | Battle Pets API |
| `src/services/loveLabApi.ts` | `/api/love-lab/*` | Love Lab API |
| `src/services/petWorldApi.ts` | `/api/pet-world/*` | Pet World API |
| `src/features/ai-hub/api.ts` | `/api/ai-hub/*` | AI Hub admin API |
| `src/features/anima-arena/services/` | `/api/anima/accounts/*`, `/api/slither/*` | Anima/Slither API |
| `src/features/faction-survival/services/` | `/api/realtime/games/faction-survival/*` | Faction Survival API |

---

## 5. State Management

| Mechanism | Scope | Key Files |
|-----------|-------|-----------|
| TanStack Query | Server state | `src/lib/query-client.ts` |
| React Context | Auth, Theme | `src/lib/auth-context.tsx`, `src/lib/theme-mode-context.tsx` |
| Local State | Component-level | `useState`, `useReducer` in pages |
| URL Search Params | Filter/sort state | React Router `useSearchParams` |

---

## 6. Authentication & Authorization (Frontend)

| Guard | Implementation | Protected Routes |
|-------|----------------|------------------|
| `ProtectedAiHubRoute` | `features/ai-hub/ProtectedAiHubRoute.tsx` | `/admin/ai-hub/*` |
| `ProtectedLoveLabRoute` | Inline in `app-router.tsx:114-120` | `/love-lab` (blocks role=member) |
| `useAuth` hook | `src/lib/auth-context.tsx` | User session state |
| Token refresh | `src/services/api.ts:83-121` | Automatic on 401 |

---

## 7. UI Library & Styling

| Technology | Version | Config |
|------------|---------|--------|
| React | 18 | `package.json` |
| Vite | Latest | `vite.config.ts` |
| MUI (Material UI) | v5 | `src/theme.ts`, `src/styles/` |
| React Router | v6 | `src/routes/app-router.tsx` |
| TanStack Query | v5 | `src/lib/query-client.ts` |
| Axios | v1 | `src/services/api.ts` |
| TypeScript | 5.x | `tsconfig.json` |

---

## 8. Responsive Breakpoints (MUI Default)

| Breakpoint | Range | Usage |
|------------|-------|-------|
| xs | 0-599px | Mobile |
| sm | 600-899px | Tablet portrait |
| md | 900-1199px | Tablet landscape |
| lg | 1200-1535px | Desktop |
| xl | 1536px+ | Large desktop |

---

## 9. Test Infrastructure

| Tool | Config | Test Files |
|------|--------|------------|
| Vitest | `vitest.config.ts` | `src/features/*/*.test.ts`, `src/services/*.test.ts` |
| Playwright | `playwright.config.ts` | `tests/` (E2E) |
| Testing Library | — | Component tests |

### Test Files Inventory
| File | Domain | Type |
|------|--------|------|
| `src/features/ai-hub/api.test.ts` | AI Hub API | Unit |
| `src/features/ai-hub/auth.test.ts` | AI Hub Auth | Unit |
| `src/features/ai-hub/quota-reset.test.ts` | Quota Resets | Unit |
| `src/features/anima-arena/beast-combat.test.ts` | Combat Logic | Unit |
| `src/features/anima-arena/gacha-rates.test.ts` | Gacha Rates | Unit |
| `src/features/anima-arena/guest-auth.test.ts` | Guest Auth | Unit |
| `src/features/anima-arena/slither-multiplayer.test.ts` | Slither MP | Unit |
| `src/features/anima-arena/slither-nickname.test.ts` | Nickname | Unit |
| `src/features/anima-arena/slitherCollision.test.ts` | Collision | Unit |
| `src/features/anima-arena/visual-progression.test.ts` | Visual | Unit |
| `src/features/love-lab/love-lab-auth.test.ts` | Love Lab Auth | Unit |
| `src/features/pet-world/pet-world.test.ts` | Pet World | Unit |
| `tests/` (Playwright) | E2E | E2E |

---

## 11. Page-to-API Mapping Summary

| Page | Primary API Endpoints | Real-time |
|------|----------------------|-----------|
| DaylightPage | None | No |
| ExtensionHubPage | `/api/versions/*` | No |
| GameHubPage | None | No |
| FactionSurvivalPage | `/api/realtime/games/faction-survival/ticket` | WS `/api/realtime/games/faction-survival/ws` |
| TableSchemaPage | Unknown | No |
| Backlog2RedminePage | `/api/versions/*` | No |
| AnimaArenaPage | `/api/anima/accounts/*`, `/api/slither/*`, `/api/battle-pets/*` | WS `/api/slither/ws/*`, WS `/api/battle-pets/ws/pvp/lobby` |
| UserAccountPage | `/api/auth/*`, `/api/anima/accounts/*` | No |
| LoveLabDashboard | `/api/love-lab/*` | No |
| PublicExperienceView | `/api/love-lab/public/{slug}` | No |
| AiHubLoginPage | `/api/auth/login` | No |
| AiHubDashboardPage | `/api/ai-hub/summary` | No |
| AiHubUsersPage | `/api/ai-hub/users`, `/api/ai-hub/roles` | No |
| AiHubProvidersPage | `/api/ai-hub/providers` | No |
| AiHubAccountsPage | `/api/ai-hub/accounts` | No |
| AiHubUsagePage | `/api/ai-hub/usage` | No |
| AiHubRoutingPage | `/api/ai-hub/routing` | No |
| AiHubActivityPage | `/api/ai-hub/activity` | No |
| AiHubGatewayKeysPage | `/api/ai-hub/gateway-keys` | No |
| PlatformQuotaResetsPage | `/api/ai-hub/platform-quota-resets`, `/api/ai-hub/user-quotas/*` | No |

---

## 12. Known Issues & Gaps

| # | Issue | Severity | Location |
|---|-------|----------|----------|
| 1 | No auth guard on `/account` page | Medium | `app-router.tsx:164` |
| 2 | `TableSchemaPage` API calls unknown | High | `pages/TableSchemaPage.tsx` |
| 3 | Pet World uses hardcoded `default_caretaker` | High | `petWorldApi.ts`, backend `pet_world.py` |
| 4 | Battle Pets uses `guest_id` query param (no auth) | High | `battlePetsApi.ts`, backend `battle_pets.py` |
| 5 | Love Lab default password "1997" in backend | Medium | Backend `love_lab.py` |
| 6 | AI Hub identity fail-closed (503) until OIDC configured | High | Backend `ai_hub/security.py` |
| 7 | Prototype routes only in dev mode | Low | `app-router.tsx:28-42` |
| 8 | No standardized error boundary for API failures | Medium | `api.ts` error handling |

---

## 13. Inventory Completeness

| Category | Count | Documented |
|----------|-------|------------|
| Route-Level Pages | 33 | 33 |
| Feature Pages (ai-hub) | 6 | 6 |
| Feature Pages (love-lab) | 2 | 2 |
| Feature Pages (pet-world) | 1 | 1 |
| Feature Pages (anima-arena) | 1 (multi-tab) | 1 |
| Feature Pages (daylight) | 1 | 1 |
| Feature Pages (game-hub) | 1 | 1 |
| Feature Pages (faction-survival) | 1 | 1 |
| Shared Components | 3 dirs | 3 |
| API Client Modules | 7 | 7 |
| Test Files | 15+ | 15+ |

---

## 14. Next Actions

- [ ] Map each page component to specific API calls (FEATURE_TRACEABILITY_MATRIX)
- [ ] Audit each page for rendering, navigation, UI/UX functionality
- [ ] Test responsive behavior at all breakpoints
- [ ] Verify authentication guards work correctly
- [ ] Run E2E tests for critical user workflows
- [ ] Document component props and state management