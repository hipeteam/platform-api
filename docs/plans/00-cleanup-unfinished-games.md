# Cleanup Old Games (`bonkimals`, `anima-arena` & `slither-arena`) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:subagent-driven-development` (recommended) or `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Xóa sạch toàn bộ code, assets, routes, configs, scripts và tests của 3 game cũ (`bonkimals`, `anima-arena` / `anima_arena`, và `slither-arena`) trên cả `platform-api` (Rust) và `platform-web` (React/Vite) mà **không làm hỏng** các module dùng chung (`core-auth`, `core-db`, `Layout`, `GameHubPage`, `@/core/realtime`) hay các dịch vụ nền tảng khác (`svc-ai-hub`, `svc-agentflow`, `svc-love-lab`, `svc-versions`, `svc-assets`, `birdie-bash`).

**Architecture:** Vì `SlitherArena` đang nằm gọn trong `platform-web/src/features/anima-arena/` và `platform-api/games/slither-arena/`, việc xóa đồng thời cả 3 game sẽ rất sạch và không cần bước tách trung gian. Thực hiện gỡ đăng ký ở Rust BE (`Cargo.toml`, `bin/platform-api`), xóa toàn bộ thư mục/assets/scripts/tests ở cả 2 repo, cập nhật CI/hooks và chạy full verification.

**Tech Stack:** Rust Cargo Workspace (`axum`, `tokio`, `sqlx`), React 18, Vite 8, TypeScript 5.8, React Router v7, MUI v5, Vitest, Playwright.

**Spec:** User Request — Nhiệm vụ A (Dọn dẹp `bonkimals`, `anima-arena` và `slither-arena`).

---

## Global Constraints

- **Không xóa DB migrations hay bảng SQL lịch sử:** Giữ nguyên `platform-api/migrations/0002_create_bonkimals_core.sql`, `platform-api/migrations/0009_create_slither_arena_tables.sql` và các bảng dữ liệu trong PostgreSQL theo nguyên tắc an toàn dữ liệu (`AGENTS.md §5`).
- **Không xóa module dùng chung:** Giữ nguyên `crates/core-auth` (bao gồm `issue_ticket`, `verify_and_consume_ticket`, `cleanup_expired_nonces` để tái sử dụng cho 4 game mới), `crates/core-db`, `crates/core-common`, `src/core/realtime`, `src/features/game-hub`, `src/components/Layout.tsx`.
- **Không dùng `--no-verify`:** CI parity (`cargo fmt/clippy/test` và `npm run verify:ci`) phải xanh hoàn toàn sau khi dọn dẹp.

## Review Focus

1. **Prometheus `/metrics` trong `bin/platform-api`:** `metrics_endpoint` đang đọc `state.bm_state.room_manager.list_rooms().len()`. Khi xóa `bm_state`, phải đổi sang metric chung `platform_api_game_rooms_active` (truyền `0` cho đến khi gắn 4 game mới) để giữ nguyên format Prometheus.
2. **CI & Git hooks đang build WASM cho `bm-sim`:** `.github/workflows/rust-ci.yml` và `.githooks/pre-push` có bước `cargo check -p bm-sim --target wasm32-unknown-unknown` và `wasm-pack build games/bonkimals/bm-sim`. Phải gỡ bỏ để CI và `git push` chạy sạch.
3. **File orphan `AccountSaveConflictDialog.tsx`:** `src/components/auth/AccountSaveConflictDialog.tsx` import từ `@/features/anima-arena/services/animaCloudSync` và không còn caller nào khác — cần xóa để tránh lỗi `tsc --noEmit`.
4. **Routes & Nav fallback:** `src/components/layout/navConfig.tsx` và `src/components/Layout.tsx` có logic nhận diện `/bonkimals`, `/anima-arena`, `/arena`. Cập nhật sang nhận diện immersive cho các route game mới dưới `/games/*`.
5. **Smoke & E2E tests:** `bin/platform-api/tests/router_smoke.rs` đang assert `/api/bonkimals/rooms`, `/api/battle-pets/starters`, `/api/slither/leaderboard`; `tests/playwright/game-hub.spec.ts` đang assert thẻ `Anima Arena` và `Bonkimals`. Phải cập nhật đồng bộ để toàn bộ test pass.

---

## Inventory tổng hợp các file/thư mục sẽ tác động

### A. Rust Backend (`platform-api`)

| Nhóm | Hành động | Đường dẫn chính xác |
|---|---|---|
| Crates & Maps | **Delete** | `games/bonkimals/` (`bm-protocol/`, `bm-sim/`, `bm-realtime/`, `maps/`) |
| Crates | **Delete** | `games/anima-arena/` |
| Crates | **Delete** | `games/slither-arena/` |
| Workspace config | **Modify** | `Cargo.toml` (gỡ 5 members: `games/anima-arena`, `games/bonkimals/*`, `games/slither-arena`; gỡ các workspace deps chỉ Bonkimals dùng như `rapier3d`, `nalgebra`, `wasm-bindgen`, `js-sys`, `console_error_panic_hook` sau khi grep xác nhận không crate nào khác dùng) |
| Composition root | **Modify** | `bin/platform-api/Cargo.toml` (gỡ `anima-arena`, `bm-realtime`, `slither-arena`) |
| Composition root | **Modify** | `bin/platform-api/src/app.rs` (gỡ `bm_state`, `bm_realtime::*`, `anima_arena::*`, `slither_arena::*`) |
| Metrics middleware | **Modify** | `bin/platform-api/src/middleware.rs` (đổi `platform_api_bonkimals_rooms_active` → `platform_api_game_rooms_active`) |
| Smoke tests | **Modify** | `bin/platform-api/tests/router_smoke.rs` (gỡ assert `/api/bonkimals/rooms`, `/api/battle-pets/starters`, `/api/slither/leaderboard`) |
| Shared auth (tùy chọn gọn) | **Modify** | `crates/core-auth/src/lib.rs` (gỡ `issue_bm_room_token`, `validate_bm_room_token`, `BmRoomClaims` và test tương ứng; **giữ nguyên** `issue_ticket`/`verify_and_consume_ticket`/`cleanup_expired_nonces`) |
| CI & Hooks | **Modify** | `.github/workflows/rust-ci.yml`, `.githooks/pre-push` (gỡ bước `bm-sim` wasm32 & `wasm-pack`) |
| Loadtest scripts | **Delete** | `scripts/loadtest/bonkimals-ws-load.k6.js` |

### B. Frontend (`platform-web`)

| Nhóm | Hành động | Đường dẫn chính xác |
|---|---|---|
| Feature modules | **Delete** | `src/features/bonkimals/` (bao gồm `wasm/`, `three/`, `maps/`, `transport/`, `pages/`, `hooks/`, `components/`, `services/`) |
| Feature modules | **Delete** | `src/features/anima-arena/` (xóa trọn bộ cả Anima Arena lẫn `SlitherArena.tsx`, `components/slither/*`, `slither*.ts`) |
| Route pages | **Delete** | `src/pages/AnimaArenaPage.tsx` |
| Orphan auth dialog | **Delete** | `src/components/auth/AccountSaveConflictDialog.tsx` |
| Routing & Nav | **Modify** | `src/routes/app-router.tsx`, `src/components/Layout.tsx`, `src/components/layout/navConfig.tsx`, `src/features/game-hub/game-catalog.ts` |
| Build & Config | **Modify** | `vite.config.ts` (gỡ `bonkimalsDevPreviewPlugin`), `package.json` (gỡ script `build:wasm`) |
| Public assets | **Delete** | `public/assets/bonkimals/`, `public/assets/models/beasts/`, `public/assets/textures/ground/`, `public/sfx/bonkimals/`, `public/beast-data.json`, `public/beast-evolution-matrix.html` |
| Assets manifest | **Modify** | `src/data/assets-manifest.json` (xóa các key thuộc `bonkimals/`, `models/beasts/`, `textures/ground/`) |
| Tooling scripts | **Delete** | `scripts/build-wasm.mjs`, `scripts/facing-audit-shots.mjs`, `scripts/generate-bonkimals-glb.mjs`, `scripts/blender/`, `scripts/apply_bio_fixes.py`, `scripts/inspect_catalog_evo.py`, `scripts/read_rabbit.py`, `scripts/read_targets.py`, `scripts/review_all_evolutions.py`, `scripts/sync_evolution_data.py` |
| Tooling scripts | **Modify** | `scripts/verify-changed.mjs` (gỡ mapping scope `bonkimals`/`anima-arena`) |
| E2E tests | **Delete** | `tests/playwright/anima-arena.spec.ts`, `tests/playwright/bonkimals*.spec.ts` (7 files) |
| E2E tests | **Modify** | `tests/playwright/game-hub.spec.ts`, `tests/playwright/ui-ux-baseline-audit.spec.ts` |

---

## Step-by-step Tasks

### Task 1: Gỡ bỏ `bonkimals`, `anima-arena` & `slither-arena` trên Rust Backend (`platform-api`)

**Files:**
- Delete: `platform-api/games/bonkimals/`
- Delete: `platform-api/games/anima-arena/`
- Delete: `platform-api/games/slither-arena/`
- Delete: `platform-api/scripts/loadtest/bonkimals-ws-load.k6.js`
- Modify: `platform-api/Cargo.toml`
- Modify: `platform-api/bin/platform-api/Cargo.toml`
- Modify: `platform-api/bin/platform-api/src/app.rs`
- Modify: `platform-api/bin/platform-api/src/middleware.rs`
- Modify: `platform-api/bin/platform-api/tests/router_smoke.rs`
- Modify: `platform-api/crates/core-auth/src/lib.rs` (gỡ `issue_bm_room_token`/`validate_bm_room_token`/`BmRoomClaims` nếu không còn caller)
- Modify: `platform-api/.github/workflows/rust-ci.yml`
- Modify: `platform-api/.githooks/pre-push`

- [ ] **Step 1:** Xóa `games/bonkimals/`, `games/anima-arena/`, `games/slither-arena/`, `scripts/loadtest/bonkimals-ws-load.k6.js`.
- [ ] **Step 2:** Cập nhật `Cargo.toml` (gỡ 5 workspace members và các workspace deps không còn crate nào dùng).
- [ ] **Step 3:** Cập nhật `bin/platform-api/Cargo.toml`, `src/app.rs` (xóa `bm_state`, `bm_realtime::*`, `anima_arena::*`, `slither_arena::*`, truyền `active_rooms = 0` vào `render_prometheus`), và `src/middleware.rs` (đổi tên metric sang `platform_api_game_rooms_active`).
- [ ] **Step 4:** Cập nhật `bin/platform-api/tests/router_smoke.rs`: xóa assert `/api/bonkimals/rooms`, `/api/battle-pets/starters`, `/api/slither/leaderboard`; giữ nguyên các route nền tảng (`/api/health`, `/api/ready`, `/metrics`, `/api/auth/me`, `/v1/models`, `/api/ai-hub/*`, `/api/admin/agentflow/*`, `/api/love-lab/*`, `/api/versions`).
- [ ] **Step 5:** Cập nhật `.github/workflows/rust-ci.yml` và `.githooks/pre-push` để bỏ bước kiểm tra `bm-sim` WASM.
- [ ] **Step 6:** Chạy xác minh Rust BE:
  - Run: `cargo check --workspace`
  - Run: `cargo clippy --workspace --all-targets -- -D warnings`
  - Run: `cargo test --workspace`
  - Expected: Toàn bộ pass với 0 errors và 0 warnings.

### Task 2: Xóa mã nguồn, routes và cấu hình 3 game cũ trên Frontend (`platform-web`)

**Files:**
- Delete: `platform-web/src/features/bonkimals/`
- Delete: `platform-web/src/features/anima-arena/`
- Delete: `platform-web/src/pages/AnimaArenaPage.tsx`
- Delete: `platform-web/src/components/auth/AccountSaveConflictDialog.tsx`
- Modify: `platform-web/src/routes/app-router.tsx` (gỡ `RequireBonkimalsPlayer`, `BonkimalsLobbyPage`, `BonkimalsRoomPage`, `AnimaArenaPage` và các route `/bonkimals*`, `/anima-arena*`, `/arena`)
- Modify: `platform-web/src/features/game-hub/game-catalog.ts` (gỡ entries `anima-arena` và `bonkimals`, giữ lại `birdie-bash`)
- Modify: `platform-web/src/components/Layout.tsx` (gỡ `isBonkimalsLobby` floating home link)
- Modify: `platform-web/src/components/layout/navConfig.tsx` (gỡ `isArenaImmersive` & `isBonkimals`; giữ logic nhận diện `navKey = 'games'` cho `/games*`)
- Modify: `platform-web/vite.config.ts` (gỡ `bonkimalsDevPreviewPlugin`)
- Modify: `platform-web/package.json` (gỡ script `build:wasm`)

- [ ] **Step 1:** Xóa 4 thư mục/file nguồn của `bonkimals`, `anima-arena` (kèm `slither-arena`) và `AccountSaveConflictDialog.tsx`.
- [ ] **Step 2:** Cập nhật `app-router.tsx`, `game-catalog.ts`, `Layout.tsx`, `navConfig.tsx`, `vite.config.ts`, `package.json`.
- [ ] **Step 3:** Grep kiểm tra toàn bộ `platform-web/src/` không còn import broken nào tới `bonkimals`, `anima-arena` hay `slither`.
- [ ] **Step 4:** Chạy kiểm tra type & lint:
  - Run: `npm run typecheck && npm run lint`
  - Expected: 0 errors.

### Task 3: Dọn assets, scripts và Playwright E2E tests liên quan (Frontend)

**Files:**
- Delete: `platform-web/public/assets/bonkimals/`
- Delete: `platform-web/public/assets/models/beasts/`
- Delete: `platform-web/public/assets/textures/ground/`
- Delete: `platform-web/public/sfx/bonkimals/`
- Delete: `platform-web/public/beast-data.json`, `platform-web/public/beast-evolution-matrix.html`
- Delete: `platform-web/scripts/blender/`, `scripts/build-wasm.mjs`, `scripts/facing-audit-shots.mjs`, `scripts/generate-bonkimals-glb.mjs`, `scripts/*_evo*.py`, `scripts/apply_bio_fixes.py`, `scripts/read_rabbit.py`, `scripts/read_targets.py`, `scripts/review_all_evolutions.py`
- Delete: `platform-web/tests/playwright/anima-arena.spec.ts`, `tests/playwright/bonkimals*.spec.ts`
- Modify: `platform-web/src/data/assets-manifest.json` (gỡ entry của bonkimals/beasts/ground)
- Modify: `platform-web/scripts/verify-changed.mjs`
- Modify: `platform-web/tests/playwright/game-hub.spec.ts`, `tests/playwright/ui-ux-baseline-audit.spec.ts`

- [ ] **Step 1:** Xóa các thư mục assets/sfx/scripts/tests liệt kê ở trên.
- [ ] **Step 2:** Cập nhật `src/data/assets-manifest.json`, `scripts/verify-changed.mjs`, `tests/playwright/game-hub.spec.ts` (chỉ assert `Birdie Bash` cho tới khi thêm 4 game mới), và `ui-ux-baseline-audit.spec.ts`.

### Task 4: Xác minh cuối cùng toàn hệ thống (Definition of Done)

- [ ] **Step 1 (Rust BE):**
  ```bash
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  ```
  Expected: Toàn bộ pass, 0 warnings, `bin/platform-api` smoke test pass.
- [ ] **Step 2 (Frontend):**
  ```bash
  npm run verify:ci
  ```
  Expected: `check:deps`, `typecheck`, `lint`, `vitest run`, và `vite build` đều pass 100%.
- [ ] **Step 3 (Cross-check):**
  - Xác nhận không có thay đổi ngoài phạm vi trên `core-auth` (login/logout/me), `svc-ai-hub`, `svc-agentflow`, `svc-love-lab`, `svc-versions`, `svc-assets`.
  - Xác nhận `/games` hiển thị sạch sẽ, không còn bất kỳ dấu vết nào của `bonkimals`, `anima-arena` hay `slither-arena`.
