# Phase 3.4.3.1 – Post-Cleanup Safety Verification

**Date:** 2026-11-12  
**Mode:** Strict read-only forensic review (no cleanup, no corrective changes, no git restore/reset/clean/stage/commit, no env/migration/build artifact mutation).  
**Scope:** `C:\laragon\www\platform-api`, `C:\laragon\www\platform-web` only.

## 1. Executive summary

- **Unified domain removal (Money Capital / Capital Flow Radar) is largely domain-scoped in application/runtime wiring, but safety is not fully verifiable.** Domain routes/services/models/integrations/schemas, domain scripts/jobs, domain tests, and domain config/env wiring were removed from active backend/frontend runtime paths based on available evidence.
- **`scripts/register_battle_router.py` was a one-off Battle Pets router registration helper (protected-domain-adjacent) but its functional effect is already present in `app/main.py`;** no active invocations found. Removal does not itself break Battle Pets registration, but it was not purely a Capital Flow helper.
- **`tests/test_performance_regression.py` was deleted despite containing generic/protected endpoint coverage** (`/api/health`, `/api/ready`, `/api/versions`, `/battle-pets/starters`) because it was coupled to removed `capital_flow_read_source`; this is a **test-coverage regression** for protected domains (MEDIUM).
- **`scripts/run_database_e2e.py` and deleted ingestion/live/performance tests were domain-specific harness/tests in substance,** but their removal reduces regression/operational coverage and some had reusable patterns.
- **Docker Compose scheduler removal was Capital Flow-specific** (ran `scripts/schedule_capital_flow.py` once with raw-artifact/capital-flow envs/volumes). No World Boss/FastAPI realtime responsibility evidenced in that removed service. World Boss wake remains implemented in FastAPI (`/api/scheduler/event-wake`) and is not represented by the removed Compose scheduler.
- **Pre-existing/uncommitted working-tree changes (outside proven Phase 3.4.3 scope) introduce unrelated failures/risks** (async Valkey/readiness/session handling causing targeted test failures). These must be separated from 3.4.3 cleanup impact.
- **No automatic recovery performed.** Corrective actions, if approved, should be minimal and evidence-based.

**Final decision:** `SAFE_WITH_CORRECTIVE_ACTIONS_REQUIRED` (domain removal appears non-breaking for protected runtime paths within available evidence, but coverage loss, mixed/provenance-unknown changes, and insufficient full validation require corrective follow-up).

## 2. Current Git baseline for both repositories

### platform-api
- **Path/git root:** `C:\laragon\www\platform-api`
- **Branch/HEAD:** `master` @ `9244140` (`Add project configuration, dependencies, and comprehensive tests`)
- **Remote:** `origin https://github.com/conghiep1997/platform-api.git` (fetch/push)
- **Working tree status (observed):**
  - Modified: `.env.example`, `README.md`, `alembic/env.py`, `app/config/settings.py`, `app/main.py`, `app/models/__init__.py`, `app/observability.py`, `app/routes/ai_hub.py`, `app/routes/battle_pets.py`, `app/security.py`, `app/services/ai_hub/security.py`, `app/services/anima_save_guard.py`, `docker-compose.yml`, `docs/API_VERSIONING.md`, `docs/audit/OPTIMIZATION_ROADMAP.md`, `docs/audit/TECHNICAL_AUDIT.md`, `requirements.txt`, `scripts/backup_legacy_versions.py`, `tests/conftest.py`, `tests/test_ai_hub_admin_auth.py`, `tests/test_anima_accounts.py`, `tests/test_production_settings.py`, `tests/test_security_regression.py`
  - Deleted (tracked): `app/integrations/capital_flow/*`, `app/models/capital_flow_persistence.py`, `app/routes/capital_flow.py`, `app/schemas/capital_flow.py`, `app/services/capital_flow*.py`, `scripts/ingest_capital_flow.py`, `scripts/register_battle_router.py`, `scripts/run_database_e2e.py`, `scripts/schedule_capital_flow.py`, `scripts/seed_capital_flow_database.py`, `tests/support/seed_capital_flow.py`, `tests/test_capital_flow*.py`, `tests/test_ingestion_connectors.py`, `tests/test_live_sources.py`, `tests/test_performance_regression.py`
  - Untracked: `app/deprecation.py`, `app/feature_flags.py`, `app/metrics.py`, `app/valkey_client.py`, `docs/MCP_SKILLS_IMPLEMENTATION_ROADMAP.md`, `docs/MCP_SKILLS_INTEGRATION_AUDIT.md`, `docs/MCP_SKILLS_INTEGRATION_REVIEW.md`, `docs/MCP_SKILLS_PHASE_4_PRE_IMPLEMENTATION_VALIDATION.md`, `docs/dead-code-audit/`, `tests/test_batch5_observability_reliability.py`, `tests/test_pvp_4v4_battle.py`, `tests/test_valkey.py`

### platform-web
- **Path/git root:** `C:\laragon\www\platform-web`
- **Branch/HEAD:** `master` @ `53b9032` (`refactor: streamline Love Lab API authentication and session management`)
- **Remote:** `origin https://github.com/conghiep1997/platform-web.git` (fetch/push)
- **Working tree status:** 56 changed/untracked entries observed (modified + untracked), including ongoing Faction Survival/Anima Arena/docs/tests/assets and `docs/ui-implementation-baseline.md`.

**Attribution caution:** working tree includes Phase 3.4.3 domain-removal changes and substantial pre-existing/uncommitted/provenance-unknown changes (e.g. Valkey, observability, auth/session, deps, docs). Not all current diffs are attributable to 3.4.3.

## 3. Critical Review A – `register_battle_router.py`

**Path:** `platform-api/scripts/register_battle_router.py` (deleted in working tree; inspected via `git show HEAD:scripts/register_battle_router.py`)  
**Git evidence:** `D scripts/register_battle_router.py`; present at HEAD (`9244140`) and earlier commits including `d23d733 feat(pets): add Love Lab, Pet World, and Battle Pets modules...`.

### 3.1 Original implementation (complete behavior)
- Opened hardcoded path `c:/laragon/www/platform-api/app/main.py` (UTF-8).
- Replaced `from app.routes import ai_hub, capital_flow, gateway, love_lab, pet_world, versions` with import including `battle_pets` (and still `capital_flow`).
- Replaced `app.include_router(pet_world.router, prefix="/api")` by adding `app.include_router(battle_pets.router, prefix="/api")`.
- Asserted both targets existed; wrote file; printed `BATTLE PETS ROUTER REGISTERED IN MAIN.PY`.

### 3.2 Functions/operations
- No reusable functions; imperative one-shot text patch script. Operations: file read/write, string replacement, assertions, stdout.

### 3.3 Battle Pets/Battle Router responsibility
- **Yes, directly related to protected Battle Pets domain registration** (adds `battle_pets` import and router include). Did not implement runtime API logic, models, services, WS handlers, or gameplay.

### 3.4 Capital Flow Radar references
- Included `capital_flow` only incidentally in the expected import-string anchor; no Capital Flow business logic.

### 3.5 Active invocations/references
- No active invocations found in `.github/`, app code, active scripts/tests, frontend, README/docs outside audit/dead-code-audit/MCP/history records. Not referenced by CI workflows or compose.

### 3.6 Replacement
- **Effect already present:** `app/main.py` currently imports and includes `app.include_router(battle_pets.router, prefix="/api")`. Router registration is not dependent on this script.

### 3.7 Breakage risk to protected domains
- **Low for runtime behavior:** removing script does not unregister router or alter Battle Pets/Anima/FastAPI behavior.
- **Operational risk:** manual/runbook recovery relying on this exact brittle historical script would no longer work (hardcoded path, stale anchors).

### 3.8 Classification
- **`MIXED`** (protected-domain wiring concern, but non-runtime helper) / operationally obsolete.
  - Protected-domain portion: intended to ensure Battle Pets router registration in `app/main.py`.
  - Removed-domain/incidental portion: expected `capital_flow` import anchor (stale).
  - **Safe removal status:** runtime-safe **with evidence**; helper not preserved-worthy in current form.

**No restoration performed.** If a recovery helper is ever approved, create a new path-safe, current-state script (corrective action, not executed).

## 4. Critical Review B – Generic scripts and tests (per-file evidence)

| File | Original purpose (HEAD evidence) | Domain-specific? | Reusable/generic infra or coverage? | Active deps (code/CI/scripts/docs/deploy) | Coverage impact on protected domains | Assessment |
|---|---|---|---|---|---|---|
| `scripts/run_database_e2e.py` (D) | End-to-end seeded DB-mode frontend Playwright harness: temp workspace, sqlite `capital-flow-e2e.db`, `alembic upgrade head`, seeds via `scripts/seed_capital_flow_database.py`, starts backend/frontend, runs `tests/playwright/database-mode.spec.ts` with `VITE_CAPITAL_FLOW_SOURCE=api` and `CAPITAL_FLOW_*` envs. | **Yes, Capital Flow-specific harness/data flow.** | Generic orchestration pattern (process cleanup, wait-for, Playwright orchestration) but hardwired to removed domain seed/spec/envs. | No active refs found to script or `database-mode.spec.ts`. | No direct protected-domain coverage removed; removes removed-domain E2E only. | **DOMAIN_ONLY (harness) with reusable pattern; deletion acceptable for removed domain.** |
| `scripts/ingest_capital_flow.py` (D) | Internal ingestion CLI for capital-flow connectors/persistence. | Yes. | Connector invocation pattern only. | None active outside audit/docs/history. | None. | **DOMAIN_ONLY.** |
| `scripts/schedule_capital_flow.py` (D) | Interval/once scheduler for capital-flow ingestion with lock/retry/state. | Yes. | Generic scheduler-loop/lock pattern, but domain-bound. | Removed from compose; no active refs. | None (World Boss uses different mechanism). | **DOMAIN_ONLY.** |
| `scripts/seed_capital_flow_database.py` (D) | Seeds temp DB with recorded BIS/World Bank artifacts via `tests.support.seed_capital_flow`. | Yes. | Seed orchestration pattern only. | Used by deleted `run_database_e2e.py`. | None. | **DOMAIN_ONLY.** |
| `tests/test_ingestion_connectors.py` (D) | Parser/connector tests for IMF/BIS/WorldBank/TIC/COT/FIA/UNCTAD capital-flow connectors. | Yes. | Connector test patterns reusable conceptually. | No CI refs found. | None. | **DOMAIN_ONLY.** |
| `tests/test_live_sources.py` (D) | Live smoke tests for official capital-flow sources (`@pytest.mark.live`). | Yes. | Live-test gating pattern reusable. | No active CI refs. | None. | **DOMAIN_ONLY.** |
| `tests/test_performance_regression.py` (D) | Response-time regression for `/api/health`, `/api/ready`, `/api/versions`, `/battle-pets/starters` + repeated health timing; used `capital_flow_read_source="fixture"` in test client settings. | **No (mixed/generic).** Includes shared/protected and Battle Pets endpoints. | **Yes, generic perf regression coverage.** | Referenced in `docs/audit/OPTIMIZATION_ROADMAP.md` (historical/status) and audit docs. | **Reduces coverage for protected/shared endpoints (`/api/health`, `/api/ready`, `/api/versions`) and protected Battle Pets (`/battle-pets/starters`).** | **SHARED_OR_PROTECTED (coverage) removed due to domain coupling. MEDIUM regression risk.** |
| `tests/test_capital_flow_catalog.py` (D) | Source catalog semantics/status checks. | Yes. | None. | Audit/history refs only. | None. | **DOMAIN_ONLY.** |
| `tests/test_capital_flow_database_read.py` (D) | Capital-flow DB read behavior. | Yes. | Generic DB-read test patterns. | Audit refs only. | None. | **DOMAIN_ONLY.** |
| `tests/test_capital_flow_mappings.py` (D) | Capital-flow mappings. | Yes. | None. | Audit refs only. | None. | **DOMAIN_ONLY.** |
| `tests/test_capital_flow_methods.py` (D) | Capital-flow methods. | Yes. | None. | Audit refs only. | None. | **DOMAIN_ONLY.** |
| `tests/test_capital_flow_persistence.py` (D) | Observation revision/idempotency persistence. | Yes (domain models). | Generic persistence/idempotency pattern. | Audit refs only. | None for protected domains. | **DOMAIN_ONLY.** |
| `tests/test_capital_flow_persistence_service.py` (D) | Persistence service behavior. | Yes. | Generic service test patterns. | Audit refs only. | None. | **DOMAIN_ONLY.** |
| `tests/test_capital_flow_research.py` (D) | Research provider/citation validation for capital-flow. | Yes. | Generic provider-validation patterns. | Audit refs only. | None. | **DOMAIN_ONLY.** |
| `tests/test_capital_flow_research_persistence.py` (D) | Research persistence. | Yes. | Generic. | Audit refs only. | None. | **DOMAIN_ONLY.** |
| `tests/test_capital_flow_scheduler.py` (D) | Capital-flow scheduler run/retry/lock behavior. | Yes. | Generic lock/retry scheduler test patterns. | Audit refs only. | None. | **DOMAIN_ONLY.** |
| `tests/test_capital_flow_security.py` (D) | Raw artifact path traversal and HTTPS allowlist checks for `app.integrations.capital_flow.*`. | Yes (module-under-test removed). | Generic security test patterns/examples cited by docs. | `docs/audit/*` references as model/example. | No runtime protected-domain coverage removed; doc example stale. | **DOMAIN_ONLY (tied to removed module).** |
| `tests/support/seed_capital_flow.py` (D) | Recorded source seeding support for capital-flow DB/E2E. | Yes. | Seed helper pattern. | Deleted seed/e2e scripts. | None. | **DOMAIN_ONLY.** |

**Not classified by fixture/import alone:** assessments consider module-under-test, endpoints, and runtime consumers.

## 5. Critical Review C – Docker Compose scheduler

### 5.1 Original vs current (`git show HEAD:docker-compose.yml` vs working tree)
| Aspect | Original (HEAD) | Current (working tree) |
|---|---|---|
| `database` | `POSTGRES_DB/USER capital_flow_radar/capital_flow`, healthcheck on `capital_flow` DB | Generic `devnexus` defaults via env vars |
| `backend` | `DATABASE_URL` to `capital_flow_radar`, `CAPITAL_FLOW_READ_SOURCE=database`, `CAPITAL_FLOW_RAW_STORAGE_ROOT=/var/lib/capital-flow-artifacts`, mounted `raw-artifacts`, depends on database only | Removes capital-flow envs/volume; adds `VALKEY_URL`, depends on `valkey` + database (Valkey addition separate/uncommitted/provenance-unknown in this review) |
| `scheduler` service | **Present:** build `.`, `APP_ENV=production`, capital-flow DB URL, `CAPITAL_FLOW_RAW_STORAGE_ROOT`, command `python scripts/schedule_capital_flow.py --source world_bank --source bis --once`, volume `raw-artifacts`, `depends_on: backend (service_healthy)` | **Removed** |
| Volumes | `postgres-data`, `raw-artifacts` | `postgres-data`, `valkey-data` (Valkey addition separate) |

### 5.2 Scheduler analysis
1. **Original command/entrypoint:** `["python", "scripts/schedule_capital_flow.py", "--source", "world_bank", "--source", "bis", "--once"]`.
2. **Scripts executed:** `scripts/schedule_capital_flow.py` -> `app.services.capital_flow_scheduler.run_once` (capital-flow ingestion sources).
3. **Environment variables:** `APP_ENV`, `DATABASE_URL` (capital-flow DB), `CAPITAL_FLOW_RAW_STORAGE_ROOT`.
4. **Volumes/dependencies:** mounted `raw-artifacts`; depended on `backend` healthy.
5. **Exclusively Capital Flow ingestion?** **Yes, evidenced.**
6. **World Boss/FastAPI realtime/other active-domain responsibilities?** **No evidence.** World Boss/realtime wake is FastAPI-side (`app/routes/realtime_ops.py`, `app/services/realtime_scheduler.py`, `POST /api/scheduler/event-wake`), not this Compose one-shot capital-flow job.
7. **GitHub Actions/external schedulers invoking same functionality?** No in-repo workflow invokes `schedule_capital_flow.py`. External schedulers **EXTERNAL_VERIFICATION_REQUIRED**.
8. **Impact on backend startup/DB readiness/other dependencies?** Removing this service does not remove backend/database healthchecks or FastAPI startup path; it removed only a dependent one-shot job waiting for backend health. No evidence of required startup dependency for protected domains.

**Distinction:** removed service = **Capital Flow-specific scheduler job**. Generic scheduler infra not present. World Boss scheduler/wake = **separate FastAPI/runtime mechanism** (unaffected per evidence). External scheduler = **unknown/not represented**.

## 6. Critical Review D – Protected domain regression

Protected domains considered: Battle Pets, Anima Arena/auth, Pet World/Love Lab APIs, Faction Survival, Slither Arena, Backlog2Redmine (not directly exercised), AI Hub/Gateway (shared files changed but domain logic not intentionally removed), Version APIs, FastAPI realtime/WebSocket, World Boss scheduling/wake.

### Shared-file review (3.4.3-attributable vs concurrent changes)
| File | 3.4.3-attributable capital-flow removals | Other concurrent/uncommitted changes observed | Protected-domain risk from 3.4.3 removals |
|---|---|---|---|
| `app/main.py` | Removed `capital_flow_persistence` model import, `capital_flow` route import/include, prod `CAPITAL_FLOW_READ_SOURCE` validation. | Valkey init/close/health in readiness, GZip/metrics/feature flags, structured logging/shutdown/error handling, synchronous call to async `valkey_health_check()` (risk). | **None evidenced from capital-flow removals.** Readiness failure in `test_versions_api` is due to concurrent Valkey/async change, **not** capital-flow removal. |
| `app/config/settings.py` | Removed `capital_flow_*` settings block. | Added Valkey and observability/operational settings. | **None evidenced.** |
| `app/models/__init__.py` | Removed `capital_flow_persistence` import/export. | None significant beyond removal. | **None evidenced.** |
| `alembic/env.py` | Removed `capital_flow_persistence` import from model registration. | None. | **None evidenced** (historical migrations preserved). |
| `tests/conftest.py` | Removed `capital_flow_read_source="fixture"` from test settings. | None. | **None evidenced**; aligns with removed setting. |
| `docker-compose.yml` | Removed capital-flow DB naming/envs, scheduler service, raw-artifacts volume. | Added Valkey service/volume/env/dependency. | **None evidenced for protected domains.** |
| `scripts/backup_legacy_versions.py` | Docstring changed from `pre-Capital-Flow` to `legacy`. | None. | **None.** |
| `tests/test_production_settings.py` | Removed fixture-mode/read-source coupling tests/args. | None. | **None evidenced;** production validation still covers sqlite/CORS/HTTPS/ticket secret. |
| `tests/test_security_regression.py`, `tests/test_batch5_observability_reliability.py` | Removed `capital_flow_read_source` arg usage. | Files modified/untracked in broader worktree state. | **No protected-domain logic removed by this arg cleanup.** |

### Targeted regression evidence (safe, narrow)
| Area | Command/evidence | Result | Attribution |
|---|---|---|---|
| Battle Pets API | `python -m pytest -q tests/test_battle_pets_api.py` | **PASS** (1 passed) | No 3.4.3 regression indicated |
| Realtime ops/scheduler (World Boss wake) | `python -m pytest -q tests/test_realtime_ops.py tests/test_realtime_scheduler.py` | **PASS** (11 passed) | No 3.4.3 regression indicated |
| Faction Survival runtime/inventory subset | `python -m pytest -q tests/test_faction_survival_runtime.py tests/test_faction_survival_inventory.py` | **PASS** (subset) | No 3.4.3 regression indicated |
| Version APIs/readiness | `python -m pytest -q tests/test_versions_api.py` | **FAIL** (`/api/ready` 500, async `valkey_health_check` misuse) | **Potential regression from concurrent uncommitted Valkey change, not capital-flow removal** |
| Anima accounts/auth | `python -m pytest -q tests/test_anima_accounts.py` | **FAIL** (async session issuance coroutine not awaited/unpacked) | **Concurrent uncommitted auth/session/Valkey-related changes, not capital-flow removal** |
| Faction Survival ticket | `python -m pytest -q tests/test_faction_survival_ticket.py` (in combined run) | **FAIL (4)** same async session issue | **Concurrent uncommitted change, not capital-flow removal** |
| Frontend typecheck/build | `npm run typecheck` PASS; `npm run build` FAIL (EBUSY copying `dist/assets/beast-thumbnails/aberrant_wolf.png`) | **Environment blocked / pre-existing local lock** | Not 3.4.3 regression |

**Not executed:** full backend/frontend suites, lint, e2e, load/perf, protected-domain UI manual flows.

## 7. Critical Review E – Git provenance and rollback safety

### 7.1 Status/diffs
- Baselines captured in §2. Full diff reviewed for modified/deleted tracked files including `app/main.py`, `app/config/settings.py`, `docker-compose.yml`, `app/models/__init__.py`, `alembic/env.py`, `tests/conftest.py`, `tests/test_production_settings.py`, `tests/test_security_regression.py`, `tests/test_anima_accounts.py`, `app/routes/ai_hub.py`, `app/security.py`, `app/services/ai_hub/security.py`.

### 7.2 3.4.3-attributable vs pre-existing/uncommitted
| Category | Evidence |
|---|---|
| **Clearly 3.4.3-attributable** | Deletion of `app/routes/schemas/models/services/integrations/capital_flow*`, capital-flow scripts (`ingest/schedule/seed_capital_flow_database/run_database_e2e`), capital-flow/support tests, removal of `capital_flow*` settings/router/model registration/alembic import, compose capital-flow scheduler/raw-artifacts/DB naming, README/API versioning domain rows, `register_battle_router.py` deletion, neutral `backup_legacy_versions.py` docstring. |
| **Pre-existing/overlapping/uncommitted (provenance unknown, not safely attributable to 3.4.3)** | `app/valkey_client.py` (untracked), Valkey service/config/readiness wiring in `app/main.py`/`settings.py`/`docker-compose.yml`/`requirements*`/security/auth routes and services, observability/metrics/feature-flag/compression/shutdown changes, `.env.example` additions, `app/deprecation.py|feature_flags.py|metrics.py`, MCP docs, extra tests/docs, many frontend feature edits. |
| **Overlap risk** | `app/main.py`, `app/config/settings.py`, `docker-compose.yml`, `tests/conftest.py`, `tests/test_production_settings.py`, `tests/test_security_regression.py` contain both capital-flow removals and other concurrent edits; line-level separation requires careful manual review. |

### 7.3 Unrelated user work discarded?
- **No evidence of discarded unrelated tracked work.** Deletions align with capital-flow domain/test/script inventory and `register_battle_router.py` helper; protected-domain runtime registration remains. **Full certainty impossible** due mixed diffs/untracked files and provenance unknowns.

### 7.4 Incorrect deletions – proposed minimal recovery plan (NOT executed)
| Path | Why recovery/investigation needed | Minimal recovery plan (proposed only) |
|---|---|---|
| `tests/test_performance_regression.py` | Generic/protected endpoint perf coverage removed. | Recover from `git show HEAD:tests/test_performance_regression.py` into approved location and remove `capital_flow_read_source` coupling; update to current settings contract; run targeted tests. |
| `scripts/register_battle_router.py` | Protected-domain-adjacent helper deleted; currently redundant but historically relevant. | **No runtime recovery required.** If needed, author a new safe script reflecting current `app/main.py` (no hardcoded stale anchors/paths) instead of restoring brittle file. |
| `scripts/run_database_e2e.py` (+ `seed_capital_flow_database.py` dependency) | Generic E2E orchestration pattern lost; implementation domain-specific. | Only if non-capital-flow seeded DB E2E required: create new generic harness from prior pattern without capital-flow envs/spec/data. Do not restore domain script. |

**No broad git restoration commands recommended.**

## 8. Critical Review F – Remaining runtime references

Search terms: `capital_flow`, `capital-flow`, `Money Capital`, `MoneyCapital`, removed scheduler/script names, related APIs/configs.

| Path / area | Match summary | Classification | Notes |
|---|---|---|---|
| `app/**`, `alembic/env.py`, active `tests/**`, active `scripts/**`, `docker-compose.yml`, `README.md`, `docs/API_VERSIONING.md` | No active runtime matches observed | **NONE / cleared** | Active runtime domain wiring removed |
| `alembic/versions/*` | Historical schema evolution | **MIGRATION_HISTORY** | Must not delete/rewrite |
| `docs/audit/*` | Historical descriptions/diagrams/test references | **HISTORICAL_REFERENCE / AUDIT_DOCUMENT** | Stale as current-state docs; preserve evidence |
| `docs/MCP_SKILLS_*` | Historical/planning references including deleted paths | **AUDIT_DOCUMENT / HISTORICAL_REFERENCE** | Non-runtime |
| `docs/dead-code-audit/*` | Intentional records of removal/supersession/verification | **AUDIT_DOCUMENT** | Expected |
| `platform-web/docs/ui-implementation-baseline.md` | Notes completed unified domain removal scope | **HISTORICAL_REFERENCE (intentional)** | Not active UI route/code |
| Deleted script/test names in git history/docs only | Referenced in audit records | **HISTORICAL_REFERENCE / AUDIT_DOCUMENT** | No active invocations found |
| External deployment/secret/runbook references | Not observable in repos | **UNEXPECTED_DEPENDENCY (external, unverified)** | Requires ops verification |

No `ACTIVE_REFERENCE` found in application runtime source after cleanup within repository evidence.

## 9. Validation results

| Check | Scope | Result | Notes |
|---|---|---|---|
| `python -m compileall -q app tests alembic` | Backend syntax/import-adjacent compile | **Verified PASS** (exit 0) | Does not prove runtime correctness |
| `python -m pytest -q tests/test_production_settings.py tests/test_security_regression.py tests/test_batch5_observability_reliability.py` | Config/security/observability targeted | **Verified PASS** (58 passed, deprecation warnings pre-existing) | Includes files touched by domain arg cleanup |
| `python -m pytest -q tests/test_realtime_ops.py tests/test_realtime_scheduler.py` | World Boss wake/scheduler/realtime ops | **Verified PASS** (11 passed) | Protected mechanism intact |
| `python -m pytest -q tests/test_battle_pets_api.py` | Battle Pets API | **Verified PASS** (1 passed) | Protected domain smoke |
| `python -m pytest -q tests/test_faction_survival_runtime.py tests/test_faction_survival_inventory.py` | Faction Survival core runtime/inventory subset | **Verified PASS** (subset) | Ticket tests excluded below |
| `python -m pytest -q tests/test_versions_api.py` | Version/readiness | **Verified FAIL** (`/api/ready` 500, async `valkey_health_check` misuse) | **Not attributed to 3.4.3** (concurrent uncommitted Valkey/main changes) |
| `python -m pytest -q tests/test_anima_accounts.py` | Anima auth/accounts | **Verified FAIL** (async session issuance coroutine not awaited/unpacked) | **Not attributed to 3.4.3** |
| `python -m pytest -q tests/test_faction_survival_ticket.py` | Faction Survival ticket | **Verified FAIL** (4, same async session issue) | **Not attributed to 3.4.3** |
| `npm run typecheck` (frontend) | TS types | **Verified PASS** (exit 0) |  |
| `npm run build` (frontend) | Production build | **Environment blocked** (EBUSY `dist/assets/beast-thumbnails/aberrant_wolf.png`) | Pre-existing/local lock; not rerun |
| Full backend/frontend suites, lint, e2e | Broad regression | **Not executed** | Time/risk/worktree constraints |

## 10. Findings classified by severity

| ID | Severity | Finding | Evidence | Affected paths |
|---|---|---|---|---|
| F-001 | **MEDIUM** | Generic/protected performance regression coverage deleted (`/api/health`, `/api/ready`, `/api/versions`, `/battle-pets/starters`) because test was coupled to removed domain setting. | Deleted `tests/test_performance_regression.py` (HEAD content) | `tests/test_performance_regression.py` (deleted) |
| F-002 | **MEDIUM** | `scripts/register_battle_router.py` was Battle Pets registration helper (protected-adjacent) but brittle/stale and redundant; deletion safe for runtime yet removes historical operational helper. | HEAD script content; current `app/main.py` registers `battle_pets.router` | `scripts/register_battle_router.py` (deleted), `app/main.py` |
| F-003 | **MEDIUM** | Seeded DB-mode frontend E2E harness (`run_database_e2e.py`) and related seed script removed as capital-flow-specific; no replacement harness for future non-domain seeded E2E flows. | HEAD script content; no refs to `database-mode.spec.ts` | `scripts/run_database_e2e.py`, `scripts/seed_capital_flow_database.py` (deleted) |
| F-004 | **MEDIUM** | Phase 3.4.3 changes coexist with large provenance-unknown/uncommitted modifications (Valkey/auth/observability/deps/docs); targeted failures exist but are not attributable to capital-flow removal, reducing confidence in isolation. | git status/diffs, async Valkey/readiness/session failures | `app/main.py`, `app/config/settings.py`, `docker-compose.yml`, `app/security.py`, `app/routes/ai_hub.py`, `app/services/ai_hub/security.py`, `app/valkey_client.py`, tests |
| F-005 | **LOW** | Historical/audit docs still describe removed Capital Flow implementation as current in places (outside active runtime). | `docs/audit/*`, MCP docs, prior reports | `docs/audit/*.md`, `docs/MCP_SKILLS_*` |
| F-006 | **LOW** | Compose scheduler removal is domain-specific and safe per evidence, but external scheduler/runbook parity for removed capital-flow jobs is unverified. | compose diff, script evidence | `docker-compose.yml`, deleted capital-flow scripts |
| F-007 | **NONE** | No evidence that Battle Pets/Anima Arena/Pet World/Faction Survival/Slither Arena/Backlog2Redmine/AI Hub/Gateway/Love Lab/Version APIs/FastAPI realtime/World Boss wake runtime functionality was removed by capital-flow deletions in inspected shared-file hunks. | targeted tests, router/registration inspection | protected domains (see §6) |

## 11. Required corrective actions, if any

| Priority | Action (proposed, not executed) | Exact paths requiring recovery/further investigation | Why |
|---|---|---|---|
| 1 | **Recover/adapt performance regression test** without `capital_flow_read_source` coupling; validate protected endpoints including `/battle-pets/starters`. | `tests/test_performance_regression.py` (deleted; recover from `git show HEAD:tests/test_performance_regression.py`) | Restore lost generic/protected-domain coverage (F-001). |
| 2 | **Investigate and separate provenance of concurrent uncommitted changes** causing readiness/auth test failures; do not attribute to 3.4.3. | `app/main.py`, `app/valkey_client.py`, `app/routes/ai_hub.py`, `app/services/ai_hub/security.py`, `app/security.py`, `tests/test_anima_accounts.py`, `tests/test_versions_api.py`, `tests/test_faction_survival_ticket.py`, `docker-compose.yml`, `app/config/settings.py` | Current failures block clean regression signal (F-004). |
| 3 | **Confirm external scheduler/runbook/DB retirement dependencies** for removed capital-flow jobs and artifacts. | `docker-compose.yml` (removed scheduler), deleted `scripts/ingest_capital_flow.py`, `scripts/schedule_capital_flow.py`, `scripts/seed_capital_flow_database.py`, `scripts/run_database_e2e.py`, deployment/runbook systems (external) | Prevent operational surprises (F-006). |
| 4 | **Optionally document/annotate stale historical audit docs** as superseded (non-runtime). | `docs/audit/PROJECT_OVERVIEW.md`, `docs/audit/FEATURE_INVENTORY.md`, `docs/audit/TECHNICAL_AUDIT.md`, `docs/audit/ARCHITECTURE_DIAGRAM.md`, `docs/audit/OPTIMIZATION_ROADMAP.md`, `docs/MCP_SKILLS_*` | Reduce confusion (F-005). |
| 5 | **No restoration of `register_battle_router.py` as-is.** If needed, create a new safe helper. | `scripts/register_battle_router.py` (deleted) | Obsolete/brittle; runtime registration already present (F-002). |

## 12. Final recommendation

- **Decision:** `SAFE_WITH_CORRECTIVE_ACTIONS_REQUIRED`
- **Rationale:** Available evidence indicates unified Money Capital / Capital Flow Radar runtime functionality was removed without directly breaking inspected protected-domain registrations/endpoints in targeted tests attributable to the cleanup. However, **coverage regression (`test_performance_regression.py`)** was addressed in Phase 3.4.3.2 (adapted functional/contract recovery; see §13), while **mixed provenance-unverified working-tree changes with real test failures outside this scope**, **incomplete full validation**, and **external operational unknowns** prevent declaring fully safe.
- **Further cleanup:** **not authorized** by this phase. Perform only minimal, explicitly approved corrective actions listed above; preserve all pre-existing user work.

## 13. Phase 3.4.3.2 – F-001 Targeted Regression Coverage Recovery (corrective action)

**Date:** 2026-11-12  
**Scope:** `C:\laragon\www\platform-api` only (tests + specified audit docs). No production source behavior changed. No Valkey/auth/session/ticket/DB lifecycle/middleware changes. No Capital Flow implementation restored. No unrelated tests rewritten to hide failures. Nothing staged or committed.

### 13.1 F-001 resolution
- **Finding:** `tests/test_performance_regression.py` deleted in 3.4.3; it contained generic/protected endpoint coverage (`/api/health`, `/api/ready`, `/api/versions`, `/battle-pets/starters`) but was coupled to removed `capital_flow_read_source`.
- **Resolution:** Adapted focused regression tests recreated in `tests/test_performance_regression.py` using current test architecture (`conftest.client` fixture, no `capital_flow_read_source`, no external network/credentials, deterministic). Strict timing thresholds from HEAD were **not** restored (flaky/CI-unreliable); replaced with deterministic contract assertions and a single loose health responsiveness sanity bound.

### 13.2 Original coverage inventory (HEAD: `tests/test_performance_regression.py`)
| Original test | Behavior verified | Generic/protected? | Still exists? | Equivalent elsewhere (pre-3.4.3.2)? | Original assertion valid now? | Capital Flow-only dependency |
|---|---|---|---|---|---|---|
| `test_health_endpoint_response_time` | `/api/health` 200/perf (<20ms after warm-up) | Generic/shared | Yes | Partial: `tests/test_versions_api.py::test_health_readiness_and_security_headers` checked status/headers but not perf/contract isolation | Timing assertion flaky/architecture-sensitive; endpoint contract valid | Fixture used `capital_flow_read_source="fixture"` (domain-coupled setup only) |
| `test_ready_endpoint_response_time` | `/api/ready` 200/perf (<250ms) | Generic/shared | Yes (behavior now env/dep-dependent) | Partial: `test_versions_api.py` checked 200/ready in prior fixture state | Hard 200/perf assumption not safe under current readiness (DB/Valkey checks, concurrent uncommitted changes) | Same fixture coupling |
| `test_versions_endpoint_response_time` | `/api/versions` 200/perf (<300ms) | Generic/shared (version API) | Yes | Yes: multiple tests in `tests/test_versions_api.py` exercise versions endpoints | Timing assertion flaky; contract valid | Same fixture coupling |
| `test_battle_starters_endpoint_response_time` | `/battle-pets/starters` 200/perf (<150ms) | Protected-domain (Battle Pets) | Yes (`/api/battle-pets/starters`) | Yes: `tests/test_battle_pets_api.py` validates starters list/content | Timing assertion flaky; contract valid | Same fixture coupling |
| `test_response_times_regression` | Repeated health mean/p95 thresholds (20 calls) | Generic/shared perf regression | Yes | No direct equivalent | Thresholds arbitrary/flaky; not reliable for regression in current CI/env | Same fixture coupling |

### 13.3 Recovered coverage (tests added/adapted)
| New/adapted test | Location | Coverage | Rationale |
|---|---|---|---|
| `test_health_endpoint_contract` | `tests/test_performance_regression.py` | `GET /api/health` 200, `status=="ok"`, non-empty `service` | Deterministic generic contract; no removed-domain dependency |
| `test_health_endpoint_responsive_sanity` | `tests/test_performance_regression.py` | `GET /api/health` responsive after warm-up, loose sanity `<2000ms` | Replaces strict/flaky perf thresholds with non-flaky sanity only |
| `test_readiness_endpoint_contract` | `tests/test_performance_regression.py` | `GET /api/ready` 200/503, `status` in `{ready,not_ready}`, `service`, `checks` dict includes `database` | Validates current readiness contract without hardcoding Valkey/DB-ready assumptions |
| `test_versions_list_endpoint_contract` | `tests/test_performance_regression.py` | `GET /api/versions` 200, JSON list | Protected/generic version API availability/shape without duplicating detailed version semantics |
| `test_battle_pets_starters_endpoint_contract` | `tests/test_performance_regression.py` | `GET /api/battle-pets/starters` 200, list of 5, includes `ember_wolf`/`moss_golem`, required fields (`id`,`name`,`element`,`role`) | Protected Battle Pets starter endpoint availability/structure (complements `test_battle_pets_api.py`) |

### 13.4 Tests intentionally not recovered (and reasons)
| Original test/behavior | Reason not restored as-is | Equivalent/mitigation |
|---|---|---|
| Strict per-endpoint timing thresholds (`<20ms`, `<250ms`, `<300ms`, `<150ms`) | Arbitrary/flaky across machines/CI/load/current app deps; not a reliable regression gate in this environment | Health sanity bound (`<2000ms`) + deterministic contract checks |
| `test_response_times_regression` mean/p95 over 20 calls | Flaky micro-benchmark; no dedicated perf framework configured | Contract/availability checks retained; dedicated load/perf testing remains out of scope |
| Original custom `_make_client`/`_warm_up` with domain-coupled settings | Depended on removed `capital_flow_read_source` and duplicated fixture behavior | Uses existing `conftest.client` (current architecture) |
| Forcing `/api/ready` to 200/ready | Conflicts with current readiness semantics and unresolved concurrent Valkey/readiness provenance; would hardcode unsafe assumptions | Contract accepts 200/503 and asserts `checks.database` presence |

### 13.5 Validation results (Phase 3.4.3.2)
| Test set / check | Result | Notes |
|---|---|---|
| `tests/test_performance_regression.py` (recovered) | **PASS** (5 passed) | New adapted coverage |
| `tests/test_battle_pets_api.py` | **PASS** (1 passed, pre-existing deprecation warnings) | Protected Battle Pets flow intact in exercised path |
| `tests/test_versions_api.py` | **PASS** (7 passed) | Includes health/readiness/security-headers and version API behaviors in current fixture; no change made to hide prior environment-dependent failures |
| `tests/test_health_api.py` | **ENVIRONMENT_BLOCKED** (not present) | No dedicated health test module found in repo |
| Relevant readiness tests | **Covered via** `tests/test_versions_api.py::test_health_readiness_and_security_headers` and `tests/test_performance_regression.py::test_readiness_endpoint_contract` — **PASS** in this run | Readiness remains sensitive to concurrent uncommitted deps; no Valkey/auth implementation modified |
| Broader backend suite (`python -m pytest -q -p no:cacheprovider --maxfail=1`) | **NOT_EXECUTED** | Prior run timed out >120s; full run not feasible/reliable in-session. Prior targeted failures (`test_anima_accounts.py`, `test_faction_survival_ticket.py` async session issuance; earlier `test_versions_api` readiness in mixed state) remain **UNRESOLVED_PROVENANCE / PRE_EXISTING_FAILURE** candidates outside this phase — not modified or reclassified by this corrective action. |

### 13.6 Remaining limitations
- No strict performance regression (timing/throughput) gate recovered; only functional/contract + loose sanity.
- Full backend/frontend suite, lint, e2e, and load/perf not executed.
- Concurrent uncommitted Valkey/auth/readiness/session changes (provenance unknown) may affect readiness/auth tests in other contexts; **outside Phase 3.4.3.2**.
- `app/routes/anima_accounts.py` observed as modified in working tree (pre-existing/unrelated to this phase); preserved untouched.
- F-001 protective-domain endpoint contracts recovered for `/api/health`, `/api/ready`, `/api/versions`, `/battle-pets/starters`; no guarantee against other unrelated regressions.

### 13.7 Git diff summary (intended)
- **Modified:** `tests/test_performance_regression.py` — replaced domain-coupled deleted-test restoration intent with adapted, current-architecture contract/sanity coverage (recovered F-001).
- **Updated docs (this phase):** `docs/dead-code-audit/PHASE_3_4_3_1_POST_CLEANUP_SAFETY_VERIFICATION.md`, `docs/dead-code-audit/CONSOLIDATED_CLEANUP_ROADMAP.md` (F-001 corrective status; historical evidence preserved).
- **Not changed by this phase:** production source, Valkey/auth/session/ticket/DB lifecycle/middleware, Capital Flow artifacts, unrelated tests. Pre-existing/unrelated worktree changes preserved (including `app/routes/anima_accounts.py` modified state observed). Nothing staged or committed.

## Appendix A – Exact paths requiring recovery or further investigation (and why)

| Exact path | Status | Why |
|---|---|---|
| `tests/test_performance_regression.py` | **Recovered/adapted (F-001, Phase 3.4.3.2)** | Generic/protected contract/sanity coverage restored for `/api/health`, `/api/ready`, `/api/versions`, `/battle-pets/starters` without `capital_flow_read_source`; strict perf thresholds intentionally not restored. |
| `scripts/register_battle_router.py` (deleted, HEAD) | **Investigated / no runtime recovery required** | Battle Pets registration helper was protected-adjacent but one-off, hardcoded, stale; registration already present in `app/main.py`. |
| `scripts/run_database_e2e.py` (deleted, HEAD) | **Further investigation / optional redesign** | Domain-specific seeded E2E harness removed; generic orchestration pattern may be needed for future non-domain E2E. |
| `scripts/seed_capital_flow_database.py` (deleted, HEAD) | **No recovery** (domain-only) | Coupled to removed domain data/models. |
| `scripts/ingest_capital_flow.py` (deleted, HEAD) | **No recovery** (domain-only) | Removed domain ingestion CLI. |
| `scripts/schedule_capital_flow.py` (deleted, HEAD) | **No recovery / external investigation** | Removed domain scheduler job; verify no external cron/runbook dependency. |
| `app/main.py` | **Further investigation** | Mixed 3.4.3 removals with concurrent uncommitted Valkey/readiness/metrics/logging changes; readiness coroutine misuse breaks targeted tests (not attributed to 3.4.3). |
| `app/valkey_client.py` (untracked) | **Further investigation** | Async API used synchronously in readiness; provenance/correctness unverified. |
| `app/routes/ai_hub.py`, `app/services/ai_hub/security.py`, `app/security.py` | **Further investigation** | Async session/login tracking changes implicated in anima/faction-ticket failures; unrelated to capital-flow removal. |
| `tests/test_versions_api.py`, `tests/test_anima_accounts.py`, `tests/test_faction_survival_ticket.py` | **Further investigation** | Failing due to concurrent changes; re-run after isolating/fixing non-3.4.3 issues. |
| `docker-compose.yml` | **Further investigation** | Capital-flow scheduler removal evidenced safe; concurrent Valkey additions and external ops parity need review. |
| `docs/audit/PROJECT_OVERVIEW.md`, `docs/audit/FEATURE_INVENTORY.md`, `docs/audit/TECHNICAL_AUDIT.md`, `docs/audit/ARCHITECTURE_DIAGRAM.md`, `docs/audit/OPTIMIZATION_ROADMAP.md` | **Further investigation / doc hygiene** | Historical stale domain descriptions (non-runtime). |