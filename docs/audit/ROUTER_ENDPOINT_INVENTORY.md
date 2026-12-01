# Router Endpoint Inventory — DevNexus Backend

**Repository:** `C:\laragon\www\platform-api`
**Audit date:** 2026-11-13
**Source:** Direct inspection of `app/routes/*.py` files
**Status:** Complete inventory of all registered endpoints

---

## 1. Versions Router (`app/routes/versions.py`) — Prefix: `/api`

| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| GET | `/versions` | `list_versions` | None | Query: product?, limit, offset | `list[VersionResponse]` | List registered versions |
| GET | `/versions/latest` | `get_latest_version` | None | Query: product? | `VersionResponse` | Get latest version for product |
| GET | `/versions/{version_id}` | `get_version` | None | Path: version_id | `VersionResponse` | Get specific version |
| GET | `/versions/{version_id}/download` | `get_download_info` | None | Path: version_id | `dict` | Get download URL info |
| POST | `/versions` | `create_version` | None | Body: `VersionCreate` | `VersionResponse` | Register new version |
| POST | `/versions/compare` | `compare_version` | None | Body: `UserVersionReport` | `VersionComparisonResult` | Compare current vs latest |

---

## 2. AI Hub Router (`app/routes/ai_hub.py`) — Prefix: `/api/ai-hub`

### 2.1 Authentication
| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| POST | `/ai-hub/auth/logout` | `logout` | Session cookie / Bearer | — | 204 | Revoke admin session |
| POST | `/ai-hub/auth/refresh` | `refresh_session` | Session cookie / Bearer | — | `AdminRefreshResponse` | Issue new session token |
| GET | `/ai-hub/auth/me` | `current_identity` | `require_identity` | — | `CurrentIdentityResponse` | Get current authenticated identity |

### 2.2 Usage & Providers
| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| GET | `/ai-hub/usage` | `usage_history` | `require_identity` + workspace membership | Query: workspace_id, limit, offset | `list[UsageEventResponse]` | List usage events |
| GET | `/ai-hub/providers` | `providers` | `require_identity` | — | `list[ProviderResponse]` | List enabled providers |

### 2.3 Accounts
| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| GET | `/ai-hub/accounts` | `accounts` | `require_identity` + workspace membership | Query: workspace_id | `list[AccountResponse]` | List provider accounts |
| POST | `/ai-hub/accounts` | `create_account` | `require_identity` + workspace role (owner/admin) | Body: `AccountCreateRequest` | `AccountResponse` | Create provider account |

### 2.4 Activity & Quota
| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| GET | `/ai-hub/activity` | `activity` | `require_ai_hub_admin` + workspace role (owner/admin/auditor) | Query: workspace_id, limit, offset | `list[ActivityEventResponse]` | List activity events |
| GET | `/ai-hub/quota` | `quota` | `require_identity` + workspace membership | Query: workspace_id | `QuotaResponse` | Get quota info (stub) |

### 2.5 Routing Policies
| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| GET | `/ai-hub/routing` | `routing_policies` | `require_identity` + workspace membership | Query: workspace_id | `list[RoutingPolicyResponse]` | List routing policies |
| PUT | `/ai-hub/routing` | `set_routing_policy` | `require_identity` + workspace role (owner/admin) | Body: `RoutingPolicyRequest` | `RoutingPolicyResponse` | Set routing policy |

### 2.6 Gateway Keys
| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| POST | `/ai-hub/gateway-keys` | `create_gateway_key_api` | `require_identity` + workspace role (owner/admin) | Body: `GatewayKeyCreateRequest` | `GatewayKeyCreateResponse` | Create gateway API key |

### 2.7 Dashboard Summary
| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| GET | `/ai-hub/summary` | `summary` | `require_identity` + workspace membership | Query: workspace_id | `DashboardSummaryResponse` | Dashboard counts |

### 2.8 Platform Quota Resets (Admin)
| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| GET | `/ai-hub/platform-quota-resets` | `platform_quota_resets` | `require_ai_hub_admin` | — | `list[PlatformQuotaResetResponse]` | List platform quota resets |
| PUT | `/ai-hub/platform-quota-resets/{platform_key}` | `set_platform_quota_reset` | `require_ai_hub_admin` | Path: platform_key, Body: `PlatformQuotaResetRequest` | `PlatformQuotaResetResponse` | Set platform quota reset |

### 2.9 Roles & User Management (Admin)
| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| GET | `/ai-hub/roles` | `list_roles` | `require_ai_hub_admin` | — | `list[RoleResponse]` | List system roles |
| GET | `/ai-hub/users` | `list_users` | `require_ai_hub_admin` | Query: limit, offset | `list[AdminUserItemResponse]` | List users with pagination |
| POST | `/ai-hub/users` | `create_user` | `require_ai_hub_admin` | Body: `AdminUserCreateRequest` | `AdminUserItemResponse` | Create user |
| PATCH | `/ai-hub/users/{user_id}` | `update_user` | `require_ai_hub_admin` | Path: user_id, Body: `AdminUserUpdateRequest` | `AdminUserItemResponse` | Update user (with self-demotion protection) |
| DELETE | `/ai-hub/users/{user_id}` | `delete_user` | `require_ai_hub_admin` | Path: user_id | 204 | Delete user (with last-admin protection) |
| POST | `/ai-hub/users/{user_id}/reset-game` | `reset_user_game` | `require_ai_hub_admin` | Path: user_id | `dict[str, str]` | Reset user game progress |

### 2.10 User Quotas (Codex, Antigravity, Cursor) — Admin
| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| GET | `/ai-hub/user-quotas` | `list_user_quotas` | `require_ai_hub_admin` | Query: platform_key? | `list[UserQuotaResponse]` | List user quota records |
| POST | `/ai-hub/user-quotas` | `create_user_quota` | `require_ai_hub_admin` | Body: `UserQuotaRequest` | `UserQuotaResponse` | Create quota record |
| PUT | `/ai-hub/user-quotas/{quota_id}` | `update_user_quota` | `require_ai_hub_admin` | Path: quota_id, Body: `UserQuotaRequest` | `UserQuotaResponse` | Update quota record |
| DELETE | `/ai-hub/user-quotas/{quota_id}` | `delete_user_quota` | `require_ai_hub_admin` | Path: quota_id | 204 | Delete quota record |
| POST | `/ai-hub/user-quotas/{quota_id}/agent-token` | `create_user_quota_agent_token` | `require_ai_hub_admin` | Path: quota_id | `UserQuotaAgentTokenResponse` | Create agent pairing token (Codex only) |
| DELETE | `/ai-hub/user-quotas/{quota_id}/agent-token` | `revoke_user_quota_agent_token` | `require_ai_hub_admin` | Path: quota_id | 204 | Revoke agent token |
| POST | `/ai-hub/quota-agent/sync` | `sync_quota_agent` | Bearer `qsync_*` token | Header: Authorization, Body: `UserQuotaAgentSyncRequest` | `dict` | Agent passive sync (Codex) |
| POST | `/ai-hub/user-quotas/passive-sync` | `passive_sync_user_quota` | `require_ai_hub_admin` | Body: `UserQuotaPassiveSyncRequest` | `UserQuotaResponse` | Admin passive sync from headers |
| POST | `/ai-hub/user-quotas/rollover-resets` | `rollover_user_quota_resets` | `require_ai_hub_admin` | — | `dict` | Auto-advance expired reset dates |

---

## 3. Gateway Router (`app/routes/gateway.py`) — Prefix: `/v1`

| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| GET | `/v1/models` | `models` | Gateway API key (`gateway:invoke` scope) | — | `ModelsResponse` | List available models |
| POST | `/v1/chat/completions` | `chat_completions` | Gateway API key (`gateway:invoke` scope) | Body: `ChatCompletionRequest` | `ChatCompletionResponse` | Chat completions (non-streaming) |

---

## 4. Love Lab Router (`app/routes/love_lab.py`) — Prefix: `/api/love-lab`

### 4.1 Auth & Security
| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| POST | `/love-lab/unlock` | `unlock_love_lab` | None (password) | Body: `UnlockRequest` | `UnlockResponse` | Admin login (shared session) |
| POST | `/love-lab/lock` | `lock_love_lab` | Session | — | `dict` | Logout / lock |
| GET | `/love-lab/session` | `check_session` | Session | — | `SessionCheckResponse` | Check admin session |

### 4.2 Studio Endpoints (Admin Only)
| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| GET | `/love-lab/experiences` | `list_experiences` | `require_love_lab_session` | Query: limit | `list[ExperienceSummary]` | List experiences |
| POST | `/love-lab/experiences` | `create_experience` | `require_love_lab_session` | Body: `ExperienceCreatePayload` | `ExperienceSummary` | Create experience |
| PUT | `/love-lab/experiences/{experience_id}` | `update_experience` | `require_love_lab_session` | Path: experience_id, Body: `ExperienceUpdatePayload` | `ExperienceSummary` | Update experience |

### 4.3 Public Recipient View
| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| GET | `/love-lab/public/{slug}` | `get_public_experience` | None (unguessable slug) | Path: slug | `PublicExperienceResponse` | View public experience |
| POST | `/love-lab/public/{slug}/accept` | `record_public_acceptance` | None | Path: slug | `dict` | Record recipient acceptance |

---

## 5. Pet World Router (`app/routes/pet_world.py`) — Prefix: `/api/pet-world`

| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| GET | `/pet-world/species` | `list_available_species` | None | — | `list[SpeciesResponse]` | List adoptable species |
| GET | `/pet-world/collection` | `get_pet_collection` | None (query: user_id) | Query: user_id | `list[PetStatsResponse]` | List user's pet collection |
| POST | `/pet-world/switch-active/{pet_id}` | `switch_active_pet` | None (query: user_id) | Path: pet_id, Query: user_id | `PetStatsResponse` | Switch active pet |
| GET | `/pet-world/my-pet` | `get_my_pet` | None (query: user_id, pet_id?) | Query: user_id, pet_id? | `PetStatsResponse \| null` | Get active pet |
| POST | `/pet-world/adopt` | `adopt_pet` | None (query: user_id) | Body: `AdoptPetRequest`, Query: user_id | `PetStatsResponse` | Adopt new pet |
| POST | `/pet-world/action` | `perform_pet_action` | None (query: user_id) | Body: `PetActionRequest`, Query: user_id | `ActionResponse` | Perform care action |

---

## 6. Battle Pets Router (`app/routes/battle_pets.py`) — Prefix: `/api/battle-pets`

### 6.1 Starters & Catalog
| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| GET | `/battle-pets/starters` | `list_starter_creatures` | None | — | `list[BattleSpeciesResponse]` | List 5 starter species |
| GET | `/battle-pets/catalog` | `list_full_creature_catalog` | None | — | `list[BattleSpeciesResponse]` | List all 15+ species |

### 6.2 Player Creatures
| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| GET | `/battle-pets/my-creatures` | `get_my_creatures` | None (query: guest_id) | Query: guest_id | `list[CreatureResponse]` | Get player's creatures |
| POST | `/battle-pets/adopt-starter` | `adopt_starter` | None | Body: `StarterAdoptionRequest` | `CreatureResponse` | Adopt starter creature |
| POST | `/battle-pets/train/{creature_id}` | `train_creature` | None (query: guest_id) | Path: creature_id, Query: guest_id | `CreatureResponse` | Train creature (XP, bond, stats) |
| POST | `/battle-pets/evolve/{creature_id}` | `evolve_creature` | None (query: guest_id) | Path: creature_id, Query: guest_id | `CreatureResponse` | Evolve creature |

### 6.3 PvE Combat
| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| POST | `/battle-pets/battle/pve` | `start_pve_battle` | None | Body: `StartBattleRequest` | `BattleResultResponse` | Server-authoritative PvE battle |

### 6.4 Social Features
| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| GET | `/battle-pets/social/tamers` | `list_other_tamers` | None (query: exclude_guest_id) | Query: exclude_guest_id | `list[SocialPlayerCard]` | List other tamers (with NPCs) |
| POST | `/battle-pets/social/interact` | `social_interact` | None | Body: `SocialInteractionRequest` | `SocialInteractionResponse` | Visit/cheer/prank/raid |

### 6.5 Realtime Ticket
| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| POST | `/battle-pets/realtime/ticket` | `generate_realtime_connection_ticket` | None | Body: `RealtimeTicketRequest` | `RealtimeTicketResponse` | HMAC ticket for PvP WebSocket |

### 6.6 Realtime PvP WebSocket
| Method | Path | Handler | Auth | Protocol | Description |
|--------|------|---------|------|----------|-------------|
| WS | `/battle-pets/ws/pvp/lobby` | `battle_pets_websocket` | HMAC ticket (query) | JSON messages | 3v3 matchmaking, lobby, combat |

---

## 7. Faction Survival Router (`app/routes/faction_survival.py`) — Prefix: `/api/realtime/games/faction-survival`

| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| POST | `/realtime/games/faction-survival/ticket` | `generate_faction_survival_ticket` | Anima bearer token (`require_player`) | Body: `FactionSurvivalTicketRequest` | `FactionSurvivalTicketResponse` | Single-use WS ticket |
| WS | `/realtime/games/faction-survival/ws` | `faction_survival_websocket` | Ticket (FS_JOIN message) | JSON messages | JSON messages | Real-time lobby & game |

---

## 8. Slither Arena Router (`app/routes/slither_arena.py`) — Prefix: `/api/slither`

### 8.1 REST Endpoints
| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| POST | `/slither/record` | `submit_match_record` | None | Body: `MatchScoreSubmissionRequest` | `MatchSubmissionResponse` | Submit match result |
| GET | `/slither/leaderboard` | `get_team_leaderboard` | None | Query: limit | `TeamLeaderboardResponse` | Top players leaderboard |
| GET | `/slither/career/{player_name}` | `get_player_career` | None | Path: player_name | `PlayerCareerResponse` | Player career profile |
| GET | `/slither/online` | `get_online_status` | None | — | `dict` | Online player counts |
| POST | `/slither/ticket` | `issue_slither_connection_ticket` | None | Body: `SlitherTicketRequest` | `SlitherTicketResponse` | Single-use WS ticket |

### 8.2 Realtime WebSocket
| Method | Path | Handler | Auth | Protocol | Description |
|--------|------|---------|------|----------|-------------|
| WS | `/slither/ws/{room_id}` | `slither_websocket_endpoint` | Ticket (query param) | JSON messages | Multiplayer arena (16 players/room) |

---

## 9. Anima Accounts Router (`app/routes/anima_accounts.py`) — Prefix: `/api/anima/accounts` (also `/api/auth`, `/api/accounts`)

### 9.1 Auth Router (`auth_router`) — Prefix: `/api/auth`
| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| GET | `/auth/me` | `read_current_profile` | `require_player` | — | `PlayerResponse` | Current player profile |
| POST | `/auth/profile/change-password` | `change_password` | `require_player` | Body: `ChangePasswordBody` | `dict` | Change password |
| POST | `/auth/register` | `register_account` | None (rate limited) | Body: `AccountBody` | `AuthResponse` | Register new account |
| POST | `/auth/refresh` | `refresh_player_session` | `require_player` | — | `AuthResponse` | Refresh session |
| POST | `/auth/logout` | `logout_session` | Session | — | 204 | Logout |
| POST | `/auth/forgot-password` | `forgot_password` | None (rate limited) | Body: `ForgotPasswordBody` | `dict` | Request OTP |
| POST | `/auth/reset-password` | `reset_password` | None (rate limited) | Body: `ResetPasswordBody` | `dict` | Reset with OTP |

### 9.2 Accounts Router (`accounts_router`) — Prefix: `/api/accounts`
| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| GET | `/accounts/me` | `read_current_profile` | `require_player` | — | `PlayerResponse` | Current player profile |
| POST | `/accounts/profile/change-password` | `change_password` | `require_player` | Body: `ChangePasswordBody` | `dict` | Change password |
| POST | `/accounts/register` | `register_account` | None (rate limited) | Body: `AccountBody` | `AuthResponse` | Register new account |
| PATCH | `/accounts/profile` | `update_profile` | `require_player` | Body: `ProfileBody` | `PlayerResponse` | Update profile |
| POST | `/accounts/forgot-password` | `forgot_password` | None (rate limited) | Body: `ForgotPasswordBody` | `dict` | Request OTP |
| POST | `/accounts/reset-password` | `reset_password` | None (rate limited) | Body: `ResetPasswordBody` | `dict` | Reset with OTP |
| POST | `/accounts/claim-starter` | `claim_starter_pack` | `require_player` | — | `dict` | Claim starter pet |
| GET | `/accounts/save` | `read_save` | `require_player` | — | `SaveResponse` | Read cloud save |
| PUT | `/accounts/save` | `write_save` | `require_player` | Body: `SaveWriteBody` | `SaveResponse` | Write cloud save (optimistic locking) |

### 9.3 Anima Accounts Router (`router`) — Prefix: `/api/anima/accounts`
| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| GET | `/anima/accounts/me` | `read_current_profile` | `require_player` | — | `PlayerResponse` | Current player profile |
| POST | `/anima/accounts/claim-starter` | `claim_starter_pack` | `require_player` | — | `dict` | Claim starter pet |
| POST | `/anima/accounts/profile/change-password` | `change_password` | `require_player` | Body: `ChangePasswordBody` | `dict` | Change password |
| POST | `/anima/accounts/register` | `register_account` | None (rate limited) | Body: `AccountBody` | `AuthResponse` | Register new account |
| PATCH | `/anima/accounts/profile` | `update_profile` | `require_player` | Body: `ProfileBody` | `PlayerResponse` | Update profile |
| GET | `/anima/accounts/save` | `read_save` | `require_player` | — | `SaveResponse` | Read cloud save |
| PUT | `/anima/accounts/save` | `write_save` | `require_player` | Body: `SaveWriteBody` | `SaveResponse` | Write cloud save |

---

## 10. Auth Router (`app/routes/auth.py`) — Prefix: `/api/auth`

| Method | Path | Handler | Auth | Request Schema | Response Schema | Description |
|--------|------|---------|------|----------------|-----------------|-------------|
| POST | `/auth/login` | `unified_login` | None (credentials) | Body: `UnifiedLoginRequest` | `UnifiedLoginResponse` | Unified login (player + admin workspace provisioning) |

---

## 11. Health & Readiness (in `app/main.py`)

| Method | Path | Handler | Auth | Description |
|--------|------|---------|------|-------------|
| GET | `/api/health` | `health_check` | None | Liveness probe |
| GET | `/api/ready` | `readiness_check` | None | Readiness probe (DB + migrations) |
| GET | `/metrics` | `metrics_endpoint` | None | Prometheus metrics (when enabled) |

---

## 12. Summary Statistics

| Router | REST Endpoints | WebSocket Endpoints | Total |
|--------|----------------|---------------------|-------|
| versions | 6 | 0 | 6 |
| ai_hub | 27 | 0 | 27 |
| gateway | 2 | 0 | 2 |
| love_lab | 6 | 0 | 6 |
| pet_world | 6 | 0 | 6 |
| battle_pets | 10 | 1 | 11 |
| faction_survival | 1 | 1 | 2 |
| slither_arena | 5 | 1 | 6 |
| anima_accounts (3 routers) | 19 | 0 | 19 |
| auth | 1 | 0 | 1 |
| health/ready/metrics | 3 | 0 | 3 |
| **TOTAL** | **86** | **3** | **89** |

---

## 13. Authentication Requirements by Endpoint

| Auth Type | Endpoints | Count |
|-----------|-----------|-------|
| None (Public) | versions (6), love_lab public (2), pet_world (6), battle_pets (10), slither_arena (5), anima_accounts register/forgot/reset (6), auth/login (1), health (3) | 39 |
| Anima Player (`require_player`) | anima_accounts me/profile/save/claim-starter (12), faction_survival ticket (1) | 13 |
| AI Hub Identity (`require_identity`) | ai_hub usage/accounts/providers/quota/routing/summary (8) | 8 |
| AI Hub Admin (`require_ai_hub_admin`) | ai_hub activity/platform-quota-resets/roles/users/user-quotas (14) | 14 |
| Workspace Membership + Role | ai_hub accounts/create, routing/set, gateway-keys, users CRUD (9) | 9 |
| Gateway API Key | gateway models, chat/completions (2) | 2 |
| Love Lab Admin Session | love_lab studio endpoints (3) | 3 |
| HMAC Ticket (WS) | faction_survival WS, battle_pets PvP WS, slither_arena WS (3) | 3 |

---

## 14. Discrepancies & Notes

1. **Capital Flow Router**: Referenced in `TECHNICAL_AUDIT.md` and `FEATURE_INVENTORY.md` but NOT registered in `app/main.py` — code exists in `app/routes/capital_flow.py` (not found in current routes dir)
2. **Realtime Ops Router**: Referenced in audits but NOT registered in `app/main.py` — code may exist in `app/routes/realtime_ops.py` (not found)
3. **Gateway Prefix**: `/v1` (no `/api` prefix) — inconsistent with other routers
4. **Anima Accounts Triple Registration**: Same endpoints registered under `/api/auth`, `/api/accounts`, `/api/anima/accounts` — intentional aliasing
5. **Love Lab Unlock**: Uses password "1997" default — security concern
6. **Pet World User ID**: Uses hardcoded `"default_caretaker"` — no real auth integration
7. **Battle Pets Guest ID**: Uses `guest_id` query param — no auth integration

---

## 15. Next Actions

- [ ] Map each endpoint to frontend API client calls
- [ ] Verify request/response schema alignment
- [ ] Test each endpoint with valid/invalid inputs
- [ ] Document WebSocket message protocols
- [ ] Create FEATURE_TRACEABILITY_MATRIX.md