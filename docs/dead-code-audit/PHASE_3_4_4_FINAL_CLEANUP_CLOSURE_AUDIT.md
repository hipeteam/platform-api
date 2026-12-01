# Phase 3.4.4 – Final Cleanup Closure & Cross-Repository Consistency Audit

**Date:** 2026-11-12  
**Mode:** Read-only audit (no application cleanup). Narrow documentation correction to canonical roadmap: **not required** (roadmap already records `F001_RESOLVED` in §16.7 and is consistent with verified evidence).  
**Report path:** `platform-api/docs/dead-code-audit/PHASE_3_4_4_FINAL_CLEANUP_CLOSURE_AUDIT.md`

## 1. Executive summary

- **Application-level removal of the unified Money Capital / Capital Flow Radar domain is evidenced complete in active runtime/config/wiring within both repositories.** No `capital_flow*`/`CAPITAL_FLOW*`/Money Capital runtime references remain in backend `app/`, `alembic/env.py`, active `tests/`, active `scripts/`, `docker-compose.yml`, `README.md`, `docs/API_VERSIONING.md`, `.env.example`, or frontend `src/`, `package.json`, `vite.config.ts`, `index.html`. Router registration, active model initialization, settings, compose scheduler/raw-artifact wiring, and domain tests/scripts/modules show no active domain consumers.
- **Frontend contains no active implementation of the removed domain.** Only an intentional historical scope note remains in `platform-web/docs/ui-implementation-baseline.md:8`.
- **F-001 recovered and re-verified (narrow):** `tests/test_performance_regression.py` provides deterministic contract/sanity coverage for `GET /api/health`, `GET /api/ready` (200/503, `status`, `service`, `checks.database`), `GET /api/versions` (list), and `GET /api/battle-pets/starters` (5 starters incl. `ember_wolf`,`moss_golem`, required fields) with no `capital_flow_read_source`, no removed Capital Flow fixtures/services, and no external credentials/network calls. Strict micro-benchmark thresholds were not reintroduced. Narrow run: `tests/test_performance_regression.py tests/test_battle_pets_api.py tests/test_versions_api.py` → **13 passed** (pre-existing SQLAlchemy utcnow deprecation warnings).
- **Protected domains show no identified cleanup regression in inspected/targeted evidence:** Battle Pets, Version APIs, FastAPI realtime/WebSocket and World Boss wake endpoint (`POST /api/scheduler/event-wake`) remain registered/evidenced; prior 3.4.3.1 targeted passes for realtime ops/scheduler and Faction Survival runtime/inventory subset remain on record. Full protected-domain validation is incomplete.
- **Historical/Alembic references remain intentionally:** `docs/audit/*`, `docs/MCP_SKILLS_*`, `docs/dead-code-audit/*`, and `.pytest_cache` nodeids contain historical/audit references; Alembic versions contain **no** `capital_flow` references (history preserved, not rewritten). No destructive DB/schema/data retirement executed.
- **Valkey/auth async issues reported earlier remain unresolved-provenance and outside cleanup attribution.** Current working-tree state (`app/main.py` async readiness awaits `valkey_health_check()`, `app/routes/anima_accounts.py` async `issue_shared_session`/`AdminSessionVerifier.issue` awaits, `app/valkey_client.py` untracked async client) cannot be fully separated from pre-existing/concurrent uncommitted work without risking incorrect attribution. No Valkey/auth/session/ticket/middleware changes made.
- **Closure constraints remain:** external deployment/scheduler/secret/runbook/consumer/DB state unverified; backend full-suite, frontend build/lint/E2E, and DB retirement incomplete; extensive pre-existing/untracked worktree changes (including ongoing Faction Survival/Anima Arena frontend work) preserved.

**Final closure decision:** `APPLICATION_CLEANUP_CLOSED_WITH_EXTERNAL_ACTIONS`

## 2. Confirmed scope and user decisions

| Item | Status |
|---|---|
| Workspace / repos | Inspected only `C:\laragon\www\platform-api` and `C:\laragon\www\platform-web` (independent git repos). No sibling projects inspected. Workspace parent not assumed to be git. |
| Domain decision | Money Capital and Capital Flow Radar are the same unified domain; both authorized for application-level removal. No remaining application functionality treated as ACTIVE. |
| Historical/Alembic | Historical documentation and already-applied Alembic migration history preserved (not deleted/rewritten). |
| Database | Production database data/schema **not** destructively removed; no migrations run; no DB connection/modification performed. |
| Shared/protected domains | Preserved: Backlog2Redmine, AI Hub/AI Gateway, Love Lab, Pet World, Battle Pets, Anima Arena/auth, Faction Survival, Slither Arena, version APIs/GitHub release flow, FastAPI realtime/WebSocket, World Boss scheduling/wake. GoPet Online = historical name for active functionality (not retired). |
| F-001 | `F001_RESOLVED` (adapted recovery); verified in this audit by narrow rerun and test inspection. |
| Git operations | No staging, commits, reset, restore, clean, stash, or discard of worktree changes. |
| Audit boundary | Read-only except creation of this report. Canonical roadmap not modified (no demonstrated inconsistency requiring correction). |

## 3. Git baseline for both repositories

### 3.1 platform-api
- **Git root:** `C:/laragon/www/platform-api`
- **Branch:** `master`
- **HEAD:** `9244140b02537765d649bcd919ddbc0592838b7b` (`Add project configuration, dependencies, and comprehensive tests`)
- **Remote:** `origin https://github.com/conghiep1997/platform-api.git`
- **`git status --short` (observed):**
  - **Modified (tracked):** `.env.example`, `README.md`, `alembic/env.py`, `app/config/settings.py`, `app/main.py`, `app/models/__init__.py`, `app/observability.py`, `app/routes/ai_hub.py`, `app/routes/anima_accounts.py`, `app/routes/battle_pets.py`, `app/routes/love_lab.py`, `app/security.py`, `app/services/ai_hub/security.py`, `app/services/anima_save_guard.py`, `docker-compose.yml`, `docs/API_VERSIONING.md`, `docs/audit/OPTIMIZATION_ROADMAP.md`, `docs/audit/TECHNICAL_AUDIT.md`, `requirements.txt`, `scripts/backup_legacy_versions.py`, `tests/conftest.py`, `tests/test_ai_hub_admin_auth.py`, `tests/test_anima_accounts.py`, `tests/test_performance_regression.py`, `tests/test_production_settings.py`, `tests/test_security_regression.py`, `tests/test_users_and_quotas_api.py`
  - **Deleted (tracked):** `app/integrations/capital_flow/{__init__,base,catalog,connectors,http,storage}.py`, `app/models/capital_flow_persistence.py`, `app/routes/capital_flow.py`, `app/schemas/capital_flow.py`, `app/services/capital_flow{,_calculation,_mappings,_methods,_persistence,_read,_research,_scheduler}.py`, `scripts/{ingest_capital_flow,register_battle_router,run_database_e2e,schedule_capital_flow,seed_capital_flow_database}.py`, `tests/support/seed_capital_flow.py`, `tests/test_capital_flow_{catalog,database_read,mappings,methods,persistence,persistence_service,research,research_persistence,scheduler,security}.py`, `tests/test_ingestion_connectors.py`, `tests/test_live_sources.py`
  - **Untracked:** `app/{deprecation,feature_flags,metrics,valkey_client}.py`, `docs/MCP_SKILLS_IMPLEMENTATION_ROADMAP.md`, `docs/MCP_SKILLS_INTEGRATION_AUDIT.md`, `docs/MCP_SKILLS_INTEGRATION_REVIEW.md`, `docs/MCP_SKILLS_PHASE_4_PRE_IMPLEMENTATION_VALIDATION.md`, `docs/dead-code-audit/`, `test_output.txt`, `tests/test_batch5_observability_reliability.py`, `tests/test_pvp_4v4_battle.py`, `tests/test_valkey.py`

### 3.2 platform-web
- **Git root:** `C:/laragon/www/platform-web`
- **Branch:** `master`
- **HEAD:** `53b903242ef934490c34e25dcbee9888823fbdee` (`refactor: streamline Love Lab API authentication and session management`)
- **Remote:** `origin https://github.com/conghiep1997/platform-web.git`
- **`git status --short` (observed):** 28 modified + 28 untracked entries (56 total), primarily ongoing Faction Survival/Anima Arena docs, components, services, types, tests, pages, and related assets/matrix docs; `docs/ui-implementation-baseline.md` modified.

### 3.3 Provenance assessment (cleanup phases vs pre-existing/untracked)
| Area | Attribution | Evidence / confidence |
|---|---|---|
| Backend domain module/script/test deletions (capital_flow routes/services/models/schemas/integrations, domain scripts/support/tests, `test_ingestion_connectors.py`, `test_live_sources.py`) | **Clearly attributable to Phase 3.4.3 cleanup** | Matches 3.4.3 inventory/docs and `git status` `D` entries; no active runtime refs remain. |
| `scripts/register_battle_router.py` deletion | **Attributable to 3.4.3 cleanup action**, but **MIXED historical purpose** (Battle Pets registration helper with incidental stale capital_flow anchor) | HEAD script inspected previously; `app/main.py` already registers `battle_pets.router`; no runtime dependency. |
| `tests/test_performance_regression.py` modified/restored content | **Attributable to Phase 3.4.3.2 (F-001 recovery)** in current content; file was deleted in 3.4.3 | Current content is domain-decoupled contract/sanity tests; narrow rerun PASS. |
| Domain-removal hunks in `app/main.py`, `app/config/settings.py`, `app/models/__init__.py`, `alembic/env.py`, `tests/conftest.py`, `tests/test_production_settings.py`, `tests/test_security_regression.py`, `tests/test_batch5_observability_reliability.py` (untracked), `docker-compose.yml`, `README.md`, `docs/API_VERSIONING.md`, `scripts/backup_legacy_versions.py` | **Likely/partially attributable to 3.4.3** | Consistent with roadmap/3.4.3.1; active capital_flow wiring removed. |
| Concurrent non-domain changes in `app/main.py`, `app/config/settings.py`, `.env.example`, `docker-compose.yml`, `requirements.txt`, `app/observability.py`, `app/security.py`, `app/routes/ai_hub.py`, `app/routes/anima_accounts.py`, `app/routes/battle_pets.py`, `app/routes/love_lab.py`, `app/services/ai_hub/security.py`, `app/services/anima_save_guard.py`, tests/docs, and untracked `app/{deprecation,feature_flags,metrics,valkey_client}.py`, MCP docs, extra tests | **Pre-existing/overlapping/concurrent, not safely attributable to cleanup** | No cleanup-phase evidence tying to domain removal; includes Valkey/auth/observability/deps/feature work. |
| `docs/dead-code-audit/` (untracked dir) | **Phase 3.4.x audit artifacts created during audit phases** | Contains canonical roadmap and phase reports; preserved. |
| Frontend 56 modified/untracked entries (Faction Survival/Anima Arena, assets, docs) and `docs/ui-implementation-baseline.md` note | **Pre-existing/ongoing feature work + intentional domain-removal scope note** (baseline doc note attributable to 3.4.3) | Unrelated protected/active feature work dominates; domain note is historical/intentional. |

**Unresolved provenance:** exact line-level separation in overlapping files (`app/main.py`, `app/config/settings.py`, `docker-compose.yml`, shared tests, auth/security routes/services) between 3.4.3 cleanup hunks and concurrent user/uncommitted changes is **`UNRESOLVED`** from filesystem/git evidence alone. No worktree changes overwritten, reverted, staged, committed, or discarded.

## 4. Domain removal completeness

### 4.1 Search coverage
Searched both repositories for: `Money Capital`, `MoneyCapital`, `money-capital`, `capital_flow`, `capital-flow`, `Capital Flow Radar`, `CAPITAL_FLOW` (including hidden/no-ignore-vcs in sampled broad search). Targeted runtime-path searches performed in backend `app/`, `scripts/`, `alembic/`, active `tests/`, `docker-compose.yml`, `README.md`, `docs/API_VERSIONING.md`, `.env.example`; frontend `src/`, `package.json`, `vite.config.ts`, `index.html`, `docs/`. Alembic version scan for `capital_flow` returned no matches.

### 4.2 Remaining references classification
| Classification | Locations (representative) | Runtime impact | Action required |
|---|---|---|---|
| `ACTIVE_RUNTIME_REFERENCE` | **None found** in active backend/frontend runtime/config/wiring paths. | None evidenced. | **No.** |
| `ACTIVE_TEST_REFERENCE` | **None found** in active `tests/*.py` content for domain APIs/services/settings/fixtures. (Deleted domain tests removed.) `.pytest_cache/v/cache/nodeids` lists historical deleted test IDs. | None to test execution of current tree; cache is stale artifact. | **No file modification.** Cache may be cleaned by normal test tooling outside this audit if desired. |
| `HISTORICAL_DOCUMENTATION` | `docs/audit/PROJECT_OVERVIEW.md`, `FEATURE_INVENTORY.md`, `ARCHITECTURE_DIAGRAM.md`, `TECHNICAL_AUDIT.md`, `OPTIMIZATION_ROADMAP.md`; `docs/MCP_SKILLS_*` (tracked/untracked). | No runtime effect. | **No deletion.** Optional future doc hygiene only if approved. |
| `AUDIT_DOCUMENTATION` | `docs/dead-code-audit/PHASE_3_4_1_RECONCILIATION_REPORT.md`, `CONSOLIDATED_CLEANUP_ROADMAP.md`, `PHASE_3_4_3_1_POST_CLEANUP_SAFETY_VERIFICATION.md`, this report. | No runtime effect; intentional evidence. | **No.** |
| `ALEMBIC_MIGRATION_HISTORY` | **No `capital_flow` matches found in `alembic/versions/*`** by search. | N/A (history preserved). | **No rewrite/deletion.** |
| `GENERIC_TERM` | Frontend unrelated `money/capitalize` text in `src/features/daylight/*` quotes/UI and `src/features/pet-world/components/LivingHabitatStage.tsx` (`textTransform: 'capitalize'`). Not domain-related. | None. | **No.** |
| `EXTERNAL_CONFIGURATION_REFERENCE` | Not observable in repos; external envs/secrets/schedulers/runbooks/deployments may still reference removed domain. | Possible operational/runtime impact outside repos. | **External verification required.** |
| `UNEXPECTED_REFERENCE` | **None identified in active runtime/test source.** Historical/audit/cache references are expected per scope rules. | N/A | **No.** |

### 4.3 Unexpected references (detail)
| Path | Line/symbol | Why remains | Runtime effect | Action required |
|---|---|---|---|---|
| _None_ | — | — | — | — |

## 5. Backend consistency

### 5.1 Router and application registration
| Check | Evidence | Result |
|---|---|---|
| No Capital Flow router imported/registered | `rg` in `app/` and targeted checks in `app/main.py` show no `capital_flow` refs; `app/main.py` registers protected/active routers (incl. `battle_pets.router`, realtime ops/scheduler wiring present) | **PASS** |
| No Capital Flow model in active app model initialization | `app/models/__init__.py`, `alembic/env.py` show no `capital_flow` refs/imports | **PASS** |
| No removed domain services imported by active modules | No `capital_flow` refs in `app/`, active `scripts/`, active `tests/` | **PASS** |
| Startup does not require removed configuration | No `CAPITAL_FLOW_*` consumers in active runtime/config; compose has no capital-flow scheduler/raw-artifacts/envs | **PASS** (subject to external env cleanup) |

### 5.2 Database and Alembic
| Check | Evidence | Result |
|---|---|---|
| No removed domain model imported by active runtime initialization | `app/models/__init__.py`, `alembic/env.py` clean of domain refs | **PASS** |
| Historical migrations preserved / not rewritten | No migration files deleted/rewritten in this audit; `alembic/versions` has no `capital_flow` string matches (no hidden history added/needed) | **PASS (evidenced)** |
| Migration graph structurally consistent | Not executed (no DB connection/migration run); static scan shows no active model/env import breakage | **NOT_EXECUTED / no static inconsistency found** |
| No destructive schema migration executed in Phase 3.4.3 | Documented in roadmap/3.4.3.1; no DB ops performed | **PASS (by policy/evidence)** |

### 5.3 Scripts and scheduler
| Check | Evidence | Result |
|---|---|---|
| Capital Flow ingestion scripts inactive/removed | `scripts/ingest_capital_flow.py`, `schedule_capital_flow.py`, `seed_capital_flow_database.py`, `run_database_e2e.py` deleted; no active refs in `scripts/` | **PASS** |
| Capital Flow scheduler wiring removed | `docker-compose.yml` has no `scheduler` capital-flow service/raw-artifacts/`CAPITAL_FLOW_*`; no script refs | **PASS** |
| Docker Compose retains required backend/database services | Compose retains backend/database (and valkey additions in current worktree state); no evidence of required service removal | **PASS (source)** / **EXTERNAL_VERIFICATION_REQUIRED** (deploy parity) |
| World Boss FastAPI wake endpoint remains | `app/routes/realtime_ops.py`: `POST /api/scheduler/event-wake` with `SCHEDULER_SECRET` validation, scheduler status/admin/realtime wake routes present | **PASS** |
| FastAPI realtime/WebSocket functionality remains registered | Realtime ops route present; prior targeted `test_realtime_ops.py`, `test_realtime_scheduler.py` PASS (3.4.3.1) | **PASS (evidenced)** |
| No generic scheduler infrastructure accidentally removed | Removed compose job was domain-specific (`schedule_capital_flow.py --source world_bank --source bis --once`); FastAPI scheduler/wake distinct | **PASS** |

### 5.4 Configuration and dependencies
| Check | Evidence | Result |
|---|---|---|
| No active `CAPITAL_FLOW_*` consumers | No matches in `app/`, `scripts/`, `tests/`, compose, `.env.example`, README, docs/API_VERSIONING | **PASS** |
| No unrelated shared config removed | Shared settings/auth/CORS/middleware/Valkey/observability preserved (with concurrent uncommitted edits `UNRESOLVED` provenance) | **PASS (no domain-related removal evidenced)** |
| Dependency manifests not unnecessarily modified for domain | `requirements.txt` modified in worktree but no capital-flow package import remains; domain removal required no manifest-only package per 3.4.3 | **UNRESOLVED_PROVENANCE** (manifest change attribution) |
| No removed package still imported by active modules | No removed `app.integrations.capital_flow*`/`app.services.capital_flow*` imports in active code | **PASS** |

## 6. Frontend consistency

| Check | Evidence | Result |
|---|---|---|
| No Money Capital / Capital Flow page/route/navigation/API client/hooks/state/assets | `rg` in `src/`, `package.json`, `vite.config.ts`, `index.html` found no domain refs; unrelated `money/capitalize` strings are generic UI text/CSS transforms | **PASS** |
| No domain-only environment variables | No `CAPITAL_FLOW*`/domain env refs in frontend source/config searched | **PASS** |
| No unrelated shared chart/API/auth/layout components removed | Unrelated frontend changes are ongoing Faction Survival/Anima Arena work (pre-existing/untracked), not domain cleanup | **PASS (no removal evidenced)** |
| Historical documentation labeled/intentional | `docs/ui-implementation-baseline.md:8` states completed unified domain removal scope and no unrelated game/backend deletions | **PASS** |

## 7. Database/migration status

| Item | Status |
|---|---|
| Active runtime model/env registration of removed domain | **Removed** (no `capital_flow` refs in `app/models/__init__.py`, `alembic/env.py`, `app/`). |
| Alembic migration history | **Preserved; not rewritten.** No `capital_flow` strings found in `alembic/versions/*` by search. Structural migration execution not run. |
| Destructive schema/data retirement | **NOT EXECUTED.** No tables dropped, no historical data deleted, no production/staging DB inspected or modified. |
| Required future actions | DB inspection, backup/retention/legal review, forward-only retirement migration(s) only under separate explicit approval, external verification of deployed schemas/artifacts. |

## 8. F-001 regression coverage status

| Criterion | Evidence | Result |
|---|---|---|
| Recovered test file | `tests/test_performance_regression.py` (modified, domain-decoupled) | **Present** |
| No `capital_flow_read_source` dependency | Test content/scan: no `capital_flow_read_source` usage; uses `conftest.client` | **PASS** |
| No removed Capital Flow fixtures/services | No imports/usage of removed domain modules/fixtures | **PASS** |
| No external credentials/network calls | Pure in-process TestClient contract checks | **PASS** |
| Coverage: `/api/health` | `test_health_endpoint_contract`, `test_health_endpoint_responsive_sanity` | **PASS** |
| Coverage: `/api/ready` | `test_readiness_endpoint_contract` (accepts 200/503, validates `status/service/checks.database`) | **PASS** |
| Coverage: `/api/versions` | `test_versions_list_endpoint_contract` (200, JSON list) | **PASS** |
| Coverage: `/api/battle-pets/starters` | `test_battle_pets_starters_endpoint_contract` (200, 5, includes `ember_wolf`/`moss_golem`, required fields) | **PASS** |
| Strict micro-benchmark thresholds reintroduced | None (loose health sanity `<2000ms` only) | **PASS** |
| Narrow rerun (this audit) | `pytest -q tests/test_performance_regression.py tests/test_battle_pets_api.py tests/test_versions_api.py` → **13 passed**, 6 pre-existing deprecation warnings, exit 0 | **PASS** |
| Canonical roadmap status | `CONSOLIDATED_CLEANUP_ROADMAP.md` §16.7 records `F001_RESOLVED` — consistent | **PASS (no correction needed)** |

**Conclusion:** `F001_RESOLVED` evidence is verified for recovered scope. Strict performance micro-benchmarks remain intentionally unrecovered.

## 9. Valkey/auth provenance analysis

| Question | Assessment | Classification |
|---|---|---|
| 1. Existed before Phase 3.4.3? | Prior 3.4.3.1 recorded readiness/auth async failures in mixed worktree; insufficient isolated pre-3.4.3 baseline in this audit to prove pre-existence vs concurrent introduction. | **UNRESOLVED_PROVENANCE** |
| 2. Related to concurrent uncommitted changes? | **Plausible/likely in current worktree:** `app/valkey_client.py` untracked, `app/main.py`/`app/config/settings.py`/`docker-compose.yml`/`requirements.txt`/`app/security.py`/AI hub auth routes-services modified, `app/routes/anima_accounts.py` modified. Changes are not capital-flow-related. | **UNRESOLVED_PROVENANCE (concurrent-change correlation)** |
| 3. Any cleanup change contributed? | No capital-flow removal hunk requires Valkey/auth session issuance changes; domain cleanup removed `CAPITAL_FLOW_*`/domain wiring only in evidenced areas. No evidence of cleanup causing async session/Valkey defects. | **No evidence of cleanup contribution** |
| 4. Recovered tests mask or bypass failures? | `tests/test_performance_regression.py` asserts readiness contract (200/503 + `checks.database`) without forcing Valkey-ready/DB-ready success and without touching auth/session/ticket logic; `tests/test_versions_api.py` passed in narrow rerun but can be environment-sensitive under concurrent changes. No bypass of auth/ticket internals introduced. | **No masking introduced by F-001 recovery** |
| 5. Affects protected domains? | Potentially affects readiness signaling and Anima/auth/Faction Survival ticket/session flows if defective in runtime (protected domains), but **not attributed to cleanup** and not conclusively reproducible as current defect in this isolated audit. | **Potential protected-domain risk, UNRESOLVED_PROVENANCE** |

**Inspected current symbols (read-only):** `app/valkey_client.py` defines async `init_valkey/close_valkey/valkey_health_check`; `app/main.py` readiness is `async` and awaits `valkey_health_check()` (L358 area) while behavior depends on concurrent state; `app/routes/anima_accounts.py` defines async `issue_shared_session` and awaits `verifier.issue(...)`, refresh/revoke paths guarded by `AdminSessionVerifier` checks. No code modified.

## 10. Regression evidence matrix

| Test/evidence | Phase recorded | Executed | Result | Classification | Notes |
|---|---|---:|---|---|---|
| `python -m compileall -q app tests alembic` | 3.4.3.1 | Yes | PASS | **Executed and passed** | Prior evidence |
| `tests/test_production_settings.py`, `tests/test_security_regression.py`, `tests/test_batch5_observability_reliability.py` | 3.4.3.1 | Yes | 58 passed | **Executed and passed** | Targeted |
| `tests/test_realtime_ops.py`, `tests/test_realtime_scheduler.py` | 3.4.3.1 | Yes | 11 passed | **Executed and passed** | World Boss wake/realtime scheduler |
| `tests/test_battle_pets_api.py` | 3.4.3.1, 3.4.3.2, 3.4.4 | Yes (rerun 3.4.4 narrow) | PASS (1) | **Executed and passed** | Protected Battle Pets |
| Faction Survival runtime/inventory subset (`test_faction_survival_runtime.py`, `test_faction_survival_inventory.py`) | 3.4.3.1 | Yes | PASS (subset) | **Executed and passed** | Ticket tests separated |
| `tests/test_performance_regression.py` (recovered) | 3.4.3.2, 3.4.4 | Yes (rerun 3.4.4) | PASS (5) | **Executed and passed** | F-001 recovery |
| `tests/test_versions_api.py` | 3.4.3.2, 3.4.4 | Yes (rerun 3.4.4) | PASS (7) | **Executed and passed** | Prior 3.4.3.1 failure not reproduced in this narrow run; environment/provenance sensitive |
| `tests/test_anima_accounts.py` | 3.4.3.1 | Yes | FAIL (async session issuance) | **Executed and failed (prior record)** | **UNRESOLVED_PROVENANCE**, outside cleanup |
| `tests/test_faction_survival_ticket.py` | 3.4.3.1 | Yes | FAIL (4, async session issuance) | **Executed and failed (prior record)** | **UNRESOLVED_PROVENANCE**, outside cleanup |
| Backend full suite | 3.4.3.1/3.4.3.2 | Attempted/partial | timeout/not completed | **Not executed (incomplete)** | Not rerun |
| Frontend `npm run typecheck` | 3.4.3.1 | Yes | PASS | **Executed and passed** | Prior evidence |
| Frontend `npm run build` | 3.4.3.1 | Yes | FAIL `EBUSY dist/assets/beast-thumbnails/aberrant_wolf.png` | **Blocked by environment** | Not rerun |
| Frontend lint/E2E | — | No | — | **Not executed** | Validation limitation |
| Narrow read-only rerun (3.4.4) | 3.4.4 | Yes | 13 passed | **Executed and passed** | Counted once for this audit |

## 11. External dependency and operational readiness

| Item | Classification | Notes |
|---|---|---|
| Production/staging DB schemas and domain tables/data | **EXTERNAL_VERIFICATION_REQUIRED** | App-level removal done; no destructive DB retirement executed |
| External scheduler configurations (cron/CI/GitHub Actions outside repos, ops schedulers) | **EXTERNAL_VERIFICATION_REQUIRED** | FastAPI wake endpoint remains; removed compose capital-flow job was in-repo only; `.github/workflows/world-boss-scheduler.yml` not found in repos |
| Deployment environment variables / compose overrides in environments | **EXTERNAL_VERIFICATION_REQUIRED** | `CAPITAL_FLOW_*` removed from repo runtime wiring; deployed envs/secrets may retain stale vars |
| Secret stores / rotation | **EXTERNAL_VERIFICATION_REQUIRED** | `SCHEDULER_SECRET`, `ADMIN_API_KEY`, auth/Valkey/AI/provider secrets managed externally |
| External API consumers / scripts / runbooks calling removed `/api/capital-flow/*` or removed scripts | **EXTERNAL_VERIFICATION_REQUIRED** | Not inferable from repo absence |
| Backups and retention policies | **EXTERNAL_VERIFICATION_REQUIRED** | Required before any future DB retirement |
| In-repo removed domain runtime endpoints/modules/scripts | **NOT_PRESENT_IN_REPOSITORIES** (active) | Deleted/decoupled in working tree |
| In-repo FastAPI scheduler wake implementation | **VERIFIED** | `app/routes/realtime_ops.py` |

### Owner-action matrix
| Owner | Required verification |
|---|---|
| Ops / Platform | Deployment manifests/env parity, external schedulers/cron/GitHub workflows calling wake or removed jobs, runbooks, `apps/realtime` deployment ownership (if any), Valkey/service topology |
| Security | Secret provisioning/rotation (`SCHEDULER_SECRET`, `ADMIN_API_KEY`, auth/IdP, Valkey, provider keys), removal of stale domain secrets/envs from stores |
| Backend | External API consumers/integrations/scripts depending on removed capital-flow endpoints or deleted scripts; confirm Backlog2Redmine/version/AI Hub/realtime consumers unaffected |
| DBA / Data owner | Production/staging schema/data inventory for removed domain artifacts, backup/retention/legal holds, approved forward-only retirement plan |
| Frontend / Product | Confirm no user-facing dependency on removed domain; validate protected UX (Faction Survival/Anima Arena/Battle Pets/Love Lab/Pet World/version flows) in deployed environments |

## 12. Documentation consistency

| Statement | Status | Notes |
|---|---|---|
| Money Capital and Capital Flow Radar are one domain | **Consistent** | Roadmap/3.4.3.1/3.4.3.2/audit records aligned. |
| Both authorized for removal | **Consistent** | Supersession recorded. |
| Application source/config/runtime wiring removed | **Consistent (evidenced in repos)** | No active runtime refs found; external deployments unverified. |
| Database schema/data retirement not executed | **Consistent** | Explicit in roadmap and this report. |
| Historical migrations preserved | **Consistent** | No rewrite/deletion evidenced. |
| F-001 regression coverage resolved | **Consistent** | `F001_RESOLVED`, narrow rerun PASS, canonical roadmap §16.7 aligned. |
| Valkey/auth provenance unresolved where applicable | **Consistent** | Recorded in 3.4.3.1/3.4.3.2 and analyzed here. |
| Full-suite/frontend validation limitations explicit | **Consistent** | Unchanged limitations retained. |
| External deployment verification outstanding | **Consistent** | Required actions documented. |

**Corrections applied:** None to existing historical/current docs. Canonical roadmap found consistent with F-001 evidence; no narrow correction made.

## 13. Remaining risks and owner actions

| Risk | Severity | Owner | Action |
|---|---|---|---|
| External deployments/schedulers/runbooks may still invoke removed domain jobs/endpoints/envs | Medium | Ops/Platform, Backend | Verify and remediate external config/runbooks/consumers |
| Domain DB tables/data may persist in deployed databases | Medium | DBA/Data owner, Ops | Inventory, backup, retention/legal review, approved forward-only retirement |
| Valkey/auth/session async behavior and readiness in concurrent uncommitted state | Medium (provenance unresolved) | Backend, Security | Isolate, test, and fix under separate change with clear provenance; do not attribute to cleanup |
| Full backend/frontend validation incomplete (suite timeout, frontend build EBUSY, lint/E2E not run) | Medium | QA, Backend, Frontend | Run in stable CI/env; resolve local dist lock before frontend build |
| Stale `.pytest_cache`/historical docs describe removed domain | Low | Backend/docs owners | Optional hygiene; preserve audit evidence |
| Extensive concurrent untracked/modified worktree changes | Medium (process risk) | Repo owners | Review/stage/commit intentionally by owners; preserve provenance |

## 14. Exact files changed by this phase

| Repository | Path | Change |
|---|---|---|
| platform-api | `docs/dead-code-audit/PHASE_3_4_4_FINAL_CLEANUP_CLOSURE_AUDIT.md` | **Created** (this report). |

No application source, tests, configs, env files, dependency manifests, Docker/CI/deployment infra, migrations, or database objects modified. No files deleted/restored. No staging/commits. All pre-existing user/worktree changes preserved.

## 15. Final closure recommendation

**Decision:** `APPLICATION_CLEANUP_CLOSED_WITH_EXTERNAL_ACTIONS`

**Rationale:** Repository/application-level evidence supports that unified Money Capital / Capital Flow Radar runtime functionality, active config/wiring, and domain source/test artifacts are removed or no longer active in both target repos, with no unexpected active references found and F-001 recovered coverage verified. Protected-domain cleanup regressions are not identified in inspected/targeted evidence. Closure is **not** unconditional because production/staging DB retirement was not executed and external deployment/scheduler/secret/consumer/runbook verification remains required. Valkey/auth issues are unresolved-provenance and not attributable to cleanup but remain operational risks to track separately. Full validation limitations remain explicit.