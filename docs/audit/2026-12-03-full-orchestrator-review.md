# Independent Security & QA Audit — Local-First Agent Orchestrator (Phase 0 → 7, 9)

**Ngày audit:** 2026-12-03
**Auditor:** Principal Security & QA Reviewer (độc lập, không tham gia implement)
**Phạm vi:**
- Plan: `docs/superpowers/plans/2026-12-01-local-first-agent-orchestrator.md`
- Spec: `docs/superpowers/specs/2026-12-01-local-first-agent-orchestrator-design.md`
- Repo: `platform-api` (HEAD `d812573`) + `platform-web` (HEAD `afa1c97`)
- Phase 8 (Tauri) bỏ qua theo yêu cầu (chưa có phê duyệt).

**Nguyên tắc:** Mặc định NGHI NGỜ. Chỉ tin code/diff tự đọc và lệnh/payload tự chạy. Không sửa code triển khai.

---

## VERDICT: `REJECT`

Có **1 finding mức Cao còn mở** (mật độ/tree đã commit không chứa các bản vá bảo mật Phase 9.3 — xem F-01). Theo quy tắc "còn finding mức Cao -> bắt buộc REJECT", verdict là REJECT. Các finding còn lại là Trung bình/Thấp và **không** phải lỗi thiết kế sâu — phần lớn code đã đúng và test pass; vấn đề chính là **chưa commit** và vài lỗi vận hành process.

> Lưu ý: Toàn bộ thay đổi bảo mật Phase 9.3 ĐÃ tồn tại trong working tree và ĐÃ pass test, nhưng **chưa được commit**. HEAD hiện tại vẫn còn các lỗ hổng mà Phase 9.3 tuyên bố đã fix. Chỉ cần commit + xử lý F-02/F-03 là có thể chuyển sang APPROVE.

---

## Trạng thái từng Phase

| Phase | Nội dung | Trạng thái thực tế | Ghi chú |
|---|---|---|---|
| 0 | ToS matrix + tool passthrough | **Đã xong** | `docs/AI_HUB_TOS_MATRIX.md` đủ nguồn/URL/ngày/phân loại + dòng "Đã duyệt: 2026-12-01". `tool_passthrough.rs` 9 test PASS (JSON/SSE/Anthropic). |
| 1 | AgentFlow qua AI Hub | **Đã xong** | `llm_client` không log key/Authorization; `executor` route `ai-hub` qua `chat_turn`, provider cũ giữ nguyên; `repo::ensure_default_ai_hub_provider` idempotent; `ProviderFormDialog` ẩn key/base URL khi `ai-hub`. |
| 2 | Protocol & queue lease | **Đã xong (code) / THIẾU xác minh DB** | `af-protocol` serde OK; migration 0015 idempotent; `claim` dùng `FOR UPDATE SKIP LOCKED`; `reap_expired` trả lease 1 lần + KHÔNG re-queue tool mutating; so sánh token hằng thời gian (`subtle`). **11 test DB (gồm 20-claim đồng thời) bị ignore vì thiếu `TEST_DATABASE_URL` → KHÔNG chạy được ở môi trường này.** |
| 3 | Daemon `af-runtime` security | **Đã xong (code) / lệch nhẹ** | jail/redact/exec/fs/approval gate đều mạnh; 0 shell spawn ở production; 7 `kill_on_drop(true)`. **Nhưng các bản vá jail `..` parse-time + bỏ panic nằm ở working tree, chưa commit (F-01).** `redact.rs` dùng `.expect()` ở static regex (ngoài test) — lệch câu chữ (F-07). |
| 4 | Tool-calling loop + smoke | **Đã xong (code) / THIẾU smoke** | `tool_loop` đủ max_iterations/token/repeat≥3/malformed/cancel/redact + cap 16k model_review + 429 no-failover; 16 test PASS. **Smoke E2E (`scripts/af-runtime-smoke.mjs`) KHÔNG chạy được: cần Postgres local (`af_runtime_smoke`) + binary đã build.** |
| 5 | MCP stdio | **Đã xong / lệch plan** | Allowlist command, sanitize mô tả (strip control + cap 256), one-shot spawn+shutdown (kill_on_drop). **Lệch: plan yêu cầu "restart ≤3 lần/10 phút"; thực tế là one-shot (0 restart) — an toàn hơn nhưng lệch đặc tả (F-05).** |
| 6 | Worktree/verify/bundle/handoff + UI | **Đã xong / có lỗi vận hành** | worktree (tối đa 2, `.wt/`, `_target` chung, mutex per-repo); review_bundle (denylist `.env*`/`*.pem`/`*.key`/`.ssh`, redact armor/bearer/key, 200 KiB, deterministic); open_ide (chỉ `.wt/`, CLI cấu hình, không shell); UI có loading/empty/error/403, không `as any`/`@ts-ignore`, không thêm npm dep. **verify.rs thiếu `kill_on_drop` (F-02); exec.rs đọc output sau `wait()` (F-03).** |
| 7 | Pipeline review | **Đã xong (code) / chưa commit** | Template DAG không có bước tự `git push`/`git merge`; có thêm bước `validate_no_git_ops`; `model_review` phụ thuộc verify+bundle; cap token 16k + 429 no-retry. **Thay đổi `templates.ts`/`templates.test.ts` chưa commit (F-08).** |
| 9 | CI parity & hygiene | **Đã chạy** | api: fmt PASS, clippy PASS, test 302 pass/13 ignored; wasm N/A (bm-sim đã xóa). web: verify:ci PASS (205 test, build OK), playwright 126 pass/2 skip/4 fail (4 fail đều `auth-login` pre-existing, 0 lỗi orchestrator). **Working tree bẩn ở cả 2 repo (F-01/F-08).** |

---

## Bảng Finding

| ID | Mức | Phase | File:dòng | Mô tả | Cách tái hiện | Đề xuất sửa |
|---|---|---|---|---|---|---|
| F-01 | **Cao** | 3,9 | `bin/af-runtime/src/jail.rs:37-46`, `crates/svc-agentflow/src/api/command_queue.rs:353-387`, `crates/svc-agentflow/src/api/loop_guard.rs:145`, `bin/af-runtime/src/tools/worktree.rs:123` | Các bản vá bảo mật Phase 9.3 (jail chặn `..` parse-time + bỏ `.unwrap()` panic; reap KHÔNG re-queue tool mutating; redact thêm `ghu_/ghs_/glpat_`; worktree bỏ `.unwrap()`) **chỉ có trong working tree, CHƯA commit**. HEAD `d812573` vẫn còn lỗ hổng. Plan tick Phase 9.3 "Đã fix" nhưng tree đã commit không phản ánh. | `git -C platform-api status` → thấy `M jail.rs`, `M command_queue.rs`, `M loop_guard.rs`, `M worktree.rs`; `git diff HEAD -- bin/af-runtime/src/jail.rs` cho thấy parse-time `..` guard chỉ là uncommitted. Checkout HEAD rồi chạy `rejects_embedded_parent_component` sẽ FAIL. | Commit các thay đổi working tree (đã pass test) vào nhánh; đảm bảo HEAD chứa đầy đủ bản vá trước khi merge/push. |
| F-02 | TB | 6 | `bin/af-runtime/src/tools/verify.rs:107-124` | `run_verify_step` chạy `Command::output()` dưới `timeout` nhưng **không đặt `kill_on_drop(true)`**. Khi verify timeout (20 phút), process con (cargo/npm) bị mồ côi, tiếp tục chạy. Plan liệt kê test `verify_timeout_kills_tree` nhưng **test này không tồn tại** trong file. | Đọc `verify.rs:107-116` — không có `kill_on_drop`. So với `exec.rs:79` có. | Thêm `.kill_on_drop(true)` vào `Command` trong `run_verify_step`; thêm test `verify_timeout_kills_tree` thực sự. |
| F-03 | TB | 3 | `bin/af-runtime/src/tools/exec.rs:99-105` | `run_exec` gọi `child.wait()` TRƯỚC khi đọc `child.stdout/stderr`. Với output > ~64KB (pipe buffer), child block khi ghi, `wait()` treo → trả `TIMEOUT` sau 30s thay vì thu output. `cargo test`/`clippy` thường vượt ngưỡng này → lỗi chức năng. | Đọc `exec.rs` lines 99-105: `child.wait()` rồi mới `read_and_process_output(child.stdout.take())`. | Đọc stdout/stderr đồng thời (tokio::join! trên `read_to_end`) trước/song song với `wait()`, hoặc dùng `tokio::process::Command::output()` có `kill_on_drop(true)`. |
| F-04 | TB | 3 | `bin/af-runtime/Cargo.toml:29-40` | Daemon thêm ~9 crate ngoài tập workspace: `clap 4`, `directories 5`, `zeroize 1`, `rand 0.8`, `regex 1`, `once_cell 1`, `dashmap 5`, `tempfile 3`, `tokio-test 0.4`. Vi phạm guardrail "không thêm crate dependency ngoài workspace" (spec P-12). `tokio-test` **không dùng** (cargo cảnh báo `unused dependency`). | `git diff HEAD -- Cargo.toml` (không có) vs `bin/af-runtime/Cargo.toml`; `cargo test` in `warning: unused dependency tokio-test`. | Ghi nhận phê duyệt cho các crate này (đều là crate chuẩn, không typosquat) hoặc thay bằng crate đã có; **xóa `tokio-test`** khỏi dev-deps. |
| F-05 | Thấp | 5 | `bin/af-runtime/src/mcp.rs:153-217` | Plan Task 5 yêu cầu "restart tối đa 3 lần/10 phút"; thực tế `run_mcp_call` là one-shot (spawn→call→shutdown, 0 restart). An toàn hơn nhưng lệch đặc tả; test `mcp_run_call_is_one_shot_no_auto_restart` chỉ là comment, không assert hành vi. | Đọc `mcp.rs:153-167` + test 351-366. | Cập nhật plan/đặc tả để phản ánh one-shot (an toàn hơn), hoặc bổ sung supervisor nếu cần. |
| F-06 | Thấp | 2,4 | `crates/svc-agentflow/tests/command_queue.rs`, `scripts/af-runtime-smoke.mjs` | 11 test DB (gồm `twenty_concurrent_claimers_get_disjoint_commands`, `reap_*`, `migration_0015_applies_twice`) và smoke E2E **không chạy** do thiếu `TEST_DATABASE_URL`/Postgres local. Các bảo đảm concurrency/idempotency/reap chưa được xác minh runtime ở môi trường audit. | `cargo test --workspace` → `test result: ok. 0 passed; 11 ignored`. | Chạy với Postgres disposable (`TEST_DATABASE_URL`) + `node scripts/af-runtime-smoke.mjs` trong CI/local có DB. |
| F-07 | Thấp | 3 | `bin/af-runtime/src/redact.rs:5-74` | Dùng `.expect()` trong static `Lazy<Regex>` ở production (không phải `#[cfg(test)]`), lệch câu "không unwrap/expect ngoài test". An toàn (regex literal hợp lệ, compile-time). | `rg "expect\(" bin/af-runtime/src/redact.rs`. | Chấp nhận (regex hằng) hoặc dùng `Regex::new(...).ok()`/lazy fallback; cập nhật tài liệu. |
| F-08 | Thấp | 7,9 | `platform-web/src/features/agentflow/templates.ts`, `templates.test.ts` | Bổ sung bước `validate_no_git_ops` (tăng cường guard no-push/merge) nhưng **chưa commit**. Plan tick Phase 7 xong. | `git -C platform-web status` → `M templates.ts`, `M templates.test.ts`. | Commit thay đổi; cập nhật plan. |
| F-09 | Thấp | 6 | `RuntimesPage.tsx`, `WorktreesPage.tsx` | Không xử lý `prefers-reduced-motion` cục bộ (dựa vào MUI/global media query). Trang không có animation riêng nên không có chuyển động để giảm — chấp nhận được. | `rg "reduced-motion" RuntimesPage.tsx WorktreesPage.tsx` → 0. | Không bắt buộc; có thể thêm `useReducedMotion` nếu sau này thêm animation. |
| F-10 | Thấp | 9 | cả 2 repo | Working tree bẩn (nhiều file `M`/`??`) trong khi plan đánh dấu hoàn tất; rủi ro nhầm lẫn khi merge/đánh giá. | `git status --short` cả 2 repo. | Commit/tách rõ các thay đổi còn lại trước khi chốt nhánh. |

---

## Đã xác minh bằng lệnh (output thật)

### platform-api

`cargo fmt --all -- --check`
```
FMT_EXIT=0
```

`cargo clippy --workspace --all-targets -- -D warnings`
```
warning lines: 0
error lines: 0
Finished count: 2
```
(PASS — 0 warning, 0 error. Lưu ý: cảnh báo `unused dependency tokio-test` là cargo build lint, không nằm trong tập `-D warnings` của clippy nên không làm clippy fail — xem F-04.)

`cargo test --workspace --no-fail-fast` (tóm tắt từ log)
```
FAILED lines: 0
error[ lines: 0
Total passed: 302
ignored total: 13
```
- af-runtime: 87 passed; svc-agentflow lib: 35; tool_loop: 16; command_queue: 11 ignored (DB); router_wiring: 11 passed/1 ignored; svc-ai-hub: 49 + tool_passthrough 9 + gateway_fallback 6 + ...; core-auth 23; platform-api 6+2; v.v.
- 13 ignored = test phụ thuộc `TEST_DATABASE_URL` (Postgres) — **không chạy** ở môi trường này.

`cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown`
```
games exists: True  (chỉ .gitkeep)
bm-sim exists: False
```
→ **N/A**: `bm-sim`/Bonkimals đã bị xóa (commit `d812573`); không còn crate wasm. Không chạy được (đúng như plan).

Audit grep Phase 3:
```
=== shell spawn (expect 0) ===
exit=1   (0 kết quả — PASS)
=== kill_on_drop(true) count === 7
```
`Command::new("cmd")` chỉ xuất hiện trong `#[cfg(test)]` (jail.rs:352, mod.rs:231, worktree.rs:474). Production chỉ spawn allowlist/git/IDE/MCP.

ToS grep Phase 6:
```
rg -i "sendkeys|clipboard|cookie|session" bin/af-runtime  → exit 1 (0 kết quả — PASS)
```

### platform-web

`npm run verify:ci`
```
> tsc --noEmit            (PASS)
> eslint ...              (PASS)
> vitest run --run        Test Files 30 passed (30) / Tests 205 passed (205)
> vite build              ✓ built in 6.12s
```

`npx playwright test`
```
4 failed
2 skipped
126 passed (5.3m)
```
4 fail đều thuộc `auth-login` (cloud-save 401 toast) — **pre-existing**, không liên quan orchestrator. `agentflow-runtimes.spec.ts` (320px, pairing token, worktree actions) đều PASS. 0 lỗi agentflow/runtime.

Secret scan diff (cả 2 repo): 0 secret.

---

## Không thể xác minh (lý do)

1. **Concurrency/lease/reap/idempotency DB (Phase 2) và E2E smoke (Phase 4):** 11 integration test + `scripts/af-runtime-smoke.mjs` cần PostgreSQL local (`TEST_DATABASE_URL`, DB `af_runtime_smoke`). Môi trường audit không có Postgres → các bảo đảm "20 claim đồng thời không trùng", "reap trả lease đúng 1 lần", "không command kẹt running sau smoke" **chưa được xác minh runtime** (chỉ đọc code + test tồn tại).
2. **wasm32 check:** N/A do `bm-sim` đã bị xóa — không còn crate để kiểm tra.
3. **Playwright 4 fail `auth-login`:** là lỗi pre-existing ngoài phạm vi orchestrator; không xác minh như hồi quy (đã xác nhận 0 fail thuộc agentflow).

---

## Kết luận

Code orchestrator (Phase 0–7) về cơ bản **đúng và an toàn**: jail/allowlist/redact/approval-gate/queue-lease/review-bundle/handoff đều được thiết kế tốt và test unit pass; CI parity api (fmt/clippy/test) và web (verify:ci) đều PASS. Tuy nhiên:
- **F-01 (Cao):** các bản vá bảo mật Phase 9.3 chưa commit → HEAD còn lỗ hổng → **REJECT** cho tới khi commit.
- **F-02/F-03 (TB):** cần thêm `kill_on_drop` cho verify và sửa đọc output exec để tránh treo/orphan.
- **F-04 (TB):** hợp thức hóa dependency mới (xóa `tokio-test`).

Sau khi xử lý F-01..F-04 và commit toàn bộ working tree (F-08/F-10), có thể chuyển sang **APPROVE-WITH-CHANGES**.

---

## Remediation (2026-12-03, sau "fix")

Đã sửa các finding code (không commit — F-01/F-08 vẫn cần user commit):

| ID | Trạng thái | Thay đổi | Xác minh lại |
|---|---|---|---|
| F-02 | **Đã sửa** | `verify.rs`: thêm `.kill_on_drop(true)` cho `run_verify_step`; tách tham số `timeout_secs`; thêm test `verify_timeout_kills_process` (sleep 30s, timeout 1s → trả lỗi timeout, child bị kill). | `cargo test -p af-runtime` → 88 passed (gồm `verify_timeout_kills_process`). |
| F-03 | **Đã sửa** | `exec.rs`: đọc stdout/stderr **đồng thời** với `child.wait()` qua `tokio::join!` dưới `timeout`, tránh deadlock pipe buffer; giữ `kill_on_drop(true)` + kill khi timeout. | `cargo test -p af-runtime` → các test exec (env/redact/timeout/cancel) PASS. |
| F-04 | **Đã sửa (một phần)** | Xóa dev-dependency `tokio-test` (không dùng) khỏi `bin/af-runtime/Cargo.toml`. Các crate runtime còn lại (clap/dashmap/regex/once_cell/...) là cần thiết cho daemon — cần user phê duyệt chính sách (vẫn là finding chính sách). | `cargo clippy --workspace --all-targets -- -D warnings` → 0 warning (cảnh báo `unused dependency` biến mất). |
| F-01 | **Chưa xử lý** | Cần user commit các bản vá bảo mật đang ở working tree (jail `..` parse-time, reap mutating, redact, worktree). Không tự commit theo guardrail. | — |
| F-05..F-10 | Chưa xử lý | Thấp / lệch đặc tả / commit — để team quyết. | — |

**Re-verify sau fix:**
```
cargo fmt --all -- --check                       → FMT_EXIT=0
cargo clippy --workspace --all-targets -D warnings → CLIPPY_EXIT=0 (warn=0, err=0)
cargo test -p af-runtime                          → 88 passed; 0 failed
```