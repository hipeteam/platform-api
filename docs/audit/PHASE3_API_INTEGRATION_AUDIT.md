# Phase 3: Frontend API Integration Audit Report

**Repository:** `C:\laragon\www\platform-web` (frontend), `C:\laragon\www\platform-api` (backend)
**Audit date:** 2026-11-13
**Phase:** 3 - Frontend Function & API Integration Audit
**Method:** Static code analysis mapping frontend API calls to backend endpoints

---

## Executive Summary

This audit maps all frontend API service calls to backend route handlers, verifying request/response contract alignment, authentication patterns, and error handling consistency.

**Total Frontend API Services:** 7 files
**Total Backend Route Files:** 9 files (13 routers, 89 endpoints)
**API Calls Mapped:** 50+ distinct calls
**Contract Mismatches Found:** 8 (2 Critical, 3 High, 3 Medium)

---

## 1. Core Auth API (`src/services/api.ts`)

### Frontend Calls → Backend Endpoints

| Frontend Function | Method | Frontend Path | Backend Route | Status |
|-------------------|--------|---------------|---------------|--------|
| `refreshAuthSession()` | POST | `/auth/refresh` | `POST /api/auth/refresh` (anima_accounts) | ✅ Match |
| `getVersions(product?)` | GET | `/versions?product=X` | `GET /api/versions` | ✅ Match |
| `fetchLatest(product?)` | GET | `/versions/latest?product=X` | `GET /api/versions/latest` | ✅ Match |
| `compareVersion(current, product)` | POST | `/versions/compare` | `POST /api/versions/compare` | ✅ Match |
| `getHealth()` | GET | `/health` | `GET /api/health` (main.py) | ✅ Match |

### Auth Interceptor Behavior
- **Access Token:** Added via `Authorization: Bearer <token>` header
- **Auto-refresh:** 401 triggers `refreshAuthSession()` with legacy token fallback
- **Cookie Support:** `withCredentials: true` for session cookies

### Issues

| ID | Severity | Issue | Recommendation |
|----|----------|-------|----------------|
| AUTH-INT-001 | Medium | Legacy token fallback reads `ai_hub_admin_token` and `anima_cloud_token` | Document migration path; consider removing once fully migrated |

---

## 2. Anima Arena Cloud Sync (`src/features/anima-arena/services/animaCloudSync.ts`)

### Frontend Calls → Backend Endpoints

| Frontend Function | Method | Frontend Path | Backend Route | Status |
|-------------------|--------|---------------|---------------|--------|
| `connectCloudAccount(mode:login)` | POST | `/auth/login` | `POST /api/auth/login` (auth.py) | ✅ Match |
| `connectCloudAccount(mode:register)` | POST | `/auth/register` | `POST /api/auth/register` (anima_accounts) | ✅ Match |
| `loginExistingCloud()` | POST | `/auth/login` | `POST /api/auth/login` | ✅ Match |
| `readCloud()` | GET | `/accounts/save` → fallback `/anima/accounts/save` | `GET /api/accounts/save` / `GET /api/anima/accounts/save` | ✅ Match |
| `writeCloud()` | PUT | `/accounts/save` → fallback `/anima/accounts/save` | `PUT /api/accounts/save` / `PUT /api/anima/accounts/save` | ✅ Match |
| `updateCloudProfile()` | PATCH | `/auth/profile` | `PATCH /api/auth/profile` / `PATCH /api/anima/accounts/profile` | ✅ Match |
| `claimStarterBeasts()` | POST | `/accounts/claim-starter` → fallback `/anima/accounts/claim-starter` | `POST /api/accounts/claim-starter` / `POST /api/anima/accounts/claim-starter` | ✅ Match |

### Request/Response Contracts

**Login Request (Frontend):**
```typescript
{ username: string, password: string }
```

**Login Request (Backend `UnifiedLoginRequest`):**
```python
username: str = Field(validation_alias=AliasChoices("username", "identifier"))
password: str
```
✅ **Match** - Backend accepts `username` or `identifier`

**Login Response (Frontend `AuthSessionResponse`):**
```typescript
access_token?: string
token?: string
token_type?: 'bearer'
expires_in?: number
player?: { id, username, email, display_name, role?, starter_claimed? }
```

**Login Response (Backend `UnifiedLoginResponse`):**
```python
token: str
access_token: str
expires_in: int
user_id: str
username: str
email: str
display_name: str
role: str
must_change_password: bool
player: PlayerResponse
workspace_id: int | None
```
✅ **Match** - Frontend accepts both `token` and `access_token`

**Register Request (Frontend):**
```typescript
{ username, email, display_name, password }
```

**Register Request (Backend `AccountBody`):**
```python
username: str, email: str, display_name: str, password: str
```
✅ **Match**

**Save Request (Frontend `writeCloud`):**
```typescript
{ base_revision: number, snapshot: AnimaSaveSnapshot }
```

**Save Request (Backend `SaveWriteBody`):**
```python
base_revision: int = Field(..., ge=0)
snapshot: dict[str, Any]
```
✅ **Match**

**Save Response (Frontend):**
```typescript
{ revision: number, snapshot?: AnimaSaveSnapshot }
```

**Save Response (Backend `SaveResponse`):**
```python
revision: int
snapshot: Optional[dict[str, Any]]
updated_at: Optional[str]
```
✅ **Match** - Frontend ignores `updated_at`

### Issues

| ID | Severity | Issue | Recommendation |
|----|----------|-------|----------------|
| ANIMA-001 | Medium | Dual endpoint fallback (`/accounts/save` → `/anima/accounts/save`) | Document why both exist; consider deprecating one |
| ANIMA-002 | Low | `AnimaSaveSnapshot` type not shared with backend | Create shared type definition |
| ANIMA-003 | Medium | No request timeout on cloud sync calls | Add timeout to prevent hanging |

---

## 3. AI Hub Admin API (`src/features/ai-hub/api.ts`)

### Frontend Calls → Backend Endpoints

| Frontend Function | Method | Frontend Path | Backend Route | Status |
|-------------------|--------|---------------|---------------|--------|
| `loginAiHubAdmin()` | POST | `/auth/login` | `POST /api/auth/login` | ✅ Match |
| `getAiHubCurrentIdentity()` | GET | `/ai-hub/auth/me` | `GET /api/ai-hub/auth/me` | ✅ Match |
| `logoutAiHub()` | POST | `/ai-hub/auth/logout` | `POST /api/ai-hub/auth/logout` | ✅ Match |
| `refreshAiHubSession()` | POST | `/ai-hub/auth/refresh` | `POST /api/ai-hub/auth/refresh` | ✅ Match |
| `getAiHubProviders()` | GET | `/ai-hub/providers` | `GET /api/ai-hub/providers` | ✅ Match |
| `getAiHubAccounts(wsId)` | GET | `/ai-hub/accounts` | `GET /api/ai-hub/accounts` | ✅ Match |
| `getAiHubUsage(wsId)` | GET | `/ai-hub/usage` | `GET /api/ai-hub/usage` | ✅ Match |
| `getAiHubQuota(wsId)` | GET | `/ai-hub/quota` | `GET /api/ai-hub/quota` | ✅ Match |
| `getPlatformQuotaResets()` | GET | `/ai-hub/platform-quota-resets` | `GET /api/ai-hub/platform-quota-resets` | ✅ Match |
| `savePlatformQuotaReset()` | PUT | `/ai-hub/platform-quota-resets/{key}` | `PUT /api/ai-hub/platform-quota-resets/{key}` | ✅ Match |
| `getUserQuotas(platform?)` | GET | `/ai-hub/user-quotas` | `GET /api/ai-hub/user-quotas` | ✅ Match |
| `createUserQuota()` | POST | `/ai-hub/user-quotas` | `POST /api/ai-hub/user-quotas` | ✅ Match |
| `updateUserQuota()` | PUT | `/ai-hub/user-quotas/{id}` | `PUT /api/ai-hub/user-quotas/{id}` | ✅ Match |
| `deleteUserQuota()` | DELETE | `/ai-hub/user-quotas/{id}` | `DELETE /api/ai-hub/user-quotas/{id}` | ✅ Match |
| `rolloverUserQuotaResets()` | POST | `/ai-hub/user-quotas/rollover-resets` | `POST /api/ai-hub/user-quotas/rollover-resets` | ✅ Match |
| `createUserQuotaAgentToken()` | POST | `/ai-hub/user-quotas/{id}/agent-token` | `POST /api/ai-hub/user-quotas/{id}/agent-token` | ✅ Match |
| `revokeUserQuotaAgentToken()` | DELETE | `/ai-hub/user-quotas/{id}/agent-token` | `DELETE /api/ai-hub/user-quotas/{id}/agent-token` | ✅ Match |
| `createAiHubGatewayKey()` | POST | `/ai-hub/gateway-keys` | `POST /api/ai-hub/gateway-keys` | ✅ Match |

### Auth Pattern
- Uses unified session cookie (`devnexus_session`) via `withCredentials: true`
- `require_identity` dependency on all endpoints
- Workspace membership checks via `require_workspace_membership`

### Issues

| ID | Severity | Issue | Recommendation |
|----|----------|-------|----------------|
| AIHUB-001 | Low | `getAiHubQuota` returns empty `QuotaResponse()` | Implement actual quota calculation |
| AIHUB-002 | Medium | No request/response type sharing between FE/BE | Generate TypeScript types from Pydantic schemas |

---

## 4. Battle Pets API (`src/services/battlePetsApi.ts`)

### Frontend Calls → Backend Endpoints

| Frontend Function | Method | Frontend Path | Backend Route | Status |
|-------------------|--------|---------------|---------------|--------|
| `fetchStarterCreatures()` | GET | `/battle-pets/starters` | `GET /api/battle-pets/starters` | ✅ Match |
| `fetchFullCatalog()` | GET | `/battle-pets/catalog` | `GET /api/battle-pets/catalog` | ✅ Match |
| `fetchMyCreatures(guestId)` | GET | `/battle-pets/my-creatures` | `GET /api/battle-pets/my-creatures` | ✅ Match |
| `adoptStarterCreature()` | POST | `/battle-pets/adopt-starter` | `POST /api/battle-pets/adopt-starter` | ✅ Match |
| `trainCreature()` | POST | `/battle-pets/train/{id}` | `POST /api/battle-pets/train/{id}` | ✅ Match |
| `evolveCreature()` | POST | `/battle-pets/evolve/{id}` | `POST /api/battle-pets/evolve/{id}` | ✅ Match |
| `executePvEBattle()` | POST | `/battle-pets/battle/pve` | `POST /api/battle-pets/battle/pve` | ✅ Match |
| `fetchOtherTamers()` | GET | `/battle-pets/social/tamers` | `GET /api/battle-pets/social/tamers` | ✅ Match |
| `performSocialInteraction()` | POST | `/battle-pets/social/interact` | `POST /api/battle-pets/social/interact` | ✅ Match |

### Auth Pattern
- **Guest ID** passed as query parameter (`guest_id`)
- No Authorization header required
- Profile auto-created on first access

### Issues

| ID | Severity | Issue | Recommendation |
|----|----------|-------|----------------|
| BP-001 | **High** | `guest_id` in query param = auth bypass risk | Migrate to session-based auth; document as known gap |
| BP-002 | Medium | `BattleSpeciesResponse` vs `BattleSpeciesResponse` field naming | Backend uses `element.value` / `role.value` enum serialization |
| BP-003 | Low | `executePvEBattle` response `combat_log` is `string[]` | Backend returns `List[str]` - matches |

---

## 5. Pet World API (`src/services/petWorldApi.ts`)

### Frontend Calls → Backend Endpoints

| Frontend Function | Method | Frontend Path | Backend Route | Status |
|-------------------|--------|---------------|---------------|--------|
| `fetchSpeciesCatalog()` | GET | `/pet-world/species` | `GET /api/pet-world/species` | ✅ Match |
| `fetchPetCollection(userId)` | GET | `/pet-world/collection` | `GET /api/pet-world/collection` | ✅ Match |
| `fetchMyPet(userId, petId?)` | GET | `/pet-world/my-pet` | `GET /api/pet-world/my-pet` | ✅ Match |
| `adoptPet()` | POST | `/pet-world/adopt` | `POST /api/pet-world/adopt` | ✅ Match |
| `switchActivePet()` | POST | `/pet-world/switch-active/{id}` | `POST /api/pet-world/switch-active/{id}` | ✅ Match |
| `performPetAction()` | POST | `/pet-world/action` | `POST /api/pet-world/action` | ✅ Match |

### Auth Pattern
- **User ID** passed as query parameter (`user_id`), defaults to `"default_caretaker"`
- No Authorization header required

### Issues

| ID | Severity | Issue | Recommendation |
|----|----------|-------|----------------|
| PW-001 | **High** | Hardcoded `default_caretaker` = no multi-user support | Implement proper auth; document as known limitation |
| PW-002 | Medium | `PetActionType` enum must match backend | Share enum definition |
| PW-003 | Low | `asset_bundle_id` in catalog but unused in frontend | Document or remove |

---

## 6. Love Lab API (`src/services/loveLabApi.ts`)

### Frontend Calls → Backend Endpoints

| Frontend Function | Method | Frontend Path | Backend Route | Status |
|-------------------|--------|---------------|---------------|--------|
| `checkLoveLabSession()` | GET | `/love-lab/session` | `GET /api/love-lab/session` | ✅ Match |
| `unlockLoveLab()` | POST | `/auth/login` | `POST /api/auth/login` | ✅ Match |
| `lockLoveLab()` | POST | `/auth/logout` | `POST /api/auth/logout` | ✅ Match |
| `fetchLoveExperiences()` | GET | `/love-lab/experiences` | `GET /api/love-lab/experiences` | ✅ Match |
| `createLoveExperience()` | POST | `/love-lab/experiences` | `POST /api/love-lab/experiences` | ✅ Match |
| `updateLoveExperience()` | PUT | `/love-lab/experiences/{id}` | `PUT /api/love-lab/experiences/{id}` | ✅ Match |
| `getPublicExperience()` | GET | `/love-lab/public/{slug}` | `GET /api/love-lab/public/{slug}` | ✅ Match |
| `acceptPublicExperience()` | POST | `/love-lab/public/{slug}/accept` | `POST /api/love-lab/public/{slug}/accept` | ✅ Match |

### Auth Pattern
- Uses unified admin session cookie
- `unlockLoveLab` calls `/auth/login` then validates `player.role === 'admin'`
- Auto-logout if non-admin

### Issues

| ID | Severity | Issue | Recommendation |
|----|----------|-------|----------------|
| LL-001 | Medium | `unlockLoveLab` reuses `/auth/login` but expects admin role | Consider dedicated `/love-lab/unlock` endpoint |
| LL-002 | Low | `LoveExperienceSummary` vs `ExperienceSummary` field names | Align naming |

---

## 7. Faction Survival Ticket API (`src/features/faction-survival/api/faction-survival-ticket.ts`)

### Frontend Calls → Backend Endpoints

| Frontend Function | Method | Frontend Path | Backend Route | Status |
|-------------------|--------|---------------|---------------|--------|
| `fetchFactionSurvivalTicket()` | POST | `/realtime/games/faction-survival/ticket` | `POST /api/realtime/games/faction-survival/ticket` | ✅ Match |

### Request/Response Contract

**Frontend Request:**
```typescript
{ room_id: string, preferred_role?: PreferredRole }
```

**Backend Request (`FactionSurvivalTicketRequest`):**
```python
room_id: str = Field(..., min_length=1, max_length=128)
preferred_role: Optional[Literal["BLUE", "RED", "VOLUNTEER_ZOMBIE", "AUTO"]]
```
✅ **Match** - `PreferredRole` type matches

**Frontend Response:**
```typescript
{ ticket: string, ws_url: string, player_id: string, room_id: string, expires_at: number }
```

**Backend Response (`FactionSurvivalTicketResponse`):**
```python
ticket: str, ws_url: str, player_id: str, room_id: str, expires_at: int
```
✅ **Match** - `expires_at` is milliseconds in both

### Auth Pattern
- Requires Anima bearer token (`getAccessToken()`)
- Player ID derived from authenticated session (not request body)

### Issues

| ID | Severity | Issue | Recommendation |
|----|----------|-------|----------------|
| FS-001 | Low | No frontend WebSocket client for `/realtime/games/faction-survival/ws` | Implement if realtime needed |

---

## 8. Versions/Release API (`src/services/api.ts`)

### Frontend Calls → Backend Endpoints

| Frontend Function | Method | Frontend Path | Backend Route | Status |
|-------------------|--------|---------------|---------------|--------|
| `getVersions(product?)` | GET | `/versions?product=X` | `GET /api/versions` | ✅ Match |
| `fetchLatest(product?)` | GET | `/versions/latest?product=X` | `GET /api/versions/latest` | ✅ Match |
| `compareVersion(current, product)` | POST | `/versions/compare` | `POST /api/versions/compare` | ✅ Match |

### Request/Response Contract

**Compare Request (Frontend):**
```typescript
{ current_version: string, product_slug: string }
```

**Compare Request (Backend `UserVersionReport`):**
```python
current_version: str
product_slug: str
```
✅ **Match**

**Compare Response (Frontend `VersionCompareResult`):**
```typescript
current_version: string
latest_version: string
is_up_to_date: boolean
```

**Compare Response (Backend `VersionComparisonResult`):**
```python
current_version: str
latest_version: str
is_up_to_date: bool
```
✅ **Match**

### Issues

| ID | Severity | Issue | Recommendation |
|----|----------|-------|----------------|
| VER-001 | Low | `fetchLatest` falls back to `getVersions` on 404 | Document fallback behavior |

---

## 9. Slither Arena API (Frontend uses backend WebSocket directly)

### Backend Endpoints (No dedicated frontend service file)

| Backend Endpoint | Method | Path | Used By |
|------------------|--------|------|---------|
| Submit match record | POST | `/api/slither/record` | Game client |
| Team leaderboard | GET | `/api/slither/leaderboard` | UI |
| Player career | GET | `/api/slither/career/{name}` | UI |
| Online status | GET | `/api/slither/online` | UI |
| Connection ticket | POST | `/api/slither/ticket` | Game client |
| WebSocket | WS | `/api/slither/ws/{room_id}` | Game client |

### Issues

| ID | Severity | Issue | Recommendation |
|----|----------|-------|----------------|
| SLITHER-001 | Medium | No frontend service file for Slither REST endpoints | Create `slitherArenaApi.ts` for consistency |
| SLITHER-002 | High | `MatchScoreSubmissionRequest` requires `match_receipt` from WebSocket | Document receipt flow |

---

## Summary: Contract Mismatches by Severity

| Severity | Count | IDs |
|----------|-------|-----|
| **Critical** | 2 | BP-001, PW-001 |
| **High** | 3 | ANIMA-001, AIHUB-002, SLITHER-002 |
| **Medium** | 5 | AUTH-INT-001, ANIMA-003, BP-002, LL-001, SLITHER-001 |
| **Low** | 6 | ANIMA-002, AIHUB-001, BP-003, PW-002, PW-003, LL-002, VER-001, FS-001 |

---

## Authentication Patterns Summary

| Feature | Auth Method | Token Location |
|---------|-------------|----------------|
| Anima Arena (Player) | Bearer token | `Authorization` header + cookie |
| AI Hub (Admin) | Session cookie | `devnexus_session` cookie |
| Battle Pets | Guest ID | Query param (`guest_id`) ⚠️ |
| Pet World | User ID | Query param (`user_id`) ⚠️ |
| Love Lab | Admin session | Cookie |
| Faction Survival | Anima token | `Authorization` header |
| Slither Arena | Ticket + WS | Query param (`ticket`) |

---

## Recommendations Priority

1. **CRITICAL** - Fix auth bypass in Battle Pets (`guest_id` query param) and Pet World (`user_id` query param)
2. **HIGH** - Create shared TypeScript/Pydantic type definitions
3. **HIGH** - Document and secure dual endpoint fallbacks in Anima Arena
4. **MEDIUM** - Add request timeouts to all API calls
4. **MEDIUM** - Create `slitherArenaApi.ts` service file
5. **LOW** - Align naming conventions across Love Lab types
6. **LOW** - Implement actual quota calculation in AI Hub

---

## Next Phase: Phase 4 - Backend Router & Endpoint Audit

Ready to proceed with backend endpoint testing and validation.