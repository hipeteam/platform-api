# Feature Inventory — FastAPI Backend

**Repository:** `C:\Projects\dev-tool-platform\platform-api`
**Audit date:** 2026-11-12
**Status:** Facts derived from source code; UNKNOWNS marked explicitly.
**Legend:** `Status` = Implemented / Partial / Planned / Not Implemented. `Entry point` = route prefix or function. `Evidence` = file:line reference.

## 1. Version Management

| Feature | Status | Entry point | Functionality | Dependencies | Limitations | Evidence |
|---|---|---|---|---|---|---|
| Version registration | Implemented | `POST /api/versions` | Register Chrome extension versions | `app/services/version_service.py` | None identified | `app/routes/versions.py` |
| Version comparison | Implemented | `GET /api/versions/compare` | Compare two version strings | `app/services/version_service.py` | None identified | `app/routes/versions.py` |
| Version history | Implemented | `GET /api/versions` | List registered versions | `app/services/version_service.py` | None identified | `app/routes/versions.py` |
| Version download URL | Implemented | `GET /api/versions/{id}/download` | Resolve download URL | `app/services/version_service.py` | Depends on storage backend | `app/routes/versions.py` |
| Google Drive sync | Partial | `app/services/google_drive_service.py` | Sync versions to Google Drive | google-api-python-client | Not wired to routes | `app/services/google_drive_service.py` |

## 2. Capital Flow Radar

| Feature | Status | Entry point | Functionality | Dependencies | Limitations | Evidence |
|---|---|---|---|---|---|---|
| Read-only catalog | Implemented | `GET /api/capital-flow/catalog` | List available data sources | `app/integrations/capital_flow/catalog.py` | Read-only, no writes | `app/routes/capital_flow.py` |
| Data source connectors | Partial | `app/integrations/capital_flow/connectors/` | SourceConnector protocol implementations | `app/integrations/capital_flow/base.py` | No live sources configured | `app/integrations/capital_flow/connectors/` |
| HTTP client | Implemented | `app/integrations/capital_flow/http.py` | HTTPS-only allowlisted client | None | Allowlist only, no arbitrary hosts | `app/integrations/capital_flow/http.py:1` |
| Raw artifact storage | Implemented | `app/integrations/capital_flow/storage.py` | Store raw payloads with path traversal protection | None | Local filesystem only | `app/integrations/capital_flow/storage.py` |
| Persistence service | Implemented | `app/services/capital_flow_persistence.py` | CRUD for observations, datasets, series | SQLAlchemy models | Read-only via fixtures | `app/services/capital_flow_persistence.py` |
| Calculation engine | Implemented | `app/services/capital_flow_calculation.py` | Derive metrics from observations | `capital_flow_persistence` models | No authoritative production data | `app/services/capital_flow_calculation.py` |
| Mappings | Implemented | `app/services/capital_flow_mappings.py` | Concept-to-source mappings | None | Static mappings only | `app/services/capital_flow_mappings.py` |
| Methods | Implemented | `app/services/capital_flow_methods.py` | Method versioning for calculations | None | Read-only | `app/services/capital_flow_methods.py` |
| Research service | Implemented | `app/services/capital_flow_research.py` | Research query assembly | `capital_flow_persistence` | No live ingestion | `app/services/capital_flow_research.py` |
| Scheduler | Implemented | `app/services/capital_flow_scheduler.py` | Scheduled research jobs | None | Not connected to live sources | `app/services/capital_flow_scheduler.py` |

## 3. AI Hub Gateway

| Feature | Status | Entry point | Functionality | Dependencies | Limitations | Evidence |
|---|---|---|---|---|---|---|
| Identity verification | Partial | `app/services/ai_hub/security.py` | `require_identity` dependency, bearer token | `AdminSessionVerifier`, `UnconfiguredIdentityVerifier` | Fail-closed (503) until OIDC/JWT configured | `app/services/ai_hub/security.py` |
| Admin sessions | Implemented | `POST /api/auth/login` | Shared password login; admin login also provisions the AI Hub workspace and bearer session | `AdminSessionVerifier`, `system_users` | Dev-only default admin; prod requires seeded admin | `app/services/auth_service.py`, `app/routes/auth.py` |
| Workspace membership | Implemented | `app/services/ai_hub/workspaces.py` | Resolve identity, require membership/role | `UserIdentity`, `Workspace`, `WorkspaceMembership` | Auto-grants owner role to admins | `app/services/ai_hub/workspaces.py` |
| Provider accounts | Implemented | `app/models/ai_hub.py` | ProviderAccount, CredentialReference, RoutingPolicy | SQLAlchemy | No UI for account management | `app/models/ai_hub.py` |
| Account routing | Implemented | `app/services/ai_hub/routing.py` | Select account by policy, manual override, health | `PolicyDecision`, `account_health` | Manual mode requires explicit selection | `app/services/ai_hub/routing.py` |
| Policy evaluation | Implemented | `app/services/ai_hub/policy.py` | ALLOW/BLOCK/MANUAL_REQUIRED/UNKNOWN decisions | `AccountHealthState` | Fallback is opt-in only | `app/services/ai_hub/policy.py` |
| Request execution | Implemented | `app/services/ai_hub/orchestration.py` | Execute AI request with retry + timeout | ProviderAdapter, SecretProvider | Secret provider unconfigured in dev | `app/services/ai_hub/orchestration.py` |
| Provider adapters | Implemented | `app/services/ai_hub/providers/` | Contract, service, registry for LLM providers | httpx/httpx-compatible | No live provider credentials | `app/services/ai_hub/providers/` |
| Gateway API keys | Implemented | `app/services/ai_hub/gateway_keys.py` | `aikh_*` prefixed keys, SHA-256 hashed | None | Key management via API only | `app/services/ai_hub/gateway_keys.py` |
| Usage tracking | Implemented | `app/services/ai_hub/usage.py` | UsageEvent recording, listing, normalization | `UsageEvent` model | No external usage source adapters | `app/services/ai_hub/usage.py` |
| Platform quota resets | Implemented | `app/services/ai_hub/platform_quota_resets.py` | Manual platform-level quota reset records | `PlatformQuotaReset` model | Manual entry only | `app/services/ai_hub/platform_quota_resets.py` |
| Jobs state machine | Implemented | `app/services/ai_hub/jobs.py` | QUEUED/RUNNING/COMPLETED/FAILED/CANCELLED | In-memory only | Not persisted | `app/services/ai_hub/jobs.py` |
| Chat/completions | Partial | `app/routes/gateway.py` | `/v1/chat/completions` proxy | Provider adapters | Auth not fully enforced | `app/routes/gateway.py` |

## 4. Faction Survival (Realtime Game)

| Feature | Status | Entry point | Functionality | Dependencies | Limitations | Evidence |
|---|---|---|---|---|---|---|
| Ticket issuance | Implemented | `POST /api/faction-survival/ticket` | Single-use WebSocket access ticket | `faction_survival_ticket_secret` | Ticket nonce validated once | `app/routes/faction_survival.py` |
| Ticket validation | Implemented | `app/services/faction_survival/tickets.py` | Persisted nonce validator | SQLAlchemy session | Single-use only | `app/services/faction_survival/tickets.py` |
| WebSocket lobby | Implemented | `WS /api/faction-survival/ws/*` | Real-time lobby connection | `FactionSurvivalRoomManager` | In-process room manager | `app/routes/faction_survival.py` |
| Game tick loop | Implemented | `app/main.py:_run_faction_survival_ticks` | 30 Hz game tick | `FactionSurvivalRoomManager` | Single instance, no distribution | `app/main.py:198` |
| Room manager | Implemented | `app/services/faction_survival/room_manager.py` | Room lifecycle, player state | None | In-memory rooms | `app/services/faction_survival/room_manager.py` |
| Combat rules | Implemented | `app/services/faction_survival/combat_rules.py` | Combat resolution logic | None | Pure function, testable | `app/services/faction_survival/combat_rules.py` |
| Inventory | Implemented | `app/services/faction_survival/inventory.py` | Player inventory management | None | In-memory | `app/services/faction_survival/inventory.py` |
| Engine | Implemented | `app/services/faction_survival/engine.py` | Game engine orchestration | room_manager, inventory | Single-process | `app/services/faction_survival/engine.py` |
| Lobby | Implemented | `app/services/faction_survival/lobby.py` | Lobby state management | None | In-memory | `app/services/faction_survival/lobby.py` |

## 5. Battle Pets

| Feature | Status | Entry point | Functionality | Dependencies | Limitations | Evidence |
|---|---|---|---|---|---|---|
| PvP lobby WebSocket | Implemented | `WS /api/battle-pets/ws/pvp/lobby` | Real-time PvP lobby | Faction Survival room manager | Shared with faction survival | `app/routes/battle_pets.py` |
| Pet management | Implemented | `GET/POST /api/battle-pets/*` | CRUD for battle pets | `battle_pet` model | None identified | `app/routes/battle_pets.py` |

## 6. Pet World

| Feature | Status | Entry point | Functionality | Dependencies | Limitations | Evidence |
|---|---|---|---|---|---|---|
| Pet engine | Implemented | `app/services/pet_world/engine.py` | Pet world game engine | None | In-memory | `app/services/pet_world/engine.py` |
| Battle engine | Implemented | `app/services/pet_world/battle_engine.py` | Battle resolution (shared with Slither) | None | Pure logic | `app/services/pet_world/battle_engine.py` |

## 7. Slither Arena

| Feature | Status | Entry point | Functionality | Dependencies | Limitations | Evidence |
|---|---|---|---|---|---|---|
| Leaderboards | Implemented | `GET /api/slither/leaderboards` | Arena leaderboard rankings | `slither_arena` model | None identified | `app/routes/slither_arena.py` |
| WebSocket | Implemented | `WS /api/slither/ws/*` | Real-time arena connection | None | CORS-tested for WebSocket origins | `app/routes/slither_arena.py` |

## 8. Love Lab

| Feature | Status | Entry point | Functionality | Dependencies | Limitations | Evidence |
|---|---|---|---|---|---|---|
| Security module | Implemented | `app/services/love_lab/security.py` | Authentication/authorization helpers | None | Default password "1997" with default salt | `app/services/love_lab/security.py` |
| Pet management | Implemented | `GET/POST /api/love-lab/*` | Love pet CRUD | `love_pet` model | None identified | `app/routes/love_lab.py` |

## 9. Anima Accounts

| Feature | Status | Entry point | Functionality | Dependencies | Limitations | Evidence |
|---|---|---|---|---|---|---|
| Auth routes | Implemented | `/api/anima/accounts/auth/*` | Login, logout, token refresh | `system_users`, `system_user_passwords` | None identified | `app/routes/anima_accounts.py` |
| Account routes | Implemented | `/api/anima/accounts/accounts/*` | Account CRUD | `anima_account` model | None identified | `app/routes/anima_accounts.py` |
| OTP/password reset | Implemented | `app/services/password_reset_otp.py`, `otp_email.py` | OTP-based password reset | Email service | Email provider not configured | `app/services/password_reset_otp.py` |
| Save guard | Implemented | `app/services/anima_save_guard.py` | Save integrity protection | None | None identified | `app/services/anima_save_guard.py` |

## 10. Realtime Scheduler / Admin

| Feature | Status | Entry point | Functionality | Dependencies | Limitations | Evidence |
|---|---|---|---|---|---|---|
| Scheduler wake | Implemented | `POST /api/scheduler/event-wake` | Authenticated scheduler event trigger | `RealtimeScheduler`, `SCHEDULER_SECRET` | Requires strong secret in production | `app/routes/realtime_ops.py` |
| Scheduler status | Implemented | `GET /api/scheduler/*` | Scheduler health/status | `RealtimeScheduler` | None identified | `app/routes/realtime_ops.py` |
| System users | Implemented | `app/services/system_users.py` | User CRUD, admin creation | `system_user` model | None identified | `app/services/system_users.py` |
| System user passwords | Implemented | `app/services/system_user_passwords.py` | Password hashing, verification | bcrypt/argon2 via passlib | None identified | `app/services/system_user_passwords.py` |

## 11. Cross-Cutting Features

| Feature | Status | Entry point | Functionality | Dependencies | Limitations | Evidence |
|---|---|---|---|---|---|---|
| CORS configuration | Implemented | `app/config/cors.py` | Origin allowlist, normalization, wildcard rejection | None | Strict allowlist only | `app/config/cors.py` |
| Rate limiting | Implemented | `app/security.py` | In-memory per-process rate limit | None | Not shared across workers | `app/security.py` |
| Observability | Implemented | `app/observability.py` | JSON logging, Counter, Timer metrics | None | In-memory metrics only | `app/observability.py` |
| Security headers | Implemented | `app/main.py:140-154` | X-Request-ID, nosniff, DENY, CSP | None | None identified | `app/main.py` |
| Request body limit | Implemented | `app/main.py:144-148` | MAX_REQUEST_BODY_BYTES enforcement | Settings | 413 response | `app/main.py` |
| Health check | Implemented | `GET /api/health` | Service status | None | None | `app/main.py:180` |
| Readiness check | Implemented | `GET /api/ready` | DB connectivity + migration version | `alembic_version` table | 503 if migration behind | `app/main.py:184` |
| Database session | Implemented | `app/database/session.py` | SQLAlchemy engine, SessionLocal, get_db | SQLAlchemy 2.0+ | SQLite default, postgres optional | `app/database/session.py` |
| Alembic migrations | Implemented | `alembic/versions/` | 5 migrations (initial, seed, AI Hub, password reset, faction survival) | SQLAlchemy | No downgrade tests identified | `alembic/versions/` |

## 12. Coverage Assessment (test files)

| Test file | Domains covered | Coverage notes |
|---|---|---|
| test_versions_api.py | Version Management | API contract tests |
| test_users_and_quotas_api.py | AI Hub, System Users | Auth + quota API |
| test_system_users.py | System Users | User CRUD |
| test_slither_arena_api.py | Slither Arena | Leaderboard API |
| test_realtime_scheduler.py | Realtime Scheduler | Wake/status endpoints |
| test_realtime_ops.py | Realtime Ops | Operations |
| test_production_settings.py | Configuration | Production validation |
| test_opencode_gateway_contract.py | AI Hub Gateway | Gateway contract |
| test_observability.py | Observability | Logging/metrics |
| test_love_and_pet_api.py | Love Lab, Pet World | Pet APIs |
| test_live_sources.py | Capital Flow | Live source connectors |
| test_ingestion_connectors.py | Capital Flow | Connector ingestion |
| test_forgot_password.py | Anima Accounts | Password reset |
| test_faction_survival_websocket.py | Faction Survival | WebSocket connections |
| test_faction_survival_ticket.py | Faction Survival | Ticket lifecycle |
| test_faction_survival_runtime.py | Faction Survival | Game engine runtime |
| test_faction_survival_inventory.py | Faction Survival | Inventory |
| test_faction_survival_combat_rules.py | Faction Survival | Combat logic |
| test_database_reset_migration.py | Database | Migration reset |
| test_cors.py | CORS, WebSocket CORS | Origin validation |
| test_capital_flow_security.py | Capital Flow | Path traversal, HTTP client |
| test_capital_flow_scheduler.py | Capital Flow | Scheduler |
| test_capital_flow_research_persistence.py | Capital Flow | Research persistence |
| test_capital_flow_research.py | Capital Flow | Research service |
| test_capital_flow_persistence_service.py | Capital Flow | Persistence CRUD |
| test_ai_hub_security_boundary.py | AI Hub | Identity dependency, fail-closed |
| test_ai_hub_admin_auth.py | AI Hub | Admin login/logout, workspace membership |

**Coverage gaps (UNKNOWN — test contents not fully read):**
- No test files found for: `battle_pets` routes beyond faction survival shared, `pet_world` engine directly, `anima_save_guard`, `google_drive_service`, `platform_quota_resets` API, `jobs` state machine, `gateway` chat endpoints beyond contract test.
- Migration downgrade behavior not explicitly tested (test_database_reset_migration.py exists but content not fully reviewed).

## 13. Integration Points

| Integration | Direction | Status | Notes |
|---|---|---|---|
| Google Drive | Outbound | Partial | `google_drive_service.py` exists, not wired to routes |
| External data sources (Capital Flow) | Outbound | Partial | Connector infrastructure exists, no live sources configured |
| LLM providers (AI Hub) | Outbound | Partial | Provider adapters exist, no credentials configured |
| Email (password reset) | Outbound | Not configured | `otp_email.py` exists, provider not wired |
| Frontend (React/Vite) | Inbound | Active | CORS allows localhost:3000, vercel.app domains |
| GitHub Actions scheduler | Inbound | Planned | `/api/scheduler/event-wake` with `SCHEDULER_SECRET` |
