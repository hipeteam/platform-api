# Feature Traceability Matrix — DevNexus Application

**Repository:** `C:\laragon\www\platform-api` (backend), `C:\laragon\www\platform-web` (frontend)
**Audit date:** 2026-11-13
**Purpose:** Map every feature through the complete execution path: Frontend Page → Component → Frontend Function → API Endpoint → Backend Function → Service → Repository → Database/External Service → Final UI Result

**Legend:**
- ✅ VERIFIED: Complete traceability confirmed
- 🔄 PARTIAL: Some links missing or unconfirmed
- ❓ UNKNOWN: Not yet traced
- ⛔ BLOCKED: Cannot test (missing config, credentials, etc.)
- 📝 DOCUMENTED: Traceability documented but not runtime tested

---

## 1. Version Management (Chrome Extension Updates)

| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| ExtensionHubPage | ExtensionHubPage | `getVersions()` | `GET /api/versions` | `list_versions` | `VersionService.get_versions` | `Version` table | 📝 |
| ExtensionHubPage | ExtensionHubPage | `fetchLatest()` | `GET /api/versions/latest` | `get_latest_version` | `VersionService.get_latest_version` | `Version` table | 📝 |
| ExtensionHubPage | ExtensionHubPage | `compareVersion()` | `POST /api/versions/compare` | `compare_version` | `VersionService.compare_with_latest` | `Version` table | 📝 |
| Backlog2RedminePage | Backlog2RedminePage | `getVersions()` | `GET /api/versions` | `list_versions` | `VersionService.get_versions` | `Version` table | 📝 |
| Backlog2RedminePage | Backlog2RedminePage | `compareVersion()` | `POST /api/versions/compare` | `compare_version` | `VersionService.compare_with_latest` | `Version` table | 📝 |
| Admin (AI Hub) | — | — | `POST /api/versions` | `create_version` | `VersionService.create_version` | `Version` table | 📝 |
| Admin (AI Hub) | — | — | `GET /api/versions/{id}/download` | `get_download_info` | `VersionService.get_download_info` | `Version` table | 📝 |

**Notes:** Frontend uses `src/services/api.ts` for all version calls. Google Drive sync exists in `google_drive_service.py` but not wired to routes.

---

## 2. AI Hub Administration

### 2.1 Authentication & Session
| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| AiHubLoginPage | AiHubLoginPage | `handleLogin()` | `POST /api/auth/login` | `unified_login` | `auth_service.login_user` + `AdminSessionVerifier.issue` | `system_users`, `admin_sessions` | 📝 |
| All AI Hub pages | ProtectedAiHubRoute | `refreshAuthSession()` | `POST /api/auth/refresh` | `refresh_session` | `AdminSessionVerifier.refresh` | `admin_sessions` | 📝 |
| All AI Hub pages | ProtectedAiHubRoute | — | `POST /api/ai-hub/auth/logout` | `logout` | `AdminSessionVerifier.revoke` | `admin_sessions` | 📝 |
| All AI Hub pages | useAuth hook | — | `GET /api/ai-hub/auth/me` | `current_identity` | `require_identity` | `admin_sessions` | 📝 |

### 2.2 Dashboard & Summary
| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| AiHubDashboardPage | AiHubDashboardPage | `fetchSummary()` | `GET /api/ai-hub/summary` | `summary` | Direct DB queries | `Provider`, `ProviderAccount`, `UsageEvent`, `GatewayApiKey` | 📝 |

### 2.3 Providers Management
| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| AiHubProvidersPage | AiHubProvidersPage | `fetchProviders()` | `GET /api/ai-hub/providers` | `providers` | Direct DB query | `Provider` table | 📝 |

### 2.4 Accounts Management
| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| AiHubAccountsPage | AiHubAccountsPage | `fetchAccounts()` | `GET /api/ai-hub/accounts` | `accounts` | Direct DB queries | `ProviderAccount`, `CredentialReference` | 📝 |
| AiHubAccountsPage | AiHubAccountsPage | `createAccount()` | `POST /api/ai-hub/accounts` | `create_account` | Direct DB + `CredentialReference` | `ProviderAccount`, `CredentialReference` | 📝 |

### 2.5 Usage Analytics
| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| AiHubUsagePage | AiHubUsagePage | `fetchUsage()` | `GET /api/ai-hub/usage` | `usage_history` | `usage.list_usage` | `UsageEvent` table | 📝 |

### 2.6 Routing Policies
| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| AiHubRoutingPage | AiHubRoutingPage | `fetchPolicies()` | `GET /api/ai-hub/routing` | `routing_policies` | Direct DB query | `RoutingPolicy` table | 📝 |
| AiHubRoutingPage | AiHubRoutingPage | `savePolicy()` | `PUT /api/ai-hub/routing` | `set_routing_policy` | Direct DB upsert | `RoutingPolicy` table | 📝 |

### 2.7 Activity Log
| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| AiHubActivityPage | AiHubActivityPage | `fetchActivity()` | `GET /api/ai-hub/activity` | `activity` | Direct DB query | `ActivityEvent` table | 📝 |

### 2.8 Gateway Keys
| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| AiHubGatewayKeysPage | AiHubGatewayKeysPage | `createKey()` | `POST /api/ai-hub/gateway-keys` | `create_gateway_key_api` | `gateway_keys.create_gateway_key` | `GatewayApiKey` table | 📝 |

### 2.9 User Management (Admin)
| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| AiHubUsersPage | AiHubUsersPage | `fetchUsers()` | `GET /api/ai-hub/users` | `list_users` | Direct DB + `UserCloudSave` join | `User`, `Role`, `UserCloudSave` | 📝 |
| AiHubUsersPage | AiHubUsersPage | `createUser()` | `POST /api/ai-hub/users` | `create_user` | `system_user_passwords.hash_password` | `User` table | 📝 |
| AiHubUsersPage | AiHubUsersPage | `updateUser()` | `PATCH /api/ai-hub/users/{id}` | `update_user` | Direct DB + session revocation | `User` table | 📝 |
| AiHubUsersPage | AiHubUsersPage | `deleteUser()` | `DELETE /api/ai-hub/users/{id}` | `delete_user` | Direct DB | `User`, `UserCloudSave` | 📝 |
| AiHubUsersPage | AiHubUsersPage | `resetGame()` | `POST /api/ai-hub/users/{id}/reset-game` | `reset_user_game` | Direct DB | `UserCloudSave` | 📝 |

### 2.10 Platform Quota Resets
| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| PlatformQuotaResetsPage | PlatformQuotaResetsPage | `fetchResets()` | `GET /api/ai-hub/platform-quota-resets` | `platform_quota_resets` | `platform_quota_resets.list_platform_quota_resets` | `PlatformQuotaReset` table | 📝 |
| PlatformQuotaResetsPage | PlatformQuotaResetsPage | `saveReset()` | `PUT /api/ai-hub/platform-quota-resets/{key}` | `set_platform_quota_reset` | `platform_quota_resets.save_platform_quota_reset` | `PlatformQuotaReset` table | 📝 |

### 2.11 User Quotas (Codex, Antigravity, Cursor)
| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| PlatformQuotaResetsPage | PlatformQuotaResetsPage | `fetchQuotas()` | `GET /api/ai-hub/user-quotas` | `list_user_quotas` | Direct DB query | `UserQuotaRecord` table | 📝 |
| PlatformQuotaResetsPage | PlatformQuotaResetsPage | `createQuota()` | `POST /api/ai-hub/user-quotas` | `create_user_quota` | Direct DB + `_apply_quota_values` | `UserQuotaRecord` table | 📝 |
| PlatformQuotaResetsPage | PlatformQuotaResetsPage | `updateQuota()` | `PUT /api/ai-hub/user-quotas/{id}` | `update_user_quota` | Direct DB + `_apply_quota_values` | `UserQuotaRecord` table | 📝 |
| PlatformQuotaResetsPage | PlatformQuotaResetsPage | `deleteQuota()` | `DELETE /api/ai-hub/user-quotas/{id}` | `delete_user_quota` | Direct DB | `UserQuotaRecord` table | 📝 |
| PlatformQuotaResetsPage | PlatformQuotaResetsPage | `createAgentToken()` | `POST /api/ai-hub/user-quotas/{id}/agent-token` | `create_user_quota_agent_token` | `hashlib.sha256` token hashing | `UserQuotaAgent` table | 📝 |
| PlatformQuotaResetsPage | PlatformQuotaResetsPage | `revokeAgentToken()` | `DELETE /api/ai-hub/user-quotas/{id}/agent-token` | `revoke_user_quota_agent_token` | Direct DB | `UserQuotaAgent` table | 📝 |
| — (Agent) | — | — | `POST /api/ai-hub/quota-agent/sync` | `sync_quota_agent` | `_normalize_quota_windows` + DB update | `UserQuotaRecord`, `UserQuotaAgent` | 📝 |
| PlatformQuotaResetsPage | PlatformQuotaResetsPage | `passiveSync()` | `POST /api/ai-hub/user-quotas/passive-sync` | `passive_sync_user_quota` | Direct DB | `UserQuotaRecord` table | 📝 |
| PlatformQuotaResetsPage | PlatformQuotaResetsPage | `rolloverResets()` | `POST /api/ai-hub/user-quotas/rollover-resets` | `rollover_user_quota_resets` | `calculate_default_reset_at` + DB update | `UserQuotaRecord` table | 📝 |

---

## 3. AI Gateway (LLM Proxy)

| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database/External | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|-------------------|--------|
| — (External clients) | — | — | `GET /v1/models` | `models` | `ProviderRegistry` + DB | `Provider` table | 📝 |
| — (External clients) | — | — | `POST /v1/chat/completions` | `chat_completions` | `orchestration.execute_request` → Provider adapters | `ProviderAccount`, `CredentialReference`, LLM APIs | ⛔ No credentials |

**Notes:** Gateway uses API key auth (`aikh_*`), not session cookies. Provider adapters exist for OpenAI, Anthropic, etc. but no live credentials configured.

---

## 4. Love Lab

### 4.1 Admin Authentication
| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| LoveLabDashboard | LoveLabLockScreen | `handleUnlock()` | `POST /api/love-lab/unlock` | `unlock_love_lab` | `auth_service.login_user` + `AdminSessionVerifier.issue` | `system_users`, `admin_sessions` | 📝 |
| LoveLabDashboard | LoveLabLockScreen | `handleLock()` | `POST /api/love-lab/lock` | `lock_love_lab` | `AdminSessionVerifier.revoke` | `admin_sessions` | 📝 |
| LoveLabDashboard | LoveLabLockScreen | `checkSession()` | `GET /api/love-lab/session` | `check_session` | `require_love_lab_session` | `admin_sessions` | 📝 |

### 4.2 Experience Management (Admin)
| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| LoveLabDashboard | LoveLabDashboard | `fetchExperiences()` | `GET /api/love-lab/experiences` | `list_experiences` | Direct DB query | `LoveExperience` table | 📝 |
| LoveLabDashboard | ConfessionBuilder | `createExperience()` | `POST /api/love-lab/experiences` | `create_experience` | `secrets.token_urlsafe` for slug | `LoveExperience` table | 📝 |
| LoveLabDashboard | ConfessionBuilder | `updateExperience()` | `PUT /api/love-lab/experiences/{id}` | `update_experience` | Direct DB update | `LoveExperience` table | 📝 |

### 4.3 Public Experience View
| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| PublicExperienceView | PublicExperienceView | `fetchExperience()` | `GET /api/love-lab/public/{slug}` | `get_public_experience` | Direct DB query + view_count increment | `LoveExperience` table | 📝 |
| PublicExperienceView | PublicExperienceView | `acceptExperience()` | `POST /api/love-lab/public/{slug}/accept` | `record_public_acceptance` | Direct DB update | `LoveExperience` table | 📝 |

---

## 5. Pet World (Virtual Pets)

| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| VirtualPetDashboard | VirtualPetDashboard | `fetchSpecies()` | `GET /api/pet-world/species` | `list_available_species` | `ensure_initial_species` seed | `PetSpeciesCatalog` table | 📝 |
| VirtualPetDashboard | VirtualPetDashboard | `fetchCollection()` | `GET /api/pet-world/collection` | `get_pet_collection` | `engine.evaluate_pet_state` | `UserPet` table | 📝 |
| VirtualPetDashboard | VirtualPetDashboard | `fetchMyPet()` | `GET /api/pet-world/my-pet` | `get_my_pet` | `engine.evaluate_pet_state` | `UserPet` table | 📝 |
| VirtualPetDashboard | VirtualPetDashboard | `adoptPet()` | `POST /api/pet-world/adopt` | `adopt_pet` | Direct DB insert | `UserPet` table | 📝 |
| VirtualPetDashboard | VirtualPetDashboard | `switchActive()` | `POST /api/pet-world/switch-active/{id}` | `switch_active_pet` | `engine.evaluate_pet_state` | `UserPet` table | 📝 |
| VirtualPetDashboard | VirtualPetDashboard | `performAction()` | `POST /api/pet-world/action` | `perform_pet_action` | `engine.evaluate_pet_state`, `check_and_apply_evolution` | `UserPet`, `UserPetActionLog` | 📝 |

**Notes:** Uses hardcoded `user_id="default_caretaker"` — no real auth integration. Pet state evaluation is deterministic time-based simulation.

---

## 6. Battle Pets (PvE & PvP)

### 6.1 Starters & Catalog
| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| GameHubPage / Battle UI | — | `fetchStarters()` | `GET /api/battle-pets/starters` | `list_starter_creatures` | `scripts.seed_battle_species` seed | `BattleSpeciesCatalog` table | 📝 |
| GameHubPage / Battle UI | — | `fetchCatalog()` | `GET /api/battle-pets/catalog` | `list_full_creature_catalog` | Direct DB query | `BattleSpeciesCatalog` table | 📝 |

### 6.2 Player Creatures
| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| Battle UI | — | `fetchMyCreatures()` | `GET /api/battle-pets/my-creatures` | `get_my_creatures` | Direct DB + `selectinload` | `PlayerCreature`, `BattleSpeciesCatalog` | 📝 |
| Battle UI | — | `adoptStarter()` | `POST /api/battle-pets/adopt-starter` | `adopt_starter` | Direct DB + `ensure_player_profile` | `PlayerCreature`, `SocialPlayerProfile` | 📝 |
| Battle UI | — | `trainCreature()` | `POST /api/battle-pets/train/{id}` | `train_creature` | Direct DB stat updates | `PlayerCreature` table | 📝 |
| Battle UI | — | `evolveCreature()` | `POST /api/battle-pets/evolve/{id}` | `evolve_creature` | Direct DB + evolution_line logic | `PlayerCreature` table | 📝 |

### 6.3 PvE Combat
| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| Battle UI | — | `startPvEBattle()` | `POST /api/battle-pets/battle/pve` | `start_pve_battle` | `pet_world.battle_engine.simulate_full_pve_battle` | `PlayerCreature`, `BattleRecord`, `SocialPlayerProfile` | 📝 |

### 6.4 Social Features
| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| Battle UI | — | `listTamers()` | `GET /api/battle-pets/social/tamers` | `list_other_tamers` | Direct DB + NPC fallback | `SocialPlayerProfile` table | 📝 |
| Battle UI | — | `socialInteract()` | `POST /api/battle-pets/social/interact` | `social_interact` | Direct DB updates | `SocialPlayerProfile` table | 📝 |

### 6.5 Realtime PvP (WebSocket)
| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| Battle UI | — | `getRealtimeTicket()` | `POST /api/battle-pets/realtime/ticket` | `generate_realtime_connection_ticket` | HMAC signing (`TICKET_SECRET`) | — (stateless ticket) | 📝 |
| Battle UI | — | `connectWebSocket()` | `WS /api/battle-pets/ws/pvp/lobby` | `battle_pets_websocket` | `BattlePetConnectionManager` | In-memory + `BattlePvpRating`, `BattlePvpMatch` | 📝 |

**Notes:** PvP uses `guest_id` query param for identity — no auth integration. Matchmaking is 3v3 with Elo-style rating.

---

## 7. Faction Survival (Realtime Game)

| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| FactionSurvivalPage | FactionSurvivalPage | `getTicket()` | `POST /api/realtime/games/faction-survival/ticket` | `generate_faction_survival_ticket` | `tickets.issue_ticket` | `FactionSurvivalTicketNonce` table | 📝 |
| FactionSurvivalPage | FactionSurvivalPage | `connectWebSocket()` | `WS /api/realtime/games/faction-survival/ws` | `faction_survival_websocket` | `FactionSurvivalRoomManager` + `tickets.validate_ticket` | In-memory rooms + `FactionSurvivalTicketNonce` | 📝 |

**Notes:** Ticket is single-use, 5-min TTL, bound to player/room. 30Hz game tick loop runs in `app/main.py` lifespan.

---

## 8. Slither Arena

### 8.1 REST Endpoints
| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| AnimaArenaPage (Slither tab) | — | `submitMatch()` | `POST /api/slither/record` | `submit_match_record` | `SlitherConnectionManager` + `SlitherAuthority` | `SlitherScoreRecord`, `SlitherPlayerCareer` | 📝 |
| AnimaArenaPage (Slither tab) | — | `fetchLeaderboard()` | `GET /api/slither/leaderboard` | `get_team_leaderboard` | Direct DB query | `SlitherPlayerCareer` table | 📝 |
| AnimaArenaPage (Slither tab) | — | `fetchCareer()` | `GET /api/slither/career/{name}` | `get_player_career` | Direct DB query | `SlitherPlayerCareer` table | 📝 |
| AnimaArenaPage (Slither tab) | — | `fetchOnline()` | `GET /api/slither/online` | `get_online_status` | `SlitherConnectionManager.rooms` | In-memory | 📝 |
| AnimaArenaPage (Slither tab) | — | `getTicket()` | `POST /api/slither/ticket` | `issue_slither_connection_ticket` | `slither_arena.tickets.issue_ticket` | `SlitherTicket` table | 📝 |

### 8.2 Realtime WebSocket
| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| AnimaArenaPage (Slither tab) | — | `connectWebSocket()` | `WS /api/slither/ws/{room_id}` | `slither_websocket_endpoint` | `SlitherConnectionManager` + `SlitherAuthority` + `tickets.validate_ticket` | In-memory + `SlitherTicket` table | 📝 |

**Notes:** 16 players/room max. Server-authoritative collision detection and death events.

---

## 9. Anima Accounts (Player Auth & Cloud Save)

| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| UserAccountPage / AnimaArenaPage | — | `register()` | `POST /api/anima/accounts/register` (or `/api/auth/register`) | `register_account` | `hash_password` + `issue_shared_session` | `AnimaPlayer` table | 📝 |
| UserAccountPage / AnimaArenaPage | — | `login()` | `POST /api/anima/accounts/login` (or `/api/auth/login`) | `unified_login` | `auth_service.login_user` + `AdminSessionVerifier.issue` | `AnimaPlayer`, `admin_sessions` | 📝 |
| UserAccountPage / AnimaArenaPage | — | `refresh()` | `POST /api/anima/accounts/refresh` (or `/api/auth/refresh`) | `refresh_player_session` | `AdminSessionVerifier.refresh` | `admin_sessions` | 📝 |
| UserAccountPage / AnimaArenaPage | — | `logout()` | `POST /api/anima/accounts/logout` (or `/api/auth/logout`) | `logout_session` | `AdminSessionVerifier.revoke` | `admin_sessions` | 📝 |
| UserAccountPage | — | `fetchProfile()` | `GET /api/anima/accounts/me` | `read_current_profile` | `require_player` → `to_player` | `AnimaPlayer`, `AnimaCloudSave` | 📝 |
| UserAccountPage | — | `updateProfile()` | `PATCH /api/anima/accounts/profile` | `update_profile` | Direct DB update | `AnimaPlayer` table | 📝 |
| UserAccountPage | — | `changePassword()` | `POST /api/anima/accounts/profile/change-password` | `change_password` | `verify_password` + `hash_password` | `AnimaPlayer` table | 📝 |
| UserAccountPage | — | `claimStarter()` | `POST /api/anima/accounts/claim-starter` | `claim_starter_pack` | Direct DB update | `AnimaPlayer` table | 📝 |
| UserAccountPage / AnimaArenaPage | — | `readSave()` | `GET /api/anima/accounts/save` | `read_save` | Direct DB query | `AnimaCloudSave` table | 📝 |
| UserAccountPage / AnimaArenaPage | — | `writeSave()` | `PUT /api/anima/accounts/save` | `write_save` | `anima_save_guard.guard_snapshot` + conditional UPDATE | `AnimaCloudSave` table | 📝 |
| — | — | `forgotPassword()` | `POST /api/anima/accounts/forgot-password` | `forgot_password` | `PasswordResetOtpService.create_otp` + `send_otp_email` | `PasswordResetOtp` table | 📝 |
| — | — | `resetPassword()` | `POST /api/anima/accounts/reset-password` | `reset_password` | `PasswordResetOtpService.verify_and_consume` + `hash_password` | `AnimaPlayer`, `PasswordResetOtp` | 📝 |

**Notes:** Three router aliases (`/api/auth`, `/api/accounts`, `/api/anima/accounts`) serve identical endpoints. Cloud save uses optimistic locking with `base_revision`.

---

## 10. Health & Observability

| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| — | — | `getHealth()` | `GET /api/health` | `health_check` | — | — | ✅ |
| — | — | — | `GET /api/ready` | `readiness_check` | DB connectivity + migration check | `alembic_version` table | ✅ |
| — | — | — | `GET /metrics` | `metrics_endpoint` | `metrics.get_registry().render_prometheus()` | In-memory | ✅ |

---

## 11. Capital Flow Radar (Not Wired)

| Frontend Page | Frontend Component | Frontend Function | API Endpoint | Backend Handler | Service | Database | Status |
|---------------|-------------------|-------------------|--------------|-----------------|---------|----------|--------|
| — | — | — | `GET /api/capital-flow/catalog` | Not registered | `capital_flow_persistence` | `DataSource`, `Dataset`, `Series`, `Observation` | ⛔ Router not registered |

**Notes:** Router exists in codebase but not included in `app/main.py`. Connector infrastructure exists but no live sources configured.

---

## 12. Traceability Summary by Feature

| Feature | Frontend Pages | Backend Endpoints | Database Tables | WebSocket | Status |
|---------|---------------|-------------------|-----------------|-----------|--------|
| Version Management | 2 | 6 | 1 | No | 📝 |
| AI Hub Admin | 8 | 27 | 10+ | No | 📝 |
| AI Gateway | 0 (external) | 2 | 3+ | No | ⛔ No creds |
| Love Lab | 2 | 6 | 1 | No | 📝 |
| Pet World | 1 | 6 | 3 | No | 📝 |
| Battle Pets | 1 (multi-tab) | 10 | 6 | Yes (1) | 📝 |
| Faction Survival | 1 | 1 | 1 | Yes (1) | 📝 |
| Slither Arena | 1 (tab) | 5 | 2 | Yes (1) | 📝 |
| Anima Accounts | 2 | 19 | 3 | No | 📝 |
| Health/Observability | 0 | 3 | 1 | No | ✅ |
| Capital Flow | 0 | 0 (not registered) | 4 | No | ⛔ |

---

## 13. Critical Gaps Requiring Verification

| Gap | Impact | Required Action |
|-----|--------|-----------------|
| Pet World `default_caretaker` hardcoded | No multi-user support | Integrate with Anima auth |
| Battle Pets `guest_id` query param | No auth, spoofable | Integrate with Anima auth |
| AI Hub identity fail-closed (503) | Admin features unusable | Configure OIDC/JWT |
| Love Lab default password "1997" | Security risk | Change default, enforce setup |
| Capital Flow router not registered | Feature inaccessible | Register in `app/main.py` |
| Gateway no live provider credentials | LLM proxy non-functional | Configure secrets |
| No standardized error envelope | Inconsistent FE error handling | Define error schema |
| Migration downgrade untested | Rollback risk | Add downgrade tests |

---

## 14. Next Steps for Verification

1. **Runtime E2E Tests**: Execute critical user workflows (login → create → verify DB)
2. **API Contract Tests**: Verify request/response schemas match between FE and BE
3. **WebSocket Tests**: Test real-time connections with valid tickets
4. **Auth Flow Tests**: Test login, refresh, logout, password reset
5. **Permission Tests**: Verify RBAC enforcement on admin endpoints
6. **Concurrency Tests**: Test cloud save optimistic locking, PvP matchmaking
7. **Performance Tests**: Measure API latency, WebSocket throughput
8. **Security Tests**: Verify CORS, rate limiting, input validation, secrets handling