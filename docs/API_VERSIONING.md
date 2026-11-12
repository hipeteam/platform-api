# API Versioning Strategy — DevNexus Backend

**Repository:** `C:\Projects\dev-tool-platform\dev-backend`
**Status:** Documented — no code changes required for this strategy record.
**Audit reference:** H7 in OPTIMIZATION_ROADMAP.md

## Current State

| Router | Prefix | Mount | Evidence |
|---|---|---|---|
| versions | `/api` | `app.include_router(versions.router, prefix="/api")` | `app/main.py:166` |
| capital-flow | `/api` | `app.include_router(capital_flow.router, prefix="/api")` | `app/main.py:167` |
| ai-hub | `/api` | `app.include_router(ai_hub.router, prefix="/api")` | `app/main.py:168` |
| love-lab | `/api` | `app.include_router(love_lab.router, prefix="/api")` | `app/main.py:170` |
| pet-world | `/api` | `app.include_router(pet_world.router, prefix="/api")` | `app/main.py:171` |
| battle-pets | `/api` | `app.include_router(battle_pets.router, prefix="/api")` | `app/main.py:172` |
| faction-survival | `/api` | `app.include_router(faction_survival.router, prefix="/api")` | `app/main.py:173` |
| slither-arena | `/api` | `app.include_router(slither_arena.router, prefix="/api")` | `app/main.py:175` |
| anima-accounts (auth) | `/api` | `app.include_router(anima_accounts.auth_router, prefix="/api")` | `app/main.py:176` |
| anima-accounts (accounts) | `/api` | `app.include_router(anima_accounts.accounts_router, prefix="/api")` | `app/main.py:177` |
| anima-accounts (router) | `/api` | `app.include_router(anima_accounts.router, prefix="/api")` | `app/main.py:178` |
| gateway | `/v1` | `app.include_router(gateway.router)` | `app/main.py:169` |
| realtime-ops | (no prefix) | `app.include_router(realtime_ops.router)` | `app/main.py:174` |

The gateway router (`app/routes/gateway.py:18`) defines `APIRouter(prefix="/v1", tags=["ai-gateway"])`, so its full paths are `/v1/models` and `/v1/chat/completions`.

## Recommended Strategy

### Principle
Preserve all existing API contracts unchanged. Introduce versioning only for new endpoints or breaking changes.

### Path Pattern
- Existing endpoints: retain `/api/<domain>` prefix (no change)
- New versioned endpoints: use `/api/v1/<domain>` pattern
- Gateway-style endpoints: retain `/v1` prefix for AI gateway (already versioned)

### Migration Path (when breaking changes are needed)
1. Add new endpoint under `/api/v1/<domain>`
2. Keep existing `/api/<domain>` endpoint operational (deprecated)
3. Add `Deprecation` and `Sunset` response headers to deprecated endpoint (see L6)
4. Remove deprecated endpoint after sunset period with product approval

### Frontend Coordination
Frontend types and API clients must be updated in lockstep with any backend versioning change. Per `AGENTS.md` cross-application contract rules, endpoint paths must remain aligned between backend schemas and frontend types.

### Open Questions (NEEDS_CONFIRMATION)
- Should `/api/v1/` be introduced for all new endpoints, or only for domains with anticipated breaking changes?
- What sunset period should apply to deprecated endpoints?
- Is header-based versioning (e.g., `API-Version` header) preferred over path-based versioning?
