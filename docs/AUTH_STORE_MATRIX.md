# Auth Store Matrix — which token/credential authorizes which route

## 1. Backend credentials (`platform-api`)

| Credential | Secret | Issued by | Consumed by / authorizes | TTL | Revocation |
|---|---|---|---|---|---|
| Session JWT (`access_token`) | `JWT_SECRET` (`jwt_secret`) | `POST /api/auth/login` (`core-auth::AuthService::issue_session_token`) | Bearer on API requests; `GET /api/auth/me`; admin-gated routes (`require_admin` → `admin`/`owner`/`super_admin`) | 24h | `ai_hub_admin_sessions` (revoked on logout/password change) |
| Session cookie (`devnexus_session`) | `JWT_SECRET` | `POST /api/auth/login` (HttpOnly) | Sent automatically by Axios (`withCredentials: true`); refresh via `POST /api/auth/refresh` | 24h | Same session table |
| Bonkimals WebSocket ticket | `BONKIMALS_TICKET_SECRET` (`ticket_secret`) | `core-auth::issue_ticket` → HMAC-SHA256 body + single-use nonce in `bonkimals_ticket_nonces` | Bonkimals WS join; verified+consumed once by `verify_and_consume_ticket` | 120s | Nonce consumed on first use; hourly `cleanup_expired_nonces` |
| Room JWT (`issue_bm_room_token`) | `JWT_SECRET` | `core-auth::issue_bm_room_token` | Bonkimals room auth | 24h | JWT expiry (no server-side revocation) |

### Route → credential mapping (backend)
- `POST /api/auth/login`, `POST /api/auth/refresh`, `GET /api/auth/me` — session JWT + cookie.
- `GET /api/versions/*` (public read) — no credential; mutations (`POST/PUT/DELETE`) — admin session JWT via `require_admin`.
- `GET/POST /api/ai-hub/*`, `GET/POST /api/v1/*` — AI Hub identity/session (see ai-hub docs).
- `GET /api/health`, `GET /api/ready`, `/metrics` — no credential.
- `WS /api/bonkimals/*` — Bonkimals ticket nonce + room JWT.

### Notes
- `core-auth::sign_ticket_payload` and `verify_and_consume_ticket` HMAC construction now propagate errors via `?` (no `.unwrap()`/`.expect()`) — Phase 1.
- `svc-versions` `create_version` retries on `uq_versions_product_single_latest` partial-unique conflict (race on `is_latest`) — Phase 1.
- RLS: migration `0014` enables RLS with `deny_all_client_roles` (`anon`/`authenticated` → `USING (false)`); owner/service-role sqlx access unaffected (no `FORCE`).

## 2. Frontend token stores (`platform-web`)

| Store | Location | State held | Authorizes | Populated by |
|---|---|---|---|---|
| `AuthTokenStore` (singleton) | `src/services/api.ts` | `accessToken` (JWT bearer), `refreshPromise`, `refreshIsForeground` | All relative `/api` Axios requests (bearer) + `withCredentials: true` session cookie | `refreshAuthSession` (`/auth/refresh`), `establishSession` (lib AuthContext) |
| `AuthContext` | `src/lib/auth-context.tsx` | `user`/`status` + delegates token to `AuthTokenStore` | Primary app auth; `login`/`register`/`logout`/`establishSession` | `refreshAuthSession`, `/auth/me` |
| `AiHubAuthContext` | `src/features/ai-hub/auth-context.tsx` | `token` (mirrors `getAccessToken()`), `identity` | AI Hub admin routes (`ai_hub:admin` scope for `admin`/`owner`) | `getAccessToken()` / `auth.establishSession` |
| Legacy localStorage tokens | `readLegacyToken()` in `api.ts` | `ai_hub_admin_token`, `anima_cloud_token` | Fallback refresh credential | Migrated away on refresh (`clearLegacyTokens`) |

### Route → store mapping (frontend)
- `/api/*` via `api` (Axios) — `AuthTokenStore.accessToken` bearer + session cookie; auto-refresh on 401 via `refreshAuthSession`.
- AI Hub admin (`/api/ai-hub/admin/*`) — `AiHubAuthContext.token` + `admin`/`owner` role check.
- Love Lab — `setAccessToken`/`getAccessToken`/`clearAccessToken` on `AuthTokenStore`.
- AgentFlow realtime (`features/agentflow/api/realtime.ts`) — `getAccessToken()`.
- Anima cloud sync (`features/anima-arena/services/animaCloudSync.ts`) — `getAccessToken()`/`setAccessToken()`.
- Bonkimals — WS ticket from backend; no frontend long-lived bearer.

## 3. Single source of truth
- Token state: `AuthTokenStore` in `src/services/api.ts` (module-level raw `let` variables replaced by the store — Phase 4). All consumers call `getAccessToken`/`setAccessToken`/`clearAccessToken`, so there is one canonical token.
- Download URL: backend `svc-versions::build_download_url` is the single source; the frontend only echoes `version.download_url` / `latestVersion.download_url` returned by the API (Phase 4 — no frontend URL reconstruction).
