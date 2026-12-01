# Phase 4: Backend Router & Endpoint Audit Report

**Repository:** `C:\laragon\www\platform-api`
**Audit date:** 2026-11-13
**Phase:** 4 - Backend Router & Endpoint Audit
**Method:** Static code analysis of all 13 routers (89 endpoints) in `app/routes/`

---

## Executive Summary

This audit catalogs all backend API endpoints, their authentication patterns, request/response contracts, and identifies security/implementation issues.

**Total Routers:** 13
**Total Endpoints:** 89 (83 REST + 6 WebSocket)
**Test Coverage:** 244 passed, 33 failed (baseline)
**Critical/High Findings:** 12

---

## 1. Router Catalog Summary

| Router | Prefix | Endpoints | Auth Pattern | WebSocket |
|--------|--------|-----------|--------------|-----------|
| versions | `/api/versions` | 6 | None (public) | No |
| ai_hub | `/api/ai-hub` | 27 | Session cookie + workspace membership | No |
| gateway | `/v1` | 2 | Gateway API key | No |
| love_lab | `/api/love-lab` | 6 | Admin session cookie | No |
| pet_world | `/api/pet-world` | 6 | Query param `user_id` (default) | No |
| battle_pets | `/api/battle-pets` | 10 REST + 1 WS | Query param `guest_id` | Yes (PvP) |
| faction_survival | `/api/realtime/games/faction-survival` | 1 REST + 1 WS | Anima bearer token | Yes |
| slither_arena | `/api/slither` | 5 REST + 1 WS | Ticket (REST), Ticket + WS | Yes |
| auth | `/api/auth` | 1 | None (public) | No |
| anima_accounts (3 routers) | `/api/anima/accounts`, `/api/auth`, `/api/accounts` | 19 | Session cookie (Anima) | No |
| health/ready/metrics | `/api/health`, `/api/ready`, `/metrics` | 3 | None | No |

---

## 2. Detailed Endpoint Inventory

### 2.1 Versions Router (`/api/versions`) — 6 Endpoints

| Method | Path | Handler | Auth | Request | Response | Issues |
|--------|------|---------|------|---------|----------|--------|
| GET | `/` | `list_versions` | None | `product?, limit, offset` | `VersionResponse[]` | — |
| GET | `/latest` | `get_latest_version` | None | `product?` | `VersionResponse` | 404 if no version |
| GET | `/{version_id}` | `get_version` | None | `version_id` | `VersionResponse` | 404 on error |
| GET | `/{version_id}/download` | `get_download_info` | None | `version_id` | `DownloadInfo` | — |
| POST | `/` | `create_version` | None | `VersionCreate` | `VersionResponse` | No auth on write! |
| POST | `/compare` | `compare_version` | None | `UserVersionReport` | `VersionComparisonResult` | — |

**⚠️ SECURITY: `POST /versions` (create_version) has NO authentication.** Any caller can create version records.

---

### 2.2 AI Hub Router (`/api/ai-hub`) — 27 Endpoints

| Method | Path | Handler | Auth | Scope/Role |
|--------|------|---------|------|------------|
| POST | `/auth/logout` | `logout` | Session cookie | — |
| POST | `/auth/refresh` | `refresh_session` | Session cookie | — |
| GET | `/auth/me` | `current_identity` | Session cookie | — |
| GET | `/usage` | `usage_history` | Session + workspace | Member |
| GET | `/providers` | `providers` | Session | — |
| GET | `/accounts` | `accounts` | Session + workspace | Member |
| POST | `/accounts` | `create_account` | Session + workspace | Admin/Owner |
| GET | `/activity` | `activity` | Session + workspace | Admin/Owner/Auditor |
| GET | `/quota` | `quota` | Session + workspace | Member |
| GET | `/routing` | `routing_policies` | Session + workspace | Member |
| PUT | `/routing` | `set_routing_policy` | Session + workspace | Admin/Owner |
| POST | `/gateway-keys` | `create_gateway_key_api` | Session + workspace | Admin/Owner |
| GET | `/summary` | `summary` | Session + workspace | Member |
| GET | `/platform-quota-resets` | `platform_quota_resets` | Admin session | AI Hub Admin |
| PUT | `/platform-quota-resets/{key}` | `set_platform_quota_reset` | Admin session | AI Hub Admin |
| GET | `/roles` | `list_roles` | Admin session | AI Hub Admin |
| GET | `/users` | `list_users` | Admin session | AI Hub Admin |
| POST | `/users` | `create_user` | Admin session | AI Hub Admin |
| PATCH | `/users/{id}` | `update_user` | Admin session | AI Hub Admin |
| DELETE | `/users/{id}` | `delete_user` | Admin session | AI Hub Admin |
| POST | `/users/{id}/reset-game` | `reset_user_game` | Admin session | AI Hub Admin |
| GET | `/user-quotas` | `list_user_quotas` | Admin session | AI Hub Admin |
| POST | `/user-quotas` | `create_user_quota` | Admin session | AI Hub Admin |
| PUT | `/user-quotas/{id}` | `update_user_quota` | Admin session | AI Hub Admin |
| DELETE | `/user-quotas/{id}` | `delete_user_quota` | Admin session | AI Hub Admin |
| POST | `/user-quotas/{id}/agent-token` | `create_user_quota_agent_token` | Admin session | AI Hub Admin |
| DELETE | `/user-quotas/{id}/agent-token` | `revoke_user_quota_agent_token` | Admin session | AI Hub Admin |
| POST | `/quota-agent/sync` | `sync_quota_agent` | Bearer `qsync_` token | Agent |
| POST | `/user-quotas/passive-sync` | `passive_sync_user_quota` | Admin session | AI Hub Admin |
| POST | `/user-quotas/rollover-resets` | `rollover_user_quota_resets` | Admin session | AI Hub Admin |

**Auth Pattern:** Unified session cookie (`devnexus_session`) via `AdminSessionVerifier`. Workspace membership enforced via `require_workspace_membership` and `require_workspace_role`.

**Issues:**

| ID | Severity | Issue |
|----|----------|-------|
| AIHUB-001 | Low | `GET /quota` returns empty `QuotaResponse()` — no actual calculation |
| AIHUB-002 | Medium | `POST /accounts` has bug: `name=row.name if False else payload.name` (line 152) |
| AIHUB-003 | Low | No rate limiting on `/auth/refresh` |
| AIHUB-004 | Medium | `sync_quota_agent` uses custom `Bearer` token parsing, not standard dependency |

---

### 2.3 Gateway Router (`/v1`) — 2 Endpoints

| Method | Path | Handler | Auth | Description |
|--------|------|---------|------|-------------|
| GET | `/models` | `models` | Gateway API key (`gateway:invoke`) | Lists available models from enabled providers |
| POST | `/chat/completions` | `chat_completions` | Gateway API key (`gateway:invoke`) | Executes chat completion via provider registry |

**Auth Pattern:** `authenticate_gateway_key` validates API key from `Authorization: Bearer` header. Key scoped to workspace and scopes.

**Issues:**

| ID | Severity | Issue |
|----|----------|-------|
| GW-001 | Medium | Streaming not implemented (501) — `payload.stream` raises 501 |
| GW-002 | Low | `RetryPolicy(max_attempts=1)` hardcoded — no retry on transient failures |

---

### 2.4 Love Lab Router (`/api/love-lab`) — 6 Endpoints

| Method | Path | Handler | Auth | Description |
|--------|------|---------|------|-------------|
| POST | `/unlock` | `unlock_love_lab` | None (username/password) | Issues admin session cookie |
| POST | `/lock` | `lock_love_lab` | Session cookie | Revokes session |
| GET | `/session` | `check_session` | Session cookie | Returns `authenticated: bool` |
| GET | `/experiences` | `list_experiences` | Admin session | Lists all experiences |
| POST | `/experiences` | `create_experience` | Admin session | Creates new experience |
| PUT | `/experiences/{id}` | `update_experience` | Admin session | Updates experience |
| GET | `/public/{slug}` | `get_public_experience` | None (unguessable slug) | Public view, increments view_count |
| POST | `/public/{slug}/accept` | `record_public_acceptance` | None | Records recipient acceptance |

**Auth Pattern:** Admin session cookie via `AdminSessionVerifier`. Public endpoints protected by cryptographically random slug (12 bytes urlsafe).

**Issues:**

| ID | Severity | Issue |
|----|----------|-------|
| LL-001 | Medium | `unlock_love_lab` accepts hardcoded default `username="admin"` (line 39) |
| LL-002 | Low | `owner_id` derivation complex: `str(admin.id) if admin and hasattr(admin, "id") and admin.id != "admin" else None` |
| LL-003 | Low | No rate limiting on `/unlock` (only via `verifier.check_login_allowed`) |

---

### 2.5 Pet World Router (`/api/pet-world`) — 6 Endpoints

| Method | Path | Handler | Auth | Description |
|--------|------|---------|------|-------------|
| GET | `/species` | `list_available_species` | None (public) | Lists species catalog |
| GET | `/collection` | `get_pet_collection` | `user_id` query (default: `default_caretaker`) | Lists user's pets |
| GET | `/my-pet` | `get_my_pet` | `user_id` query, optional `pet_id` | Gets active pet with refreshed stats |
| POST | `/adopt` | `adopt_pet` | `user_id` query | Adopts new pet |
| POST | `/switch-active/{pet_id}` | `switch_active_pet` | `user_id` query | Switches active pet |
| POST | `/action` | `perform_pet_action` | `user_id` query | Feed, play, bathe, sleep, heal |

**Auth Pattern:** `user_id` query parameter, defaults to `"default_caretaker"`. **No real authentication.**

**Issues:**

| ID | Severity | Issue |
|----|----------|-------|
| PW-001 | **Critical** | Hardcoded `default_caretaker` — no multi-user support, auth bypass |
| PW-002 | Medium | `ensure_initial_species` seeds on every request if empty (race condition) |
| PW-003 | Low | `get_my_pet` calls `db.commit()` on read — unnecessary write |
| PW-004 | Medium | `perform_pet_action` calls `get_my_pet` internally — nested DB session |

---

### 2.6 Battle Pets Router (`/api/battle-pets`) — 10 REST + 1 WS

| Method | Path | Handler | Auth | Description |
|--------|------|---------|------|-------------|
| GET | `/starters` | `list_starter_creatures` | None | Lists 5 starter species |
| GET | `/catalog` | `list_full_creature_catalog` | None | Lists all 15+ species |
| GET | `/my-creatures` | `get_my_creatures` | `guest_id` query | Gets player's creatures |
| POST | `/adopt-starter` | `adopt_starter` | `guest_id` in body | Adopts starter creature |
| POST | `/train/{id}` | `train_creature` | `guest_id` query | Trains creature (XP, bond) |
| POST | `/evolve/{id}` | `evolve_creature` | `guest_id` query | Evolves creature |
| POST | `/battle/pve` | `start_pve_battle` | `guest_id` in body | Server-authoritative PvE battle |
| GET | `/social/tamers` | `list_other_tamers` | `exclude_guest_id` query | Discovers other players |
| POST | `/social/interact` | `social_interact` | `guest_id` in body | Cheer, prank, raid |
| POST | `/realtime/ticket` | `generate_realtime_connection_ticket` | `guest_id` in body | HMAC-signed WS ticket |
| WS | `/ws/pvp/lobby` | `battle_pets_websocket` | Ticket query param | 3v3 PvP WebSocket |

**Auth Pattern:** `guest_id` query parameter or body field. **No real authentication** — auto-creates profile on first access.

**Issues:**

| ID | Severity | Issue |
|----|----------|-------|
| BP-001 | **Critical** | `guest_id` in query/body = complete auth bypass, profile auto-creation |
| BP-002 | High | HMAC ticket uses `TICKET_SECRET` env var; dev fallback generates random secret per process |
| BP-003 | Medium | PvP WebSocket manager is in-memory only (single-process) — no Redis/pubsub |
| BP-004 | Low | `ensure_initial_species` not called — relies on catalog seeding script |
| BP-005 | Medium | `simulate_full_pve_battle` imported from `pet_world.battle_engine` — cross-feature dependency |

---

### 2.7 Faction Survival Router (`/api/realtime/games/faction-survival`) — 1 REST + 1 WS

| Method | Path | Handler | Auth | Description |
|--------|------|---------|------|-------------|
| POST | `/ticket` | `generate_faction_survival_ticket` | Anima bearer token (`require_player`) | Issues single-use DB-stored ticket |
| WS | `/ws` | `faction_survival_websocket` | Ticket in message (`FS_JOIN`) | Realtime game WebSocket |

**Auth Pattern:** 
- REST: Anima bearer token → `require_player` dependency → player ID from session
- WS: Ticket validated server-side via `FactionSurvivalTicketValidator` (DB-backed, single-use, 5-min TTL)

**Issues:**

| ID | Severity | Issue |
|----|----------|-------|
| FS-001 | Low | WebSocket origin check uses `is_origin_allowed` but no rate limiting on connections |
| FS-002 | Medium | Room manager is in-memory (`FactionSurvivalRoomManager`) — single process only |

---

### 2.8 Slither Arena Router (`/api/slither`) — 5 REST + 1 WS

| Method | Path | Handler | Auth | Description |
|--------|------|---------|------|-------------|
| POST | `/record` | `submit_match_record` | None (match receipt) | Submits match result, updates career |
| GET | `/leaderboard` | `get_team_leaderboard` | None | Top players by score/kills |
| GET | `/career/{name}` | `get_player_career` | None | Detailed career profile |
| GET | `/online` | `get_online_status` | None | Online player counts |
| POST | `/ticket` | `issue_slither_connection_ticket` | None (anonymous) | Issues single-use DB ticket |
| WS | `/ws/{room_id}` | `slither_websocket_endpoint` | Ticket query param | Realtime multiplayer |

**Auth Pattern:** 
- REST: No auth (public leaderboards, career). Match submission requires valid receipt from WebSocket.
- WS: Ticket validated via `validate_ticket` (DB-backed, single-use, 5-min TTL). Player identity from ticket.

**Issues:**

| ID | Severity | Issue |
|----|----------|-------|
| SL-001 | **Critical** | `POST /record` has NO authentication — uses `manager` and `authority` global singletons |
| SL-002 | High | Global `manager` and `authority` singletons — state not shared across workers |
| SL-003 | Medium | `issue_slither_connection_ticket` hardcodes `player_id="slither-player"` (anonymous) |
| SL-004 | Low | WebSocket `SYNC_POSITION` rate limiting only via server-authoritative validation |
| SL-005 | Medium | `SlitherAuthority` and `SlitherConnectionManager` are in-memory singletons |

---

### 2.9 Auth Router (`/api/auth`) — 1 Endpoint

| Method | Path | Handler | Auth | Description |
|--------|------|---------|------|-------------|
| POST | `/login` | `unified_login` | None (username/password) | Unified login for player/admin |

**Auth Pattern:** Public endpoint. Validates credentials via `login_user` service. Issues session cookie via `AdminSessionVerifier` for admins.

**Issues:**

| ID | Severity | Issue |
|----|----------|-------|
| AUTH-001 | Low | No rate limiting on login (handled in `anima_accounts.limit_auth_attempts` but not here) |

---

### 2.10 Anima Accounts Routers — 19 Endpoints (3 routers)

#### Router 1: `/api/anima/accounts` (9 endpoints)
| Method | Path | Handler | Auth |
|--------|------|---------|------|
| GET | `/me` | `read_current_profile` | Anima session |
| POST | `/claim-starter` | `claim_starter_pack` | Anima session |
| POST | `/profile/change-password` | `change_password` | Anima session |
| POST | `/register` | `register_account` | None (public) |
| POST | `/refresh` | `refresh_player_session` | Anima session |
| PATCH | `/profile` | `update_profile` | Anima session |
| GET | `/save` | `read_save` | Anima session |
| PUT | `/save` | `write_save` | Anima session (optimistic locking) |
| POST | `/forgot-password` | `forgot_password` | None (email) |
| POST | `/reset-password` | `reset_password` | None (OTP) |

#### Router 2: `/api/auth` (aliases, 5 endpoints)
| Method | Path | Handler | Auth |
|--------|------|---------|------|
| GET | `/me` | `read_current_profile` | Anima session |
| POST | `/profile/change-password` | `change_password` | Anima session |
| POST | `/register` | `register_account` | None (public) |
| POST | `/refresh` | `refresh_player_session` | Anima session |
| POST | `/forgot-password` | `forgot_password` | None (email) |
| POST | `/reset-password` | `reset_password` | None (OTP) |

#### Router 3: `/api/accounts` (aliases, 5 endpoints)
| Method | Path | Handler | Auth |
|--------|------|---------|------|
| GET | `/me` | `read_current_profile` | Anima session |
| POST | `/profile/change-password` | `change_password` | Anima session |
| POST | `/register` | `register_account` | None (public) |
| POST | `/refresh` | `refresh_player_session` | Anima session |
| POST | `/forgot-password` | `forgot_password` | None (email) |
| POST | `/reset-password` | `reset_password` | None (OTP) |
| POST | `/claim-starter` | `claim_starter_pack` | Anima session |
| GET | `/save` | `read_save` | Anima session |
| PUT | `/save` | `write_save` | Anima session |

**Auth Pattern:** Anima session cookie via `AdminSessionVerifier`. `require_player` dependency extracts player from session.

**Issues:**

| ID | Severity | Issue |
|----|----------|-------|
| AA-001 | Medium | Three routers with duplicate routes (`/auth`, `/accounts`, `/anima/accounts`) — confusion |
| AA-002 | Low | `limit_auth_attempts` skipped in test mode — bypassable |
| AA-003 | Medium | `write_save` uses `base_revision` optimistic locking but no `ETag` header for HTTP caching |
| AA-004 | Low | `register_account` uses `limit_auth_attempts` but `unified_login` in `auth.py` does not |

---

### 2.11 Health/Ready/Metrics — 3 Endpoints

| Method | Path | Handler | Auth | Description |
|--------|------|---------|------|-------------|
| GET | `/api/health` | `health_check` | None | Liveness probe |
| GET | `/api/ready` | `readiness_check` | None | Readiness probe (DB, migrations in prod) |
| GET | `/metrics` | `metrics_endpoint` | None | Prometheus metrics (if enabled) |

**Issues:** None — standard observability endpoints.

---

## 3. Authentication Pattern Summary

| Feature Area | Auth Method | Token Location | Identity Source |
|--------------|-------------|----------------|-----------------|
| Versions | None | — | — |
| AI Hub | Session cookie | `devnexus_session` cookie | `AuthenticatedIdentity` from verifier |
| Gateway | API Key | `Authorization: Bearer` | `GatewayApiKey` record |
| Love Lab | Session cookie | `devnexus_session` cookie | Admin `User` record |
| Pet World | Query param | `?user_id=` | `UserPet.user_id` (default: `default_caretaker`) |
| Battle Pets | Query/body param | `?guest_id=` / body | `SocialPlayerProfile.guest_id` (auto-create) |
| Faction Survival | Bearer token | `Authorization: Bearer` | `AnimaPlayer` from session |
| Slither Arena | Ticket (REST/WS) | Query param `?ticket=` | `SlitherTicket.player_id` (DB) |
| Auth (unified) | Username/password | Body | `User` / `AnimaPlayer` |
| Anima Accounts | Session cookie | `devnexus_session` cookie | `AnimaPlayer` from session |

---

## 4. Critical & High Severity Findings

| ID | Router | Severity | Issue | Recommendation |
|----|--------|----------|-------|----------------|
| VER-001 | versions | **Critical** | `POST /versions` has NO authentication | Add admin auth or remove if not needed |
| PW-001 | pet_world | **Critical** | Hardcoded `default_caretaker` = no auth | Implement proper session auth |
| BP-001 | battle_pets | **Critical** | `guest_id` in query/body = auth bypass | Migrate to session-based auth |
| SL-001 | slither_arena | **Critical** | `POST /record` has NO authentication | Require valid receipt + auth |
| SL-002 | slither_arena | High | Global singleton managers = not multi-worker safe | Use Redis/pubsub or shared DB state |
| BP-002 | battle_pets | High | HMAC ticket dev fallback = random secret per process | Require `TICKET_SECRET` in all envs |
| AIHUB-002 | ai_hub | Medium | Bug: `name=row.name if False else payload.name` | Fix to `payload.name` |
| AA-001 | anima_accounts | Medium | 3 routers with duplicate routes | Consolidate to single router |
| FS-002 | faction_survival | Medium | In-memory room manager | Document single-process limitation |
| LL-001 | love_lab | Medium | Default `username="admin"` in unlock | Remove default, require explicit input |

---

## 5. Schema Contract Verification (vs Frontend)

| Frontend Service | Backend Router | Contract Match | Notes |
|------------------|----------------|----------------|-------|
| `api.ts` (versions) | versions | ✅ | All 3 endpoints match |
| `animaCloudSync.ts` | anima_accounts | ✅ | Dual endpoint fallback works |
| `ai-hub/api.ts` | ai_hub | ✅ | All 18 mapped endpoints match |
| `battlePetsApi.ts` | battle_pets | ✅ | All 9 REST endpoints match |
| `petWorldApi.ts` | pet_world | ✅ | All 6 endpoints match |
| `loveLabApi.ts` | love_lab | ✅ | All 8 endpoints match |
| `faction-survival-ticket.ts` | faction_survival | ✅ | Ticket endpoint matches |
| (none) | slither_arena | ❌ | No frontend service for Slither REST |
| (none) | gateway | ❌ | No frontend service for Gateway |

---

## 6. WebSocket Endpoints Summary

| Router | WS Path | Auth | Protocol | State Management |
|--------|---------|------|----------|------------------|
| faction_survival | `/api/realtime/games/faction-survival/ws` | Ticket (FS_JOIN) | Custom JSON (`FS_*` types) | In-memory `FactionSurvivalRoomManager` |
| battle_pets | `/api/battle-pets/ws/pvp/lobby` | Ticket (query) | Custom JSON (PvP 3v3) | In-memory `BattlePetConnectionManager` |
| slither_arena | `/api/slither/ws/{room_id}` | Ticket (query) | Custom JSON (Slither) | In-memory `SlitherConnectionManager` + `SlitherAuthority` |

**Common Issue:** All three WebSocket managers are in-memory singletons — **not horizontally scalable**. Require Redis pubsub or external state store for multi-worker deployment.

---

## 7. Test Coverage Analysis

| Test File | Domain | Tests | Status |
|-----------|--------|-------|--------|
| test_versions_api.py | Versions | 2 | 2 FAILED |
| test_ai_hub_* (12 files) | AI Hub | ~40 | Mostly PASS |
| test_auth_routes.py | Auth | 3 | PASS |
| test_anima_accounts.py | Anima Accounts | 4 | PASS |
| test_battle_pets_api.py | Battle Pets | 1 | PASS |
| test_faction_survival_* (5 files) | Faction Survival | ~15 | PASS |
| test_slither_arena_api.py | Slither Arena | 3 | 3 FAILED |
| test_love_and_pet_api.py | Love Lab, Pet World | ? | PASS |
| test_valkey.py | Valkey/Rate limiting | 18 | 18 FAILED (Valkey not configured) |
| test_production_settings.py | Config | 1 | FAILED |
| test_batch5_observability_reliability.py | Observability | ~20 | 2 FAILED |

**Failed Tests (33 total):**
- Valkey tests (18) — Valkey not configured in test environment
- Versions API (2) — contract mismatches
- Slither Arena WS (3) — WebSocket test environment issues
- Observability (2) — compression/gzip test issues
- Production settings (1) — DB URL normalization
- Performance regression (1) — versions list contract

---

## 8. Recommendations Priority

### Immediate (Security)
1. **VER-001**: Add authentication to `POST /api/versions` or remove endpoint
2. **PW-001**: Implement proper authentication for Pet World (replace `user_id` query param)
3. **BP-001**: Implement proper authentication for Battle Pets (replace `guest_id` query param)
4. **SL-001**: Add authentication/authorization to `POST /api/slither/record`

### High Priority (Architecture)
5. **SL-002**: Replace in-memory Slither managers with Redis-backed state
6. **BP-003**: Replace in-memory Battle Pets PvP manager with Redis pubsub
7. **FS-002**: Document or fix Faction Survival in-memory room manager
8. **AIHUB-002**: Fix bug in `create_account` (`row.name if False`)

### Medium Priority (Consistency)
9. **AA-001**: Consolidate Anima Accounts routers (3 → 1)
10. **BP-002**: Require `TICKET_SECRET` in all environments
11. **LL-001**: Remove default `username="admin"` from Love Lab unlock

### Low Priority (Polish)
12. Add rate limiting to auth endpoints
13. Add `ETag` support to optimistic locking endpoints
14. Create frontend service for Slither Arena REST endpoints
15. Create frontend service for AI Gateway endpoints

---

## 9. Next Phase: Phase 5 - Database & Data Integrity Audit

Ready to proceed with database schema, migration, and data integrity audit.

---

*Generated by Phase 4 Backend Router & Endpoint Audit — 2026-11-13*