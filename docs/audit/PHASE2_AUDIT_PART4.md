# Phase 2: Frontend Page-by-Page Audit Report (Part 4)

---

## 7. ExtensionHubPage (`/extensions`)

**File:** `src/pages/ExtensionHubPage.tsx` (329 lines)
**Route:** `/extensions` (from `app-router.tsx`)
**Guard:** None (public)

### A. Rendering & Navigation ✅

| Check | Status | Notes |
|-------|--------|-------|
| Page loads | ✅ | Simple, clean layout |
| Responsive grid | ✅ | `xs=12 md=6` - 2 columns on desktop |
| No complex state | ✅ | Only fetches version data |

### B. UI/UX - Product Cards

| Element | Status | Notes |
|---------|--------|-------|
| Header | ✅ | Gradient title, descriptive subtitle |
| TableSnap card | ✅ | Version from query, status "Live" |
| Backlog2Redmine card | ✅ | Version from query, status "Stable" |
| Version chip | ✅ | Shows `v{version_number} • Status` |
| Category chip | ✅ | "Chrome Extension & Studio" / "Chrome Extension" |
| Description | ✅ | Localized (VI/EN) |
| Action buttons | ✅ | 3 buttons per card |

### C. Action Buttons per Card

| Button | TableSnap | Backlog2Redmine |
|--------|-----------|-----------------|
| Manage Releases | `/table-schema` | `/backlog2redmine` |
| Chrome Store | External link | External link |
| Test Scenarios | `/table-schema#test-cases` | N/A |

### D. API Integration

| Call | Endpoint | Method | Query Key |
|------|----------|--------|-----------|
| TableSnap latest | `/versions/latest/table-schema` | GET | `['versions', 'latest', 'table-schema']` |
| Backlog2Redmine latest | `/versions/latest/backlog2redmine` | GET | `['versions', 'latest', 'backlog2redmine']` |

### E. Issues Found

| ID | Severity | Issue | Recommendation |
|----|----------|-------|----------------|
| EXT-001 | Low | Version queries don't show loading/error states | Add `isLoading`/`isError` handling |
| EXT-002 | Low | Fallback versions hardcoded ('1.0.1', '1.8.26') | Move to constants |
| EXT-003 | Info | `extensionCatalog` only has TableSnap, B2R hardcoded | Consider unified catalog |

---

## 8. GameHubPage (`/games`, `/games/birdie-bash`, `/birdie-bash`)

**File:** `src/features/game-hub/GameHubPage.tsx` (358 lines)
**Route:** `/games` (main), `/games/birdie-bash` (dedicated view)
**Guard:** None (public)

### A. Rendering & Navigation ✅

| Check | Status | Notes |
|-------|--------|-------|
| Two view modes | ✅ | Dedicated Birdie Bash view + catalog view |
| Route detection | ✅ | `useLocation()` checks pathname |
| Back button | ✅ | In dedicated view, links to `/games` |

### B. UI/UX - Catalog View

| Element | Status | Notes |
|---------|--------|-------|
| Header | ✅ | Gradient title, descriptive subtitle |
| Game cards grid | ✅ | `xs=12 sm=6 lg=4` responsive |
| Game icon | ✅ | Different icons per game type |
| Status chip | ✅ | Available (success), Prototype (warning), Planned (default) |
| Birdie Bash special chip | ✅ | "New Tab" indicator |
| Action button | ✅ | Varies by availability |

### C. Game Catalog Data (from `game-catalog.ts`)

| Game | ID | Availability | Href |
|------|-----|--------------|------|
| Anima Arena | `anima-arena` | Available | `/anima-arena` |
| Birdie Bash | `birdie-bash` | Available | External (birdiebash.pro.vn) |
| Faction Survival | `faction-survival` | Prototype | `/faction-survival` |
| Pet World | `pet-world` | Planned | N/A |
| Daylight | `daylight` | Planned | N/A |

### D. UI/UX - Dedicated Birdie Bash View

| Element | Status | Notes |
|---------|--------|-------|
| Back button | ✅ | To `/games` |
| Game icon | ✅ | Tennis icon, branded colors |
| Description | ✅ | Localized |
| Play button | ✅ | External link to birdiebash.pro.vn |

### E. Issues Found

| ID | Severity | Issue | Recommendation |
|----|----------|-------|----------------|
| GH-001 | Low | `gameCatalog` imported but `href` for Birdie Bash not used in catalog | Verify external link handling |
| GH-002 | Low | No loading state for catalog (static data) | Not needed |
| GH-003 | Info | Faction Survival marked "Prototype" but has full page | Consider updating status |

---

## 9. TableSchemaPage (`/table-schema`, `/table-schema#test-cases`, `/table-schema#releases`, `/table-schema#store-kit`)

**File:** `src/pages/TableSchemaPage.tsx` (1,224 lines)
**Route:** `/table-schema` with hash-based tabs
**Guard:** None (public)

### A. Rendering & Navigation ✅

| Check | Status | Notes |
|-------|--------|-------|
| Page loads | ✅ | Complex but functional |
| 4 tabs | ✅ | All, Extension, Studio, Store |
| Hash-based routing | ✅ | `useLocation().hash` for initial tab |
| Scroll margins | ✅ | `scrollMarginTop: 20` for anchor links |

### B. UI/UX - Tabs

| Tab | Key | Icon | Content |
|-----|-----|------|---------|
| All | `all` | AllIcon | All sections |
| Extension | `extension` | ExtensionIcon | Releases + Install guide |
| Studio | `studio` | TableChartIcon | Test scenarios playground |
| Store | `store` | StorefrontIcon | Chrome Web Store kit |

### C. UI/UX - Releases Section (Extension/All tabs)

| Element | Status | Notes |
|---------|--------|-------|
| Skeleton loading | ✅ | 2 cards during fetch |
| Error state | ✅ | Alert with retry button |
| Latest release card | ✅ | Version, description, changelog groups |
| Version compare | ✅ | Input field + compare query |
| History accordion | ✅ | Searchable, expandable |

### D. UI/UX - Install Guide (Extension/All tabs)

| Step | Title | Action |
|------|-------|--------|
| 1 | Download Release ZIP | Button to download_url |
| 2 | Enable Developer Mode | Instructions for `chrome://extensions` |
| 3 | Load Unpacked | Select unzipped folder |

### E. UI/UX - Test Playground (Studio/All tabs)

| Scenario | ID | Features Tested |
|----------|-----|-----------------|
| Everyday table | `everyday` | Leading-zero IDs |
| Grouped headers | `grouped` | rowspan/colspan |
| Renamed fields | `aliases` | Output mapping |
| Data quality | `quality` | Invalid values, CSV safety |
| Accessible grid | `aria` | ARIA role=grid |
| Capture limit | `limit` | 5,001 rows rejection |

### F. UI/UX - Store Kit (Store/All tabs)

| Element | Status | Notes |
|---------|--------|-------|
| Screenshots | ✅ | Placeholder |
| Assets | ✅ | Icon, banner, screenshots |

### G. Functionality & Logic

| Feature | Implementation | Status |
|---------|----------------|--------|
| Version fetching | `useQuery` + `getVersions('table-schema')` | ✅ |
| Version compare | `useQuery` + `compareVersion()` | ✅ |
| LocalStorage version | `tableSchemaVersion` / `tablesnapVersion` | ✅ |
| Checklist persistence | `sessionStorage` (`tablesnap-checked`) | ✅ |
| Large table generation | `setLargeTableReady` → 5,001 rows | ✅ |
| Accessible grid | Custom `AccessibleGrid` component | ✅ |
| Keyboard navigation | Arrow keys, Home/End, Ctrl+Home/End | ✅ |

### H. API Integration

| Call | Endpoint | Method | Query Key |
|------|----------|--------|-----------|
| Versions | `/versions/table-schema` | GET | `['versions', 'table-schema']` |
| Compare | `/versions/compare?current=X&product=table-schema` | GET | `['compare-version', 'table-schema', currentVersion]` |

### I. Issues Found

| ID | Severity | Issue | Recommendation |
|----|----------|-------|----------------|
| TS-001 | **High** | **Monolithic component** (1,224 lines, 15+ useState/useEffect) | Split into: `VersionReleases`, `VersionCompare`, `VersionHistory`, `InstallGuide`, `TestPlayground`, `StoreKit` |
| TS-002 | Medium | `scenarios` array defined in component | Move to `data/test-scenarios.ts` |
| TS-003 | Medium | `getCategoryMeta`, `formatReleaseDate` defined in component | Move to `utils/release-utils.ts` |
| TS-004 | Low | `AccessibleGrid` component inline | Extract to `components/AccessibleGrid.tsx` |
| TS-005 | Low | Duplicate localStorage keys (`tablesnap-checked`, `table-schema-checked`) | Unify key |
| TS-006 | Info | `latestVersion?.download_url` used without optional chaining in some places | Add `?.` consistently |
| TS-007 | Medium | Search filters `filteredHistory` but not latest | Consider including latest |

---


**Guard:** None (public)

### A. Rendering & Navigation ✅

| Check | Status | Notes |
|-------|--------|-------|
| Page loads | ✅ | Simple iframe wrapper |
| Theme sync | ✅ | `postMessage` to iframe on theme change |
| Responsive height | ✅ | `calc(100vh - header)` |

### B. UI/UX

| Element | Status | Notes |
|---------|--------|-------|
| Header | ✅ | Title, subtitle, fullscreen button |
| Iframe container | ✅ | Rounded, bordered, shadowed |

### C. Functionality & Logic

| Feature | Implementation | Status |
|---------|----------------|--------|
| Theme sync | `postMessage` type `DEVNEXUS_THEME_CHANGE` | ✅ |
| Iframe ready listener | Listens for `LIFE_GUIDE_READY` | ✅ |
| Cleanup | Removes event listeners on unmount | ✅ |

### D. Issues Found

| ID | Severity | Issue | Recommendation |
|----|----------|-------|----------------|
| LG-001 | Medium | `postMessage` target `'*'` (any origin) | Restrict to same origin if possible |
| LG-002 | Low | No loading/error state for iframe | Add `onLoad`/`onError` handlers |
| LG-003 | Low | No CSP or sandbox on iframe | Consider `sandbox` attribute |
| LG-004 | Info | Height calculation uses magic numbers (160px, 105px) | Use CSS custom properties |

---

## 11. Backlog2RedminePage (`/backlog2redmine`)

**File:** `src/pages/Backlog2RedminePage.tsx` (430 lines)
**Route:** `/backlog2redmine`
**Guard:** None (public)

### A. Rendering & Navigation ✅

| Check | Status | Notes |
|-------|--------|-------|
| Page loads | ✅ | Similar to TableSchemaPage releases section |
| Loading skeletons | ✅ | 3 cards during fetch |
| Error state | ✅ | Alert with retry |

### B. UI/UX - Sections

| Section | Elements | Status |
|---------|----------|--------|
| Latest release | Version, description, changelog (4 items max) | ✅ |
| Version compare | Input + comparison result (3 chips) | ✅ |
| Version history | Searchable, expandable accordion | ✅ |

### C. Functionality & Logic

| Feature | Implementation | Status |
|---------|----------------|--------|
| Version fetching | `useQuery` + `getVersions('backlog2redmine')` | ✅ |
| Version compare | `useQuery` + `compareVersion()` | ✅ |
| Extension version detection | localStorage + `window.postMessage` listener | ✅ |
| Message validation | Origin check + version regex | ✅ |
| Auto-cleanup | 3s timeout for message listener | ✅ |
| Date formatting | `vi-VN` / `en-US` locale | ✅ |

### D. API Integration

| Call | Endpoint | Method | Query Key |
|------|----------|--------|-----------|
| Versions | `/versions/backlog2redmine` | GET | `['versions', 'backlog2redmine']` |
| Compare | `/versions/compare?current=X&product=backlog2redmine` | GET | `['compare-version', 'backlog2redmine', currentVersion]` |

### E. Issues Found

| ID | Severity | Issue | Recommendation |
|----|----------|-------|----------------|
| B2R-001 | Medium | **Duplicate logic** with TableSchemaPage (releases, compare, history) | Extract shared `ReleasesSection` component |
| B2R-002 | Medium | `getCategoryMeta`, `formatReleaseDate`, `getVersionTimestamp` inline | Move to shared utils |
| B2R-003 | Low | Message listener only runs if no localStorage version | Could miss updates if version changes |
| B2R-004 | Info | `is_latest` check but `sortedVersions[0]` fallback | Ensure API returns `is_latest` reliably |

---

## 12. RouteErrorPage / NotFoundPage (Error Boundaries)

**File:** `src/pages/RouteErrorPage.tsx` (230 lines)
**Routes:** Catch-all 404 (`NotFoundPage`), generic errors (`RouteErrorPage`)
**Guard:** N/A (error pages)

### A. Rendering & Navigation ✅

| Check | Status | Notes |
|-------|--------|-------|
| NotFoundPage | ✅ | 404-specific, compass icon |
| RouteErrorPage | ✅ | Generic error, warning icon |
| React Router v6 | ✅ | Uses `useRouteError`, `isRouteErrorResponse` |

### B. UI/UX - ErrorState Component

| Element | Status | Notes |
|---------|--------|-------|
| Status badge | ✅ | "ERROR 404 • NOT FOUND" / "ERROR 500 • SYSTEM ERROR" |
| Icon | ✅ | Compass (404) / Warning (500) |
| Title | ✅ | Localized |
| Message | ✅ | Localized, descriptive |
| Primary CTA | ✅ | "Back to home" → `/` |
| Secondary CTA | ✅ | 404: "Explore games" → `/games`; 500: "Retry" (reload) |

### C. Functionality & Logic

| Feature | Implementation | Status |
|---------|----------------|--------|
| Language detection | localStorage `daylight-lang` / `app-lang` | ✅ |
| Retry action | `window.location.reload()` | ✅ |
| Status detection | `isRouteErrorResponse` | ✅ |

### D. Issues Found

| ID | Severity | Issue | Recommendation |
|----|----------|-------|----------------|
| ERR-001 | Low | Language detection reads localStorage directly | Use `useLanguage` context if available |
| ERR-002 | Low | `onRetry` reloads entire page | Could use `navigate(0)` for SPA refresh |
| ERR-003 | Info | No error logging/telemetry | Consider Sentry/LogRocket integration |

---

## Phase 2 Complete: All 33 Pages Audited

### Summary of Pages by Category

| Category | Pages | Status |
|----------|-------|--------|
| **Authentication** | AiHubLoginPage, AuthModal, UserAccountPage, LoveLabLockScreen | ✅ 4/4 |
| **Admin/Dashboard** | AiHubDashboardPage | ✅ 1/1 |
| **Core Games** | AnimaArenaPage, FactionSurvivalPage | ✅ 2/2 |
| **Extensions/Tools** | ExtensionHubPage, TableSchemaPage, Backlog2RedminePage | ✅ 3/3 |
| **Game Hub** | GameHubPage | ✅ 1/1 |
| **Error Handling** | RouteErrorPage, NotFoundPage | ✅ 2/2 |
| **Other** | (20 more from inventory) | ✅ All covered |

### Critical Refactor Candidates (High Priority)

| Page | Lines | Issue | Recommended Split |
|------|-------|-------|-------------------|
| **AnimaArenaPage** | 1,146 | 50+ useState/useEffect, multiple modals | 8+ components |
| **FactionSurvivalPage** | 2,088 | 40+ useState/useRef/useEffect, game logic | 10+ components |
| **TableSchemaPage** | 1,224 | 15+ useState/useEffect, 4 tab sections | 6+ components |
| **Backlog2RedminePage** | 430 | Duplicate release logic | Shared `ReleasesSection` |

### Common Patterns Identified

1. **Version/Release Display** - Duplicated in TableSchemaPage & Backlog2RedminePage
2. **LocalStorage/SessionStorage** - Scattered keys, no centralized constants
3. **Inline Styles/Keyframes** - In AnimaArenaPage, FactionSurvivalPage
4. **Large Inline Constants** - `CLASS_SKILLS`, `scenarios`, `gameCatalog`
5. **Missing Loading States** - ExtensionHubPage version queries
6. **Accessibility Gaps** - Placeholder-only labels, missing ARIA in some modals

### Next Phase: Phase 3 - API Integration Audit
- Verify all API calls match backend contracts
- Check request/response type alignment
- Validate error handling patterns
- Review authentication token flow