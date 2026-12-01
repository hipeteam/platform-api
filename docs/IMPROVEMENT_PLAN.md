# Dev Tool Platform — Improvement Plan

Phased plan derived from the full source-code review. Each phase is independently assignable.

## Phase 1 — Backend correctness (low-risk)
- Remove write-on-GET in `svc-versions` `latest_version` (DONE)
- Convert reachable `.unwrap()` in `core-auth` ticket signing to `?` (DONE — `sign_ticket_payload`/`verify_and_consume_ticket` now use `?`)
- Retry on `is_latest` partial-unique-index conflict (DONE — `create_version` retries `uq_versions_product_single_latest`, fails fast on `(product_slug, version_number)`)
- Audit RLS policies in migration 0014 (DONE — sound & idempotent; `deny_all_client_roles` only targets `anon`/`authenticated`, owner/service-role unaffected)

Verified: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace` all pass.

## Phase 2 — Backend consistency
- Standardize all services on a store trait (versions pattern) (IN PLACE — `AuthStore`, `VersionsStore`, `LoveLabStore`, `RunPersistence` each have `PgPool` + in-memory test impls)
- REST DTO codegen (Rust -> TS) for `api-contracts` (IN PLACE — `ts-rs` + `cargo test -p api-contracts` regenerates `platform-web/src/types/generated/contracts.generated.ts`)
- Tighten CORS default (exact domains in prod env templates) (IN PLACE — `.env.production` / `.env.production.template` use exact domain placeholders)

## Phase 3 — Legacy cutover
- Remove `app/` (FastAPI) after parity verification
- Delete retired tables/columns per approved removals

## Phase 4 — Frontend data layer
- Replace module-level token state in `services/api.ts` with a store (DONE — `AuthTokenStore` singleton; public API unchanged, auth tests pass)
- Single auth store / scoped claims across core-auth, love-lab, ai-hub (DONE — Love Lab token moved into `AuthTokenStore` as an isolated slot; `setClaims`/`clearClaims`/`hasScope`/`hasRole` wired into `AuthContext` login/register/establishSession/clearSession; docs at `docs/AUTH_STORE_MATRIX.md`)
- Download URL single source of truth (IN PLACE — backend `build_download_url` is SSOT; frontend only echoes `download_url` from API responses)

## Phase 5 — Frontend quality
- Component tests for Backlog2RedminePage, ExtensionHubPage, AI Hub pages
- Origin validation on extension postMessage (DONE already present)
- Route consolidation `/anima-arena/slither` vs `/arena`

## Phase 6 — CI/CD
- Backend service container in Playwright CI job (DONE partial: protocol check)
- Contract regeneration check in CI (DONE)
- Run Playwright against Rust backend

## Phase 7 — Documentation
- Auth store matrix (which token authorizes which route) (DONE — `docs/AUTH_STORE_MATRIX.md`)
- Update AGENTS.md with new conventions (DONE — platform-api + platform-web)
