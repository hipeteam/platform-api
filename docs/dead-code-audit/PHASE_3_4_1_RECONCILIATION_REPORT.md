# Phase 3.4.1 – Audit Evidence Reconciliation & Repository Verification

**Date:** 2026-11-12  
**Mode:** READ-ONLY verification (no cleanup/refactor/env/dependency/infra/app-code changes).  
**Scope:** `platform-api` and `platform-web` only.

## 1. Workspace structure verification

**Confirmed target directories present:** `C:\laragon\www\platform-api\`, `C:\laragon\www\platform-web\` (both `d-----`).

**Additional entries observed in `C:\laragon\www\` (reported, not assumed project repos for this audit):** directories `agent-local`, `Backlog2Redmine`, `cdk-assets`, `cdk-assets - Copy`, `couix-api`, `couix-api - Copy`, `couix-cms-front`, `couix-cms-front - Copy`, `couix-documents`, `couix-extension`, `couix-extension - Copy`, `couix-playwright`, `do3-product`, `do3-product-dev`, `mcp-server`, `selenium-grid`, `t2c`; file `Config_VPN_2025_T11.ovpn`.

**No parent Git repository assumed. No root-level `.github/`, `.vscode/`, `apps/`, or `docs/` required outside the two target repos.** Internal `.github/`, `apps/`, `docs/`, infra/config audited inside each repository where present.

## 2. Repository identity and Git baseline

| Field | platform-api | platform-web |
|---|---|---|
| Actual absolute path | `C:\laragon\www\platform-api` | `C:\laragon\www\platform-web` |
| Git root (`rev-parse --show-toplevel`) | `C:/laragon/www/platform-api` | `C:/laragon/www/platform-web` |
| Current branch | `master` | `master` |
| HEAD commit | `9244140b02537765d649bcd919ddbc0592838b7b` (`Add project configuration, dependencies, and comprehensive tests`) | `53b903242ef934490c34e25dcbee9888823fbdee` (`refactor: streamline Love Lab API authentication and session management`) |
| Remotes (redacted) | `origin https://github.com/conghiep1997/platform-api.git` (fetch/push) | `origin https://github.com/conghiep1997/platform-web.git` (fetch/push) — **remote repo name differs from local directory name** |
| Working tree status (snapshot) | Modified: `.env.example`, `app/config/settings.py`, `app/main.py`, `app/observability.py`, `app/routes/battle_pets.py`, `app/services/anima_save_guard.py`, `tests/test_anima_accounts.py`. Untracked: `app/deprecation.py`, `app/feature_flags.py`, `app/metrics.py`, `docs/MCP_SKILLS_INTEGRATION_AUDIT.md`, `docs/dead-code-audit/`, `tests/test_batch5_observability_reliability.py`, `tests/test_pvp_4v4_battle.py`. | 27 modified files (docs + Anima Arena/Faction Survival components/services/pages) and 24 untracked files (phase docs, Anima Arena presentation/catalog/test assets, Faction Survival game feel/nameplates/tests) — see git status evidence in this session. |
| Matches historical audit context? | **NOT_VERIFIABLE.** Phase 1–3.3.1 source docs not found; prior audits may have used different naming/workspace. Remote/local naming is `platform-api`. | **NOT_VERIFIABLE.** Remote name is `platform-web` while local dir is `platform-web`; prior evidence may have referenced different paths/repos. |

**Observed worktrees (from earlier Phase 3.4 session, not modified):** detached worktree pools under `C:\Users\HiepNC\.local\share\kilo\worktree-pool\...` for backend/frontend at same HEADs.

## 3. Scheduler workflow reconciliation

**Verification scope:** `platform-api/.github/workflows/` contains `ci.yml` only. `platform-web/.github/workflows/` contains `ci.yml` only.

**Searches performed (both repos):** `world-boss-scheduler`, `event-wake`, `/api/scheduler/event-wake`, `REALTIME_SERVICE_URL`, `SCHEDULER_SECRET` (file-content search). Results:
- `world-boss-scheduler.yml`: **not found** in either repo.
- `world-boss-scheduler` filename/string: **not found** in git history (`git log --all --name-status --diff-filter=A|D -- '*world-boss-scheduler*'` returned no entries in backend; frontend history search returned none).
- `event-wake` / `/api/scheduler/event-wake`: present in backend (`app/routes/realtime_ops.py`, tests, README, AGENTS, docs/audit, `apps/realtime/README.md`, `.env.example` comments/context); **not found** in frontend.
- `SCHEDULER_SECRET`: present in backend settings/config/docs/tests/env example; **not found** in frontend.
- `REALTIME_SERVICE_URL`: referenced in backend `README.md` as GitHub Actions secret target for scheduler wake to FastAPI public base URL (historical/deployment guidance text), but **not found** in backend app code/config, workflows, compose, or frontend.

**Alternative scheduler implementation:** FastAPI endpoint `POST /api/scheduler/event-wake` exists and is tested (`app/routes/realtime_ops.py`, `tests/test_realtime_ops.py`). No in-repo GitHub Actions workflow invoking it.

**Status (exactly one):** **NOT_VERIFIABLE** (with strong indication of **DIFFERENT_REPOSITORY_OR_WORKSPACE** for the previously documented workflow artifact).

**Evidence/rationale:** Prior audit claim of `.github/workflows/world-boss-scheduler.yml` cannot be confirmed in current repos or their git history. The workflow may have existed in a different repository/workspace, been removed before current history scope, or never persisted here. External scheduler infrastructure may replace it (unknown). **Do not classify as obsolete or external-only without evidence.**

## 4. Historical audit documentation reconciliation

**Expected directory:** `platform-api/docs/dead-code-audit/` **exists** (contains untracked files). `platform-web/docs/dead-code-audit/` **not found**.

**Documents found:**
| Document | Backend path | Frontend path | Tracked | Git history | Notes |
|---|---|---|---|---|---|
| `CONSOLIDATED_CLEANUP_ROADMAP.md` | **Not found in filesystem/search** at verification time | not found | no | not found | Referenced/claimed by Phase 3.4 response and pointers, but file absent now; discrepancy recorded |
| `CLEANUP_ROADMAP.md` | `docs/dead-code-audit/CLEANUP_ROADMAP.md` (473 B, 2026-11-12 10:09:49, untracked) | not found | no | none found | Pointer file |
| `DEAD_CODE_INVENTORY.md` | `docs/dead-code-audit/DEAD_CODE_INVENTORY.md` (362 B, untracked) | not found | no | none found | Pointer file |
| `DEPENDENCY_IMPACT_ANALYSIS.md` | `docs/dead-code-audit/DEPENDENCY_IMPACT_ANALYSIS.md` (385 B, untracked) | not found | no | none found | Pointer file |
| `PHASE_3_4_1_RECONCILIATION_REPORT.md` | created by this phase (this report) | n/a | no (new) | n/a | |

**Not found (backend and frontend, recursive filename search):** `PROJECT_INVENTORY.md`, `OBSOLETE_SERVICES.md`, `ROOT_RESOURCE_INVENTORY.md`, `ENVIRONMENT_VARIABLE_AUDIT.md`, `ROOT_DEPENDENCY_MAP.md`.

**Search scope:** recursive file enumeration under `C:\laragon\www\platform-api` and `C:\laragon\www\platform-web` for expected filenames; direct inspection of `docs/dead-code-audit/`; `git ls-files`/`git log -- docs/dead-code-audit` in both repos (no tracked/history entries found for dead-code-audit docs).

**Conclusion:** expected Phase 1–3.3.1 deliverables were not located/persisted in current repos. **No claim of deletion without proof**; possible never persisted, moved outside repos, or produced in different workspace.

## 5. Backend inventory scope

**Inspected categories (evidence-based):**
- App source/routes/services/models/schemas/config: `app/` (routers registered in `app/main.py`; domains include versions, capital-flow, ai-hub/gateway, love-lab, pet-world, battle-pets, faction-survival, slither-arena, anima accounts/auth, realtime ops).
- Realtime/nested app: `apps/realtime/README.md` (retirement note) plus `dist/`, `node_modules/` present on disk.
- DB/migrations: `alembic/`, `alembic.ini`, migration SQL/helpers.
- Scripts: `scripts/` (capital-flow scheduling/ingest/seed, migration helpers, quota agents, DB/e2e helpers, etc.).
- Config/env: `.env.example`, `app/config/settings.py`, `app/config/cors.py`.
- Dependencies/manifests: `requirements.txt`, `requirements-dev.txt`, `pyproject.toml`.
- Docker/infra: `Dockerfile`, `docker-compose.yml`.
- CI/CD: `.github/workflows/ci.yml`, `.github/dependabot.yml`.
- Tests: `tests/` (including untracked/new files in working tree).
- Docs: `docs/` (`audit/*`, `AI_HUB_IDENTITY_CONFIG.md`, `API_VERSIONING.md`, `ui-implementation-baseline.md`, untracked `MCP_SKILLS_INTEGRATION_AUDIT.md`, `dead-code-audit/` pointers).
- Generated/local artifacts present: `__pycache__/`, `.pytest_cache/`, `dev-tool-platform.db`, `var/` (gitignored patterns apply).

**Classification posture:** Active protected domains unchanged; no folder treated as dead solely due to absent direct import. Candidate-level detail remains in Phase 3.4 consolidated roadmap intent (file missing) and unresolved without reissuing it here.

## 6. Frontend inventory scope

**Inspected categories (evidence-based):**
- Source: `src/` (app/router/pages/features/components/services/lib/assets/styles/types).
- Routes/pages/features: `App.tsx`, `src/routes/`, `src/pages/`, domain features including `anima-arena`, `faction-survival`, game hub, auth, etc.
- API/WS: `src/services/api.ts` (`VITE_API_URL`/proxy), Anima realtime hook/client, faction-survival/slither WS clients.
- Config/build: `vite.config.ts`, `tsconfig*`, `package.json`, `eslint` config, `nginx.conf`, `Dockerfile`.
- CI/CD: `.github/workflows/ci.yml`.
- Tests: `tests/`, Playwright config, Vitest usage per package scripts.
- Docs/static/public: `docs/` (many phase/feature docs, including untracked phase docs), `public/`, assets.
- Generated/local: `dist/`, `node_modules/`, `playwright-report/`, `test-results/`, `tmp*`, `debug.log`.

**DEV-gated prototypes:** `src/routes/app-router.tsx` gates Faction Survival prototype pages by `import.meta.env.DEV` (protected pending product/design approval).

## 7. Git worktree provenance

**Method:** compared current `git status`, `git diff --stat`, untracked lists, recent logs, and prior Phase 3.4 baseline notes. No git reset/restore/checkout clean/stage/commit/stash performed.

### Backend
| Path(s) | Current status | Baseline comparison | Provenance assessment |
|---|---|---|---|
| `app/routes/battle_pets.py`, `app/services/anima_save_guard.py`, `tests/test_anima_accounts.py` | M | Also modified in Phase 3.4 snapshot | **Pre-existing/ongoing (likely before Phase 3.4)**; not audit-only |
| `.env.example`, `app/config/settings.py`, `app/main.py`, `app/observability.py` | M | Not in earlier Phase 3.4 reported baseline (earlier showed 2M+1??) | **PROVENANCE_UNKNOWN** (may be post-3.4 work, parallel changes, or restored/continued edits) |
| `app/deprecation.py`, `app/feature_flags.py`, `app/metrics.py`, `tests/test_batch5_observability_reliability.py` | ?? | Not previously reported | **PROVENANCE_UNKNOWN** |
| `tests/test_pvp_4v4_battle.py` | ?? | Present in earlier snapshot | **Pre-existing untracked / PROVENANCE_UNKNOWN ownership** (not dead code) |
| `docs/MCP_SKILLS_INTEGRATION_AUDIT.md` | ?? | Not previously reported | **PROVENANCE_UNKNOWN** (audit/documentation-related?) |
| `docs/dead-code-audit/` (pointers; consolidated report missing) | ?? | Directory/docs activity from Phase 3.4; contents differ now | **Partially Phase 3.4 audit artifacts (pointers)** + **PROVENANCE_UNKNOWN** for missing consolidated file |

### Frontend
| Path(s) | Current status | Baseline comparison | Provenance assessment |
|---|---|---|---|
| 27 modified + 24 untracked files under `docs/`, `src/features/anima-arena/**`, `src/features/faction-survival/**`, `src/pages/AnimaArenaPage.tsx` | M/?? | Consistent in count/nature with Phase 3.4 snapshot (large pre-existing working set) | **Pre-existing user/feature work (ongoing implementation/docs/tests), likely before or independent of Phase 3.4**; individual file provenance **PROVENANCE_UNKNOWN** without deeper attribution — protected |

**All pre-existing user work protected. No assumptions made that untracked/modified files are dead or audit-only.**

## 8. Environment variable evidence

| Variable | Defined in | Consumed in (file:line) | Consumer type | Required | Example status | Security | Proposed action |
|---|---|---|---|---|---|---|---|
| `CORS_ORIGIN_REGEX` | Not found in current settings/code/env examples | `docs/audit/PROJECT_OVERVIEW.md:96` (historical mention only) | Documentation (stale/historical) | Unknown | Missing | Non-secret | **INSUFFICIENT_EVIDENCE** (do not remove; reconcile docs if approved later) |
| `VITE_APP_BASE_URL` | Not found | Not found in backend/frontend source/config | Unknown | Unknown | Missing | Non-secret | **INSUFFICIENT_EVIDENCE** |
| `APP_PORT` | `app/config/settings.py:16` (`app_port: int = 8000`) | Settings field; no direct runtime consumer found in search | Runtime/config (potential) | Optional | Not applicable | Non-secret | **REVIEW_EXTERNAL_USAGE** (may map from env naming externally) |
| `PORT` | Platform/Docker convention | `Dockerfile:9` (`${PORT:-8000}`), `main.py:6` (`os.getenv("PORT","8000")`), `README.md:187`, `docs/ui-implementation-baseline.md:8` | Runtime/Docker/Deploy docs | Conditional (hosting) | Not applicable | Non-secret | **KEEP / DOCUMENT** |
| `POSTGRES_PASSWORD` | External/operator `.env` for compose | `docker-compose.yml:7,20,46` | Docker/infra | Required (compose) | Not applicable (secret) | Secret | **KEEP** (infra-scoped) |
| `ANIMA_TOKEN_SECRET` | Not in `.env.example`/settings | `app/routes/anima_accounts.py:175` (`os.environ.get(...)` with dev fallback) | Runtime | Conditional/Unknown in prod | Missing | Secret | **ADD_TO_EXAMPLE / REVIEW_EXTERNAL_USAGE** |
| `TICKET_SECRET` | Not in `.env.example`/settings | `app/routes/battle_pets.py:508` (`os.environ.get` with placeholder fallback) | Runtime | Conditional/Unknown | Missing | Secret | **REVIEW_EXTERNAL_USAGE / RENAME (intent-confirmed)** |
| `FACTION_SURVIVAL_TICKET_SECRET` | `.env.example:12`, `app/config/settings.py:70`, prod validation `app/main.py:80` | `settings`, `main.py`, tests/docs, faction survival ticket logic | Runtime | Required in production | Present | Secret | **KEEP / DOCUMENT** |
| `REALTIME_WS_URL` | Not in `.env.example`/settings | `app/routes/battle_pets.py:509` | Runtime | Optional | Missing | Non-secret/Unknown | **REVIEW_EXTERNAL_USAGE / DOCUMENT** |
| `REALTIME_SERVICE_URL` | Not in app env/config | `README.md:139` (GitHub Actions secret guidance text) | External/CI (claimed) / docs | Unknown | Not applicable | Unknown (possibly sensitive endpoint) | **INSUFFICIENT_EVIDENCE / REVIEW_EXTERNAL_USAGE** |
| `SCHEDULER_SECRET` | `.env.example:7`, `app/config/settings.py:71` | `app/routes/realtime_ops.py`, `tests/test_realtime_ops.py`, docs/README/AGENTS | Runtime/API auth, External scheduler secret (expected) | Conditional/Required for secure wake | Present | Secret | **KEEP / DOCUMENT / REVIEW_EXTERNAL_USAGE** |
| `CAPITAL_FLOW_READ_SOURCE` | `settings:50`, `.env`/compose set `database` | `app/main.py:64`, `app/routes/capital_flow.py:37`, compose, scripts/tests | Runtime/Docker/Script/Test | Required `database` in prod | Implicit via config/docs | Non-secret | **KEEP** |
| `CAPITAL_FLOW_RAW_STORAGE_ROOT` | `settings:34`, compose | `docker-compose.yml:30,47`, storage services (by config) | Runtime/Docker | Optional w/ default | Not in example | Non-secret | **KEEP / DOCUMENT** |
| `OPENAI_API_KEY` | `settings:52`, compose passthrough | compose, AI research config/services (expected) | Runtime/External API | Optional | Not in example | Secret | **KEEP / DOCUMENT** |
| `AI_RESEARCH_PROVIDER` | `settings:51`, compose | compose, AI research config | Runtime | Optional/default | Not in example | Non-secret | **KEEP** |
| `OPENAI_RESEARCH_MODEL` | `settings:53`, compose | compose, AI research config | Runtime | Optional/default | Not in example | Non-secret | **KEEP** |
| `ADMIN_API_KEY` | `.env.example:8`, `settings:72` | `app/routes/realtime_ops.py`, docs/tests | Runtime/API auth | Conditional | Present | Secret | **KEEP / DOCUMENT** |
| `AI_HUB_AUTH_ISSUER` | `.env.example:17`, `settings:58` | settings, compose, auth config/docs | Runtime/Docker | Conditional (prod identity) | Present | Non-secret/config | **KEEP / DOCUMENT** |
| `AI_HUB_AUTH_AUDIENCE` | `.env.example:18`, `settings:59` | settings, compose, auth config/docs | Runtime/Docker | Conditional | Present | Non-secret/config | **KEEP / DOCUMENT** |
| `AI_HUB_AUTH_JWKS_URL` | `.env.example:19`, `settings:60` | settings, compose, auth config/docs | Runtime/Docker | Conditional | Present | Non-secret/config | **KEEP / DOCUMENT** |
| `AI_HUB_AUTH_REQUIRED` | `.env.example:20`, `settings:61` | settings, compose/docs | Runtime/Docker | Conditional | Present | Non-secret | **KEEP / DOCUMENT** |
| `WORLD_BOSS_WAKE_LEAD_SECONDS` | `.env.example:24`, `settings:75` | settings/scheduler behavior | Runtime | Optional/default | Present | Non-secret | **KEEP** |
| `WORLD_BOSS_KEEPALIVE_INTERVAL_SECONDS` | `.env.example:25`, `settings:76` | settings/scheduler behavior | Runtime | Optional/default | Present | Non-secret | **KEEP** |
| `WORLD_BOSS_GRACE_PERIOD_SECONDS` | `.env.example:26`, `settings:77` | settings/scheduler behavior | Runtime | Optional/default | Present | Non-secret | **KEEP** |

**Discrepancies noted:** `APP_PORT` vs `PORT` not identical (settings vs container/process env). `TICKET_SECRET` vs `FACTION_SURVIVAL_TICKET_SECRET` distinct consumers/names; must not be merged without intent confirmation. `REALTIME_SERVICE_URL` appears in README guidance but not implemented in app/workflows. `CORS_ORIGIN_REGEX` only in historical audit doc text. Frontend `VITE_API_URL` is active; `VITE_LOVE_LAB_PASSWORD` appears in frontend `.env.example` only (no runtime consumer found earlier). No secret values exposed.

## 9. Protected domain verification

All listed domains remain **protected/preserved** by policy: Capital Flow Radar, Backlog2Redmine (consumer verification required before endpoint removal), AI Hub/AI Gateway, Love Lab, Pet World, Battle Pets, Anima Arena and authentication, Faction Survival gameplay, Slither Arena, version APIs and GitHub release flow, FastAPI realtime/WebSocket, and World Boss scheduler/wake mechanisms (endpoint exists in FastAPI; workflow artifact unresolved).

**Special rules applied:** GoPet Online treated as historical name for active game functionality (**not retired**). Money Capital **unresolved** and not equated with Capital Flow Radar. `platform-api/apps/realtime/**` not removable without production deployment/ownership verification. DEV-gated Faction Survival prototypes require product/design approval. Operational scripts/migration helpers require owner/runbook verification. No external dependency classified unused based only on repo search.

## 10. Classification reconciliation

| Group (Phase 3.4) | Prior count | Reconciled status | Rationale |
|---|---:|---|---|
| ACTIVE | 58 groups | **Preserved (insufficient evidence to revise)** | Active domains/infra still evidenced; working tree changes increase uncertainty but not proof of obsolescence |
| SAFE_TO_REMOVE | 0 | **Preserved** | No candidate meets full removal evidence bar |
| REVIEW_BEFORE_REMOVE (R1–R11) | 11 | **Preserved** | `apps/realtime` artifacts, script/migration helpers, DEV prototypes, env/doc/secret naming concerns remain review items |
| UNCERTAIN | 14 | **Preserved (likely understated)** | Missing consolidated report, provenance gaps, scheduler workflow non-verifiability, and new untracked backend/frontend files increase uncertainty |
| HISTORICAL | 6 | **Preserved** | Retirement notes/docs/ephemeral artifacts still applicable |
| EXTERNAL_DEPENDENCY_UNKNOWN | 9 | **Preserved (likely understated)** | `REALTIME_SERVICE_URL`/world-boss scheduler workflow, secret stores, external schedulers, consumers, and deployments remain unverified |

**Env action counts:** not recomputed as definitive due to evidence gaps and missing consolidated source-of-truth file; prior plan should be treated **unverified** until consolidated roadmap is restored/reconciled.

## 11. Unresolved discrepancies

1. `CONSOLIDATED_CLEANUP_ROADMAP.md` reported as created in Phase 3.4 is **missing** from `docs/dead-code-audit/` at verification time.
2. Backend working tree differs materially from Phase 3.4 reported baseline (additional modified/untracked files, including `.env.example`, `app/main.py`, `app/config/settings.py`, `app/observability.py`, new app modules/tests/docs). Provenance **PROVENANCE_UNKNOWN** for several items.
3. `world-boss-scheduler.yml` previously identified but absent in both repos and git history searched; `REALTIME_SERVICE_URL` referenced in README only — scheduler artifact status **NOT_VERIFIABLE**.
4. Phase 1–3.3.1 audit documents not found; pointer docs exist but canonical prior inventories/audits unavailable.
5. Frontend remote (`platform-web.git`) vs local directory (`platform-web`) naming mismatch; historical context match uncertain.
6. `docs/audit/PROJECT_OVERVIEW.md` still mentions `CORS_ORIGIN_REGEX` while current settings/code do not define it (historical/stale doc signal).

## 12. External approval requirements

- Ops/platform: confirm world-boss scheduler implementation/location (GitHub Actions/external), `REALTIME_SERVICE_URL` usage, deployment of `apps/realtime` artifacts, hosting env injection (`PORT`, secrets).
- Security: review/approve handling of `SCHEDULER_SECRET`, `FACTION_SURVIVAL_TICKET_SECRET`, `TICKET_SECRET`, `ANIMA_TOKEN_SECRET`, `ADMIN_API_KEY`, `OPENAI_API_KEY`, SMTP/IdP credentials.
- Backend/frontend owners: confirm provenance/intent of current untracked and modified work; Backlog2Redmine consumer verification; prototype retention.
- DBA/ops: migration helper and operational script runbook ownership.
- Product/design: DEV-gated Faction Survival prototype decisions.

## 13. Recommended next phase

**`RECONCILIATION_COMPLETE_WITH_UNRESOLVED_ITEMS` follow-up (read-only/planning):** (1) restore or re-create authoritative `CONSOLIDATED_CLEANUP_ROADMAP.md` from approved evidence without disturbing user changes; (2) obtain external confirmations for scheduler workflow/secrets/deployments and `apps/realtime`; (3) establish provenance for current backend/frontend working tree changes; (4) only then propose `P3-DISC-01` discovery actions for explicit approval. **No cleanup authorized.**

## 14. Explicit list of files modified by this phase

- **Created:** `C:\laragon\www\platform-api\docs\dead-code-audit\PHASE_3_4_1_RECONCILIATION_REPORT.md`

**No other files created, modified, deleted, renamed, staged, or reformatted by this phase.** `CONSOLIDATED_CLEANUP_ROADMAP.md` was not updated because it was not found; discrepancy recorded above.
