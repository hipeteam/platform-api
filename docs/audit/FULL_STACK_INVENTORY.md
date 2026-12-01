# Full Stack Inventory — DevNexus Application

**Repository:** `C:\laragon\www\platform-api` (backend), `C:\laragon\www\platform-web` (frontend)
**Audit date:** 2026-11-13
**Status:** Facts derived from source code; UNKNOWNS marked explicitly.

---

## 1. Backend Inventory (FastAPI)

### 1.1 Application Entry Points
| File | Purpose |
|------|---------|
| `app/main.py` | FastAPI app factory, middleware, CORS, router registration, health checks, lifespan management |
| `run.py` | Production startup wrapper |
| `main.py` | Root-level import alias for `app.main:create_app` |

### 1.2 Registered Routers (from `app/main.py:289-300`)
| Router Module | Prefix | Tags | Description |
|---------------|--------|------|-------------|
| `versions.router` | `/api` | versions | Version management for Chrome extensions |
| `ai_hub.router` | `/api` | ai-hub | AI Hub admin, providers, accounts, usage, routing, gateway keys, user management, quotas |
| `gateway.router` | `/v1` | ai-gateway | AI Gateway chat/completions, models listing |
| `love_lab.router` | `/api` | Love Lab | Love Lab authentication, experience CRUD, public viewing |
| `pet_world.router` | `/api` | Virtual Pet World | Pet adoption, care actions, collection management |
| `battle_pets.router` | `/api` | Battle Pet World | Starters, catalog, PvE battles, social, realtime PvP WebSocket |
| `faction_survival.router` | `/api/realtime/games/faction-survival` | Faction Survival Realtime | Ticket issuance, WebSocket lobby |
| `slither_arena.router` | `/api/slither` | Slither Arena Online | Leaderboards, career, realtime WebSocket |
| `auth.router` | `/api` | auth | Unified login endpoint |
| `anima_accounts.auth_router` | `/api` | Auth | Anima player authentication |
| `anima_accounts.accounts_router` | `/api` | Accounts | Anima account management |
| `anima_accounts.router` | `/api` | Anima Accounts | Anima cloud saves |

### 1.3 Models (SQLAlchemy)
| Model File | Tables | Domain |
|------------|--------|--------|
| `app/models/version.py` | Version | Version management |
| `app/models/ai_hub.py` | UserIdentity, Workspace, WorkspaceMembership, Provider, ProviderAccount, CredentialReference, RoutingPolicy, ActivityEvent, UsageEvent, PlatformQuotaReset, GatewayApiKey, UserQuotaRecord, UserQuotaAgent | AI Hub |
| `app/models/battle_pet.py` | BattleSpeciesCatalog, PlayerCreature, BattleRecord, BattlePvpMatch, BattlePvpRating, SocialPlayerProfile | Battle Pets |
| `app/models/love_pet.py` | LoveExperience, LoveExperienceStatus, LoveExperienceType, PetSpeciesCatalog, PetStage, PetMood, PetActionType, UserPet, UserPetActionLog | Love Lab & Pet World |
| `app/models/slither_arena.py` | SlitherPlayerCareer, SlitherScoreRecord | Slither Arena |
| `app/models/anima_account.py` | AnimaPlayer, AnimaCloudSave | Anima Accounts |
| `app/models/system_user.py` | User, Role, RoleCode, UserCloudSave | System Users |
| `app/models/password_reset_token.py` | PasswordResetOtp | Password Reset |
| `app/models/faction_survival_ticket.py` | FactionSurvivalTicketNonce | Faction Survival |

### 1.4 Services (Business Logic)
| Service Directory | Key Modules |
|-------------------|-------------|
| `app/services/ai_hub/` | security, workspaces, orchestration, providers, routing, policy, gateway_keys, usage, platform_quota_resets, jobs |
| `app/services/faction_survival/` | room_manager, tickets, combat_rules, inventory, engine, lobby |
| `app/services/love_lab/` | security |
| `app/services/pet_world/` | engine, battle_engine |
| `app/services/slither_arena/` | tickets, slither_authority |
| `app/services/` (root) | version_service, google_drive_service, auth_service, system_users, system_user_passwords, otp_email, password_reset_otp, anima_save_guard, email_provider, smtp_email |

### 1.5 Database & Migrations
| Component | Details |
|-----------|---------|
| Engine/Session | `app/database/session.py` — SQLAlchemy 2.0, `SessionLocal`, `get_db` dependency |
| Migrations | `alembic/versions/` — 5 migrations (initial, seed, AI Hub admin sessions, password reset tokens, faction survival ticket nonces) |
| Migration Runner | `scripts/migrate.py` |

### 1.6 Configuration & Security
| File | Purpose |
|------|---------|
| `app/config/settings.py` | Environment-backed Settings (Pydantic BaseSettings) |
| `app/config/cors.py` | CORS origin parsing, normalization, validation |
| `app/security.py` | Rate limiting, request ID sanitization |
| `app/observability.py` | JSON logging, Counter, Timer metrics |
| `app/errors.py` | APIError, error codes |
| `app/feature_flags.py` | FeatureFlags from settings |
| `app/metrics.py` | Prometheus-compatible metrics registry |
| `app/deprecation.py` | API deprecation headers mechanism |

### 1.7 Scripts (Maintenance/Seed)
| Script | Purpose |
|--------|---------|
| `scripts/create_tables.py` | Create tables directly (dev) |
| `scripts/seed_versions.py` | Seed version data |
| `scripts/seed_battle_species.py` | Seed battle pet species |
| `scripts/migrate_to_github.py` | Migrate from Google Drive to GitHub |
| `generate_secrets.py` | Generate secure secrets |

### 1.8 Tests
| Test File | Domain |
|-----------|--------|
| `test_versions_api.py` | Version Management |
| `test_users_and_quotas_api.py` | AI Hub, System Users |
| `test_system_users.py` | System Users |
| `test_slither_arena_api.py` | Slither Arena |
| `test_realtime_scheduler.py` | Realtime Scheduler |
| `test_realtime_ops.py` | Realtime Ops |
| `test_production_settings.py` | Configuration |
| `test_opencode_gateway_contract.py` | AI Hub Gateway |
| `test_observability.py` | Observability |
| `test_love_and_pet_api.py` | Love Lab, Pet World |
| `test_live_sources.py` | Capital Flow |
| `test_ingestion_connectors.py` | Capital Flow |
| `test_forgot_password.py` | Anima Accounts |
| `test_faction_survival_websocket.py` | Faction Survival |
| `test_faction_survival_ticket.py` | Faction Survival |
| `test_faction_survival_runtime.py` | Faction Survival |
| `test_faction_survival_inventory.py` | Faction Survival |
| `test_faction_survival_combat_rules.py` | Faction Survival |
| `test_database_reset_migration.py` | Database |
| `test_cors.py` | CORS, WebSocket CORS |
| `test_capital_flow_security.py` | Capital Flow |
| `test_capital_flow_scheduler.py` | Capital Flow |
| `test_capital_flow_research_persistence.py` | Capital Flow |
| `test_capital_flow_research.py` | Capital Flow |
| `test_capital_flow_persistence_service.py` | Capital Flow |
| `test_ai_hub_security_boundary.py` | AI Hub |
| `test_ai_hub_admin_auth.py` | AI Hub |
| `test_security_regression.py` | Security |
| `test_email_provider.py` | Email |
| `test_batch5_observability_reliability.py` | Batch 5 |

---

## 2. Frontend Inventory (Vite + React + TypeScript + MUI)

### 2.1 Application Entry Points
| File | Purpose |
|------|---------|
| `src/main.tsx` | React entry point, providers, query client, theme |
| `src/App.tsx` | Application composition, providers |
| `src/routes/app-router.tsx` | React Router route definitions, lazy imports, route guards |
| `src/services/api.ts` | Axios API client, auth interceptors, token refresh |
| `src/lib/` | TanStack Query client, theme-mode context |
| `src/theme.ts` | MUI theme configuration |
| `vite.config.ts` | Vite config, aliases, dev proxy |

### 2.2 Pages (Route-Level Components)
| Page File | Route(s) | Feature |
|-----------|----------|---------|
| `DaylightPage` (lazy from `features/daylight`) | `/`, `/daylight` | Daylight landing |
| `ExtensionHubPage` | `/hub` | Extension hub |
| `GameHubPage` | `/games`, `/games/birdie-bash` | Game hub |
| `FactionSurvivalPage` | `/games/faction-survival` | Faction Survival game |
| `TableSchemaPage` | `/table-schema`, `/tablesnap` | Table schema viewer |
| `Backlog2RedminePage` | `/backlog2redmine` | Backlog2Redmine |
| `AnimaArenaPage` | `/anima-arena/*` (multiple sub-routes) | Anima Arena |
| `UserAccountPage` | `/account` | User account |
| `AiHubLoginPage` | `/admin/login` | AI Hub admin login |
| `AiHubDashboardPage` | `/admin/ai-hub` | AI Hub dashboard |
| `AiHubUsersPage` | `/admin/ai-hub/users` | AI Hub user management |
| `AiHubProvidersPage` | `/admin/ai-hub/providers` | AI Hub providers |
| `AiHubAccountsPage` | `/admin/ai-hub/accounts` | AI Hub accounts |
| `AiHubUsagePage` | `/admin/ai-hub/usage` | AI Hub usage |
| `AiHubRoutingPage` | `/admin/ai-hub/routing` | AI Hub routing |
| `AiHubActivityPage` | `/admin/ai-hub/activity` | AI Hub activity |
| `AiHubGatewayKeysPage` | `/admin/ai-hub/gateway-keys` | AI Hub gateway keys |
| `PlatformQuotaResetsPage` | `/admin/ai-hub/quota-resets` | Platform quota resets |
| `LoveLabDashboard` (via `ProtectedLoveLabRoute`) | `/love-lab` | Love Lab dashboard |
| `PublicExperienceView` | `/love-lab/view/:slug` | Public experience view |
| `RouteErrorPage` / `NotFoundPage` | Error routes | Error handling |

### 2.3 Feature Modules (src/features/)
| Feature | Pages | Components | Services | Types | Tests |
|---------|-------|------------|----------|-------|-------|
| `ai-hub` | 6 pages | components/ | api.ts, auth.ts, auth-context.tsx, workspace-context.tsx, quota-utils.ts | types.ts | api.test.ts, auth.test.ts, quota-reset.test.ts |
| `anima-arena` | (in AnimaArenaPage) | components/ | services/, api.ts | types/ | beast-combat.test.ts, gacha-rates.test.ts, guest-auth.test.ts, slither-*.test.ts, useAnimaRealtime.ts |
| `battle-pets` | (via GameHubPage) | | | | |
| `capital-flow` | | | | | |
| `daylight` | DaylightPage | components/background/, utility/ | services/ | types/ | |
| `faction-survival` | FactionSurvivalPage | components/, game/ | api/, services/, hooks/ | types/ | |
| `faction-survival-art-prototype` | ArtPrototypePage (dev only) | assets/ | | | |
| `faction-survival-hud-prototype` | HudPrototypePage (dev only) | | | | |
| `faction-survival-map-blockout` | MapBlockoutPage (dev only) | | | | |
| `game-hub` | GameHubPage | | | | |
| `love-lab` | LoveLabDashboard, PublicExperienceView | ConfessionBuilder, LoveLabLockScreen, MysteryGiftStudio, ShareExperienceModal, StoryStudio | | | love-lab-auth.test.ts |
| `pet-world` | (via VirtualPetDashboard) | components/, PetAvatar, VirtualPetDashboard | utils/ | types/ | pet-world.test.ts |
| `releases` | | | | | |

### 2.4 Shared Components
| Component | Purpose |
|-----------|---------|
| `Layout` | Main layout wrapper |
| `components/auth/` | Auth-related UI |
| `components/effects/` | Visual effects |
| `components/Layout/` | Layout components |

### 2.5 Services (Frontend API Clients)
| Service | Backend Endpoints |
|---------|-------------------|
| `src/services/api.ts` | `/api/versions*`, `/api/health`, auth refresh |
| `src/services/battlePetsApi.ts` | `/api/battle-pets/*` |
| `src/services/loveLabApi.ts` | `/api/love-lab/*` |
| `src/services/petWorldApi.ts` | `/api/pet-world/*` |
| `src/features/ai-hub/api.ts` | `/api/ai-hub/*` |
| `src/features/anima-arena/services/` | `/api/anima/accounts/*`, `/api/slither/*` |
| `src/features/faction-survival/services/` | `/api/realtime/games/faction-survival/*` |

### 2.6 Type Definitions
| File | Purpose |
|------|---------|
| `src/types/` | Shared API and domain types |
| `src/features/*/types/` | Feature-specific types |

### 2.7 Tests
| Test File | Domain |
|-----------|--------|
| `tests/` | Playwright E2E tests |
| `src/features/*/*.test.ts` | Unit/component tests (Vitest) |
| `playwright.config.ts` | Playwright configuration |

---

## 3. Infrastructure & Deployment

### 3.1 Docker
| File | Purpose |
|------|---------|
| `Dockerfile` | Backend container image |
| `docker-compose.yml` | Database + backend + scheduler services |

### 3.2 Environment
| File | Purpose |
|------|---------|
| `.env` | **Contains production Supabase credentials (security issue)** |
| `.env.example` | Template (no secrets) |
| `.env.production` | Production template |
| `.env.production.template` | Production template |

### 3.3 CI/CD
| File | Purpose |
|------|---------|
| `.github/workflows/` | GitHub Actions (not fully inspected) |
| `render.yaml` | Render deployment config |

### 3.4 Frontend Build/Deploy
| File | Purpose |
|------|---------|
| `vercel.json` | Vercel deployment config |
| `nginx.conf` | Nginx config for static hosting |
| `Dockerfile` | Frontend container |

---

## 4. Cross-Cutting Concerns

### 4.1 Authentication & Authorization
- **AI Hub Admin**: Session cookies + bearer tokens, `AdminSessionVerifier`, workspace membership + RBAC
- **Gateway API Keys**: `aikh_*` prefix, SHA-256 hashed
- **Anima Players**: Bearer tokens, `require_player` dependency
- **Love Lab**: Shared admin session (same as AI Hub)
- **Token Refresh**: Automatic via axios interceptors (frontend), `/auth/refresh` (backend)

### 4.2 Real-time / WebSocket
- **Faction Survival**: `/api/realtime/games/faction-survival/ws` — ticket-based auth, 30Hz tick loop
- **Battle Pets PvP**: `/api/battle-pets/ws/pvp/lobby` — HMAC tickets, 3v3 matchmaking
- **Slither Arena**: `/api/slither/ws/{room_id}` — ticket-based auth, 16 players/room

### 4.3 External Integrations
| Integration | Status | Notes |
|-------------|--------|-------|
| Google Drive | Partial | Service exists, not wired to routes |
| LLM Providers (AI Hub) | Partial | Adapters exist, no credentials configured |
| Email (Password Reset) | Implemented | SMTP provider, not configured in prod |
| GitHub (Version Sync) | Implemented | Migration from Google Drive complete |

---

## 5. Known Issues (from existing audits)

| # | Issue | Severity | Location |
|---|-------|----------|----------|
| 1 | `.env` contains production Supabase credentials | High | `.env:3` |
| 2 | AI Hub identity fail-closed (503) until OIDC/JWT configured | High | `app/services/ai_hub/security.py` |
| 3 | No formatter, linter, or type checker configured | Medium | `docs/ui-implementation-baseline.md` |
| 4 | In-memory rate limiting not distributed | Medium | `app/security.py` |
| 5 | No distributed cache (Redis, etc.) | Medium | N/A |
| 6 | Love Lab default password "1997" | Medium | `app/services/love_lab/security.py` |
| 7 | Inconsistent error handling | Low | Multiple service files |
| 8 | No standardized error envelope | Low | N/A |
| 9 | Migration downgrade not explicitly tested | Low | Test files |
| 10 | Capital Flow Radar read-only, no live ingestion | Medium | `app/integrations/capital_flow/` |

---

## 6. Inventory Completeness

| Category | Discovered | Documented | Status |
|----------|------------|------------|--------|
| Backend Routers | 13 | 13 | Complete |
| Backend Models | 10 files | 10 files | Complete |
| Backend Services | 7 dirs + root | 7 dirs + root | Complete |
| Frontend Pages | 20+ | 20+ | Complete |
| Frontend Features | 12 | 12 | Complete |
| API Endpoints | 100+ | See ROUTER_ENDPOINT_INVENTORY | In Progress |
| Database Tables | 20+ | See models | Complete |
| WebSocket Endpoints | 3 | 3 | Complete |
| Test Files | 30+ | 30+ | Complete |

---

## 7. Next Steps

1. Create `ROUTER_ENDPOINT_INVENTORY.md` with every endpoint mapped
2. Create `FRONTEND_PAGE_COMPONENT_INVENTORY.md` with every page/component mapped
3. Create `FEATURE_TRACEABILITY_MATRIX.md` mapping features end-to-end
4. Begin Phase 2: Frontend page-by-page audit
5. Begin Phase 4: Backend router/endpoint audit
6. Begin Phase 6: E2E functional testing