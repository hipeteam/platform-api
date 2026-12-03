# Bảng điều phối & Prompt theo Phase: Kilo Desktop App ↔ GitHub Copilot Extension

**Plan gốc:** [`2026-12-01-local-first-agent-orchestrator.md`](./2026-12-01-local-first-agent-orchestrator.md)  
**Spec:** [`../specs/2026-12-01-local-first-agent-orchestrator-design.md`](../specs/2026-12-01-local-first-agent-orchestrator-design.md)  
**Hiện trạng:** Phase 0 (spike) & Phase 1 đã xong (`a7137d6 (api)` / `6ff40b4 (web)`). Phase 8 (Tauri) **bỏ qua** (chờ duyệt riêng).

---

## 1. Sơ đồ phân công & Thứ tự chạy (tránh xung đột file)

| Lượt | Kilo Desktop App | GitHub Copilot Extension (VS Code) | Ghi chú đồng bộ |
|---|---|---|---|
| **Đợt 0 (Tiền kiểm)** | **Verify & Audit Phase 0 + Phase 1** (`bf76f33`, `a7137d6`, `6ff40b4`) | *(Chờ kết quả hoặc cùng rà ToS matrix)* | Chốt nền tảng trước khi code Phase 2 |
| **Đợt 1 (Tuần tự)** | *(Nghỉ hoặc chuẩn bị đọc Spec)* | **Phase 2** (`crates/af-protocol`, `migrations/0015`, `svc-agentflow/command_queue.rs`) | Xong Phase 2 → commit & push/merge để Kilo có `af-protocol` |
| **Đợt 2 (Song song)** | **Phase 3** (`bin/af-runtime/*`, `docs/AF_RUNTIME_SECURITY.md`) | **Phase 4 — Task 4.1** (`svc-agentflow/tool_loop.rs`, mock runtime) | Không đụng chung file (`bin/af-runtime` vs `svc-agentflow`) |
| **Đợt 3 (Nối tiếp)** | **Phase 5** (`bin/af-runtime/src/mcp.rs`) | **Phase 4 — Task 4.2** (`scripts/af-runtime-smoke.mjs` chạy thật với `af-runtime` của Phase 3) | Task 4.2 dùng binary `af-runtime` sau khi Phase 3 commit |
| **Đợt 4 (Song song)** | **Phase 6 — Backend/Daemon (Tasks 6.1–6.3)** (`worktree.rs`, `verify.rs`, `0016`, `review_bundle.rs`, `open_ide.rs`) | **Phase 6 — Frontend UI (Task 6.4)** (`platform-web`: `RuntimesPage`, `WorktreesPage`, Playwright) + **Phase 7** (Template & quota guard) | Kilo sửa `platform-api`, Copilot sửa `platform-web` (+ `templates_seed.rs` / `tool_loop.rs` sau khi 6.2 xong) |
| **Đợt 5 (Test & Review chéo)** | **Cross-Review & Test chéo** phần của Copilot (Phase 2, 4, 6.4, 7) | **Cross-Review & Test chéo** phần của Kilo (Phase 3, 5, 6.1–6.3) | Mỗi bên xuất báo cáo vào `docs/audit/` |
| **Đợt 6 (Chốt hạ)** | **Phase 9 (Backend CI + A1–A12)** | **Phase 9 (Web CI + Playwright + Acceptance doc)** | Đạt khi 0 finding Cao, A1–A12 PASS |

> **Lưu ý chống đụng độ trên Windows:** Nếu chạy Đợt 2 hoặc Đợt 4 **song song**, nên cho 1 bên chạy trên `git worktree` riêng (dùng chung `CARGO_TARGET_DIR`) hoặc chạy tuần tự từng đợt trên cùng nhánh chính để tránh lock `Cargo.lock` / `target/`.

---

## 1.5. Prompt Đợt 0 — Verify & Audit lại Phase 0 & Phase 1 (Dùng cho Kilo hoặc Copilot)

```text
Bạn là Reviewer độc lập (không tham gia implement Phase 0 & Phase 1).
NHIỆM VỤ: Kiểm tra, chạy lại test và audit toàn bộ Phase 0 & Phase 1 của plan:
  c:\laragon\www\platform-api\docs\superpowers\plans\2026-12-01-local-first-agent-orchestrator.md
Spec đối chiếu:
  c:\laragon\www\platform-api\docs\superpowers\specs\2026-12-01-local-first-agent-orchestrator-design.md

Mặc định NGHI NGỜ: chỉ tin những gì tự đọc diff và tự chạy lệnh được. KHÔNG tự sửa code (chỉ báo cáo finding nếu có).

PHẠM VI KIỂM TRA:
1. Phase 0 (commit `bf76f33` hoặc các commit liên quan):
   - Đọc `docs/AI_HUB_TOS_MATRIX.md`: kiểm tra từng dòng nguồn (Gemini API free, Groq, DeepSeek, OpenRouter free, Ollama/LM Studio, Kilo, Antigravity, ChatGPT/Claude app, MCP server, CLI chính thức) có đủ URL nguồn + ngày tra cứu + phân loại `{Tự động hóa | Handoff-only | Cấm}` không; có mục nào chưa được user ghi `"Đã duyệt: <ngày>"` ở cuối file không.
   - Đọc `crates/svc-ai-hub/tests/tool_passthrough.rs` và diff `crates/svc-ai-hub/src/`: xác nhận đủ >= 5 test (`chat_completions_forwards_tools_field`, `response_tool_calls_roundtrip_non_stream`, `sse_tool_call_deltas_reassemble_in_order`, `role_tool_message_with_tool_call_id_forwarded`, `anthropic_messages_tool_use_maps_to_tool_calls`) và không phá hợp đồng `/v1/*`.
   - Tự chạy:
     - `cargo test -p svc-ai-hub`
     - `cargo clippy -p svc-ai-hub --all-targets -- -D warnings`
     - `rg "tool" crates/svc-ai-hub/tests`

2. Phase 1 (commit `a7137d6` ở `platform-api` và `6ff40b4` ở `platform-web`):
   - Kiểm tra diff `git show a7137d6` (và các commit Phase 1 liên quan ở `platform-api`):
     - `crates/svc-agentflow/src/api/llm_client.rs`: đủ >= 6 test theo plan (`resolve_target_ai_hub_uses_internal_url`, `resolve_target_legacy_provider_unchanged`, `chat_turn_parses_plain_content`, `chat_turn_parses_tool_calls`, `chat_turn_http_error_is_err_without_secret_in_message`, `chat_turn_timeout`).
     - `executor.rs` (`try_invoke_provider`) và `repo.rs` (`ensure_default_ai_hub_provider` idempotent): giữ tương thích ngược provider cũ (không phải `ai-hub`), không làm lộ API key / `Authorization` header trong thông báo lỗi hay log (`rg "Authorization" crates/svc-agentflow/src`).
   - Kiểm tra diff `git show 6ff40b4` ở `c:\laragon\www\platform-web`:
     - `ProviderFormDialog.tsx`, `types.ts`, `schemas.ts`, `schemas.test.ts`: khi `type=ai-hub` ẩn ô key/base URL, hiện ghi chú đi qua AI Hub; không dùng `as any`, `@ts-ignore`, không thêm dependency mới.
   - Tự chạy:
     - `cargo fmt --all -- --check`
     - `cargo clippy -p svc-agentflow --all-targets -- -D warnings`
     - `cargo test -p svc-agentflow`
     - `cd c:\laragon\www\platform-web && npm run verify:changed -- --scope=agentflow`

ĐẦU RA BẮT BUỘC (ghi vào `docs/audit/2026-12-01-phase0-1-verify.md`):
- Verdict: `APPROVE` / `APPROVE-WITH-CHANGES` / `REJECT`
- Bảng Finding (nếu có): `ID | Mức (Cao/TB/Thấp) | File:dòng | Mô tả | Bằng chứng/Lệnh tái hiện | Đề xuất sửa`
- Mục "Đã xác minh bằng lệnh" kèm output thật của toàn bộ lệnh trên.
- Nhắc người dùng duyệt `docs/AI_HUB_TOS_MATRIX.md` (nếu chưa có dòng `"Đã duyệt: <ngày>"`).
```

---

## 2. Prompt cho GitHub Copilot Extension

### [Copilot — Đợt 1] Phase 2: Crate `af-protocol` & Hàng đợi Command có Lease

```text
Bạn là kỹ sư Rust backend phụ trách Phase 2 của plan:
  c:\laragon\www\platform-api\docs\superpowers\plans\2026-12-01-local-first-agent-orchestrator.md
Đọc kèm spec:
  c:\laragon\www\platform-api\docs\superpowers\specs\2026-12-01-local-first-agent-orchestrator-design.md

BẮT BUỘC TRƯỚC KHI CODE:
1. Đọc AGENTS.md và các mục "Ràng buộc Toàn Cầu", "Tập trung Review" (đặc biệt mục 3 & 6) trong plan.
2. Kiểm tra code hiện có: `Cargo.toml`, `migrations/` (xem migration mới nhất trước `0015`), `crates/svc-agentflow/src/api/{routes.rs,executor.rs,repo.rs,lib.rs}` (hàm `pair_runtime_by_id` và `hash_token_sha256`).

PHẠM VI ĐƯỢC GIAO (chỉ sửa/tạo các file này):
- Task 2.1:
  - Tạo `crates/af-protocol/Cargo.toml` và `crates/af-protocol/src/lib.rs` (serde-only: `ToolKind`, `RuntimeCommand`, `ClaimRequest`, `CommandOutcome`).
  - Sửa `Cargo.toml` ở root để thêm `crates/af-protocol` vào `[workspace].members`.
  - Tạo `migrations/0015_agentflow_command_lease.sql` (idempotent `IF NOT EXISTS`: `seq BIGSERIAL`, `attempts INT NOT NULL DEFAULT 0`, `max_attempts INT NOT NULL DEFAULT 1`, `lease_expires_at TIMESTAMPTZ`, `claimed_by UUID`, `idempotency_key TEXT`, unique `(step_id, idempotency_key)`, index `(runtime_id, status, seq)`).
- Task 2.2:
  - Tạo `crates/svc-agentflow/src/api/command_queue.rs` (`claim` dùng `FOR UPDATE SKIP LOCKED` + long-poll `wait_secs <= 25`, `complete`, `fail`, `reap_expired`).
  - Sửa `routes.rs` (thêm `POST /api/admin/agentflow/runtime/commands/claim`, `POST .../commands/:id/complete`, `POST .../commands/:id/fail`), `executor.rs` (spawn reaper), `lib.rs`.
  - Tạo test `crates/svc-agentflow/tests/command_queue.rs` (>= 8 test theo đúng tên trong plan, kèm test stress 20 `tokio::spawn` claim đồng thời).

QUY TẮC TDD & HOÀN TẤT:
- Làm đúng TDD: viết test fail -> chạy `cargo test` thấy fail -> code tối thiểu -> chạy pass -> tick checkbox + cập nhật bảng "Theo dõi tiến độ" trong plan -> commit riêng từng task.
- Không thêm crate dependency ngoài workspace, không `unwrap()/expect()` ngoài test, xác thực runtime bằng so sánh hằng thời gian.
- Kết thúc Phase 2, chạy và dán output thật:
  - `cargo fmt --all -- --check`
  - `cargo clippy -p af-protocol -p svc-agentflow --all-targets -- -D warnings`
  - `cargo test -p af-protocol -p svc-agentflow`
- Dừng sau khi xong Phase 2 để bàn giao cho Kilo làm Phase 3.
```

---

### [Copilot — Đợt 2] Phase 4 (Task 4.1): Tool-calling Loop trong AgentFlow

```text
Bạn là kỹ sư Rust backend phụ trách Task 4.1 (Phase 4) của plan:
  c:\laragon\www\platform-api\docs\superpowers\plans\2026-12-01-local-first-agent-orchestrator.md
(Làm song song với Kilo đang làm Phase 3 `bin/af-runtime`, KHÔNG chạm vào `bin/af-runtime/`).

PHẠM VI ĐƯỢC GIAO:
- Tạo `crates/svc-agentflow/src/api/tool_loop.rs` (nếu > 400 dòng thì tách `loop_guard.rs`).
- Sửa `crates/svc-agentflow/src/api/executor.rs` (`execute_once`: nếu agent có `capabilities` chứa `tools` và có runtime online -> gọi `tool_loop::run`, ngược lại giữ nguyên hành vi cũ) và `model.rs` (đọc `retry_policy`/`permissions` JSON, thêm `tool_policy` tùy chọn).
- Tạo `crates/svc-agentflow/tests/tool_loop.rs` (>= 10 test dùng LLM giả + runtime giả theo đúng danh sách test trong Task 4.1 của plan).

CHÚ Ý KỸ THUẬT & AN NINH:
- `LoopLimits { max_iterations: 20, max_total_tokens: 200_000, repeat_threshold: 3 }`.
- `idempotency_key` phải là `run:step:iter:index`.
- Khi `RunControlRegistry` cancel run trong lúc chờ tool: command phải chuyển `cancelled`, không treo.
- Mọi `RunEvent` (`tool_call`, `tool_result`) phải redact secret trước khi phát/lưu.
- Làm đúng TDD (fail -> pass), tick checkbox trong plan, commit.
- Xác minh cuối Task 4.1:
  - `cargo fmt --all -- --check`
  - `cargo clippy -p svc-agentflow --all-targets -- -D warnings`
  - `cargo test -p svc-agentflow`
```

---

### [Copilot — Đợt 3] Phase 4 (Task 4.2): Smoke E2E `af-runtime-smoke.mjs`

```text
Điều kiện vào: Phase 3 (`bin/af-runtime`) của Kilo đã commit.

NHIỆM VỤ: Triển khai Task 4.2 của plan:
  c:\laragon\www\platform-api\docs\superpowers\plans\2026-12-01-local-first-agent-orchestrator.md

PHẠM VI:
- Tạo `scripts/af-runtime-smoke.mjs` (tuân thủ `.agents/rules/cli-scripts.md`) và cập nhật `scripts/README.md`.
- Kịch bản: dựng workflow 1 step (agent có tools) -> chạy `af-runtime` với `--root` thư mục tạm -> dùng LLM giả (mock server nội bộ trả `tool_calls` `fs_write` rồi kết thúc) -> xác nhận:
  1) Khi thiếu approval: file KHÔNG tồn tại.
  2) Sau khi approve: file được tạo đúng nội dung.
- Chạy 3 lần liên tiếp `node scripts/af-runtime-smoke.mjs` -> cả 3 lần in `SMOKE OK`, exit 0. Kiểm tra DB không còn command kẹt ở trạng thái `running`.
- Tick checkbox Phase 4 trong plan, cập nhật bảng tiến độ và commit.
```

---

### [Copilot — Đợt 4] Phase 6 (Task 6.4): UI `RuntimesPage` + `WorktreesPage` (`platform-web`) & Phase 7

```text
Bạn là kỹ sư Frontend + Fullstack phụ trách Task 6.4 (Phase 6) và toàn bộ Phase 7 của plan:
  c:\laragon\www\platform-api\docs\superpowers\plans\2026-12-01-local-first-agent-orchestrator.md

BẮT BUỘC TRƯỚC KHI CODE:
- Đọc `c:\laragon\www\platform-web\AGENTS.md` (React 18, Vite, MUI v5, TanStack Query, Axios, không thêm npm dependency mới, không Tailwind/shadcn, hỗ trợ 320px mobile, Light/Dark, `prefers-reduced-motion`, a11y).
- Kiểm tra API contract từ Phase 2, 5, 6.1, 6.2 trong `platform-api`.

PHẠM VI ĐƯỢC GIAO:
1. Task 6.4 (`platform-web`):
   - Tạo `src/features/agentflow/pages/RuntimesPage.tsx`, `WorktreesPage.tsx`, `src/features/agentflow/api/worktrees.ts`.
   - Sửa `src/routes/app-router.tsx` (lazy route), `Layout`/menu AgentFlow, `types.ts`, `schemas.ts`.
   - Yêu cầu UI:
     - RuntimesPage: online/offline theo `last_heartbeat`, tool khả dụng, pairing token hiển thị 1 lần rồi che.
     - WorktreesPage: danh sách worktree, trạng thái verify, nút **Verify**, **Build review bundle** (tải `.md`), **Open in VS Code / Antigravity**.
     - Đủ trạng thái loading / empty / error / 403 unauthorized.
   - Test: Vitest (`RuntimesPage.test.tsx`, `WorktreesPage.test.tsx`, `schemas.test.ts`) + Playwright (`tests/playwright/agentflow-runtimes.spec.ts` gồm kiểm tra 320px không tràn ngang + axe-core).
   - Chạy: `npm run verify:ci` và `npx playwright test tests/playwright/agentflow-runtimes.spec.ts`. Commit tại `platform-web`.

2. Phase 7 (`platform-web` + `platform-api`):
   - Task 7.1: Sửa `platform-web/src/features/agentflow/templates.ts` (+ test) và (nếu cần) `crates/svc-agentflow/src/api/templates_seed.rs` cho DAG `create_worktree -> handoff_or_auto_impl -> verify -> review_bundle -> model_review -> human_approval -> merge_ready`. Đảm bảo KHÔNG có bước tự `git push` hay `git merge`.
   - Task 7.2: Thêm chi phí & quota guard cho `model_review` trong `tool_loop.rs`/`llm_client.rs` + `svc-ai-hub` (abort khi vượt token cap, xử lý 429 không retry storm).
   - Chạy `cargo test -p svc-agentflow -p svc-ai-hub` + `npm run verify:ci`. Tick checkbox & commit.
```

---

## 3. Prompt cho Kilo Desktop App

### [Kilo — Đợt 2] Phase 3: Daemon `af-runtime` (Lõi an toàn)

```text
Bạn là kỹ sư Rust hệ thống phụ trách Phase 3 của plan:
  c:\laragon\www\platform-api\docs\superpowers\plans\2026-12-01-local-first-agent-orchestrator.md
Đọc kèm spec:
  c:\laragon\www\platform-api\docs\superpowers\specs\2026-12-01-local-first-agent-orchestrator-design.md

Điều kiện vào: Phase 2 (`crates/af-protocol` + `command_queue.rs`) đã hoàn tất.
(Làm song song với Copilot đang làm Task 4.1, KHÔNG chạm vào `crates/svc-agentflow/src/api/tool_loop.rs`).

PHẠM VI ĐƯỢC GIAO (tất cả trong `bin/af-runtime/` + `Cargo.toml` + `docs/AF_RUNTIME_SECURITY.md`):
- Task 3.1: `bin/af-runtime/{Cargo.toml,src/main.rs,src/config.rs,src/client.rs}` + thêm vào workspace `Cargo.toml`. CLI `--server`, `--pair` (ưu tiên env `AF_PAIR_TOKEN`), `--root`; lưu credential vào `%APPDATA%\af-runtime\credentials.json`; heartbeat 15s + claim long-poll + backoff 1s->60s có jitter.
- Task 3.2: `bin/af-runtime/src/jail.rs` (>= 10 test Windows-aware: chặn `..`, ổ đĩa khác, `\\?\UNC`, symlink/junction thoát root, tên thiết bị Windows `CON`/`NUL`, trailing dot/space).
- Task 3.3: `bin/af-runtime/src/redact.rs` (>= 6 test: che `Bearer`, `sk-`, `AIza`, `ghp_`, `KEY|TOKEN|SECRET|PASSWORD`, `.env`, cắt UTF-8 an toàn tối đa 256 KiB).
- Task 3.4: `bin/af-runtime/src/tools/{mod.rs,fs.rs,exec.rs}` (>= 12 test: `exec` allowlist không qua shell, `kill_on_drop(true)`, lọc env secret, atomic `fs_write`, denylist `.git/`, `.env*`, `.cargo/config.toml`, `.githooks/`).
- Task 3.5: Approval gate trong `tools/mod.rs` (daemon không tự chạy `requires_approval=true` nếu chưa được server approve) + viết `docs/AF_RUNTIME_SECURITY.md` (kèm kết quả thử tay 10 payload path-escape).

QUY TẮC BẮT BUỘC:
- TDD: viết test fail -> chạy thấy fail -> implement -> pass -> commit từng task.
- Không thêm crate ngoài workspace, không `unwrap()/expect()` ngoài test, không spawn `cmd`/`powershell`/`sh`/`bash`.
- Xác minh cuối Phase 3 (dán output thật):
  - `cargo fmt --all -- --check`
  - `cargo clippy -p af-runtime --all-targets -- -D warnings`
  - `cargo test -p af-runtime`
  - `rg "Command::new\(\"(cmd|powershell|sh|bash)" bin/af-runtime` -> 0 kết quả
  - `rg "unwrap\(\)|expect\(" bin/af-runtime/src` -> chỉ nằm trong `#[cfg(test)]`
- Tick checkbox Phase 3, cập nhật bảng tiến độ và dừng để Copilot chạy Task 4.2.
```

---

### [Kilo — Đợt 3] Phase 5: MCP Stdio Client trong Daemon

```text
Bạn là kỹ sư Rust phụ trách Phase 5 của plan:
  c:\laragon\www\platform-api\docs\superpowers\plans\2026-12-01-local-first-agent-orchestrator.md

PHẠM VI ĐƯỢC GIAO:
- Tạo `bin/af-runtime/src/mcp.rs` (>= 8 test dùng mock MCP server trong `bin/af-runtime/tests/fixtures/`): JSON-RPC stdio tối thiểu (`initialize`, `tools/list`, `tools/call`), KHÔNG thêm crate MCP mới.
- Sửa `bin/af-runtime/src/tools/mod.rs` để đăng ký & gọi `mcp_call` (namespace `server__tool`, tool chưa gắn nhãn read-only phải `requires_approval=true`, output qua `redact`+`cap`).
- Sửa `crates/svc-agentflow` để thêm/cập nhật route `GET /api/admin/agentflow/runtimes/:id/tools` (daemon báo cáo danh sách tool khi heartbeat).
- Bảo mật & dọn dẹp: command của MCP server phải qua allowlist, restart tối đa 3 lần / 10 phút, kill toàn bộ process con MCP khi daemon tắt; sanitize + giới hạn độ dài `tool_description` để chống prompt-injection (bắt buộc có test `tool_description_is_sanitized_and_length_limited`).

XÁC MINH CUỐI PHASE 5:
- `cargo fmt --all -- --check`
- `cargo clippy -p af-runtime -p svc-agentflow --all-targets -- -D warnings`
- `cargo test -p af-runtime -p svc-agentflow`
- Kiểm tra không còn process MCP mồ côi sau khi tắt daemon (ghi kết quả vào `docs/AF_RUNTIME_SECURITY.md`).
- Tick checkbox Phase 5, cập nhật bảng tiến độ và commit.
```

---

### [Kilo — Đợt 4] Phase 6 (Tasks 6.1–6.3): Worktree, Verify, Review Bundle, Handoff IDE

```text
Bạn là kỹ sư Rust phụ trách Tasks 6.1, 6.2, 6.3 (Phase 6 Backend/Daemon) của plan:
  c:\laragon\www\platform-api\docs\superpowers\plans\2026-12-01-local-first-agent-orchestrator.md
(Làm song song với Copilot đang làm UI Task 6.4 ở `platform-web`, KHÔNG sửa `platform-web`).

PHẠM VI ĐƯỢC GIAO:
- Task 6.1:
  - Tạo `bin/af-runtime/src/tools/{worktree.rs,verify.rs}` và `migrations/0016_agentflow_worktrees.sql`.
  - Sửa route `svc-agentflow` để lưu trạng thái worktree + endpoints cho UI (`worktrees` CRUD/verify).
  - Ràng buộc: tối đa 2 worktree hoạt động/repo tại `<repo>/../.wt/<slug-8-ký-tự>`, dùng chung `CARGO_TARGET_DIR`, mutex 1 job `verify` toàn daemon, debounce >= 10s, timeout 20 phút, >= 10 test dùng repo git tạm.
- Task 6.2:
  - Tạo `crates/svc-agentflow/src/api/review_bundle.rs` + route `POST /api/admin/agentflow/worktrees/:id/review-bundle` (>= 6 test: lọc denylist `.env*`/`*.pem`/`*.key`, redact secret, giới hạn 200 KiB cắt theo file, deterministic).
- Task 6.3:
  - Thêm `ToolKind::OpenIde` vào `crates/af-protocol/src/lib.rs` (cập nhật test serde).
  - Tạo `bin/af-runtime/src/tools/open_ide.rs` (>= 5 test). CHỈ chạy `<cli> <worktree_path>` (`vscode`/`antigravity`) cho đường dẫn trong `.wt/`; CẤM tuyệt đối clipboard hook, SendKeys, auto-click, đọc cookie/session.

XÁC MINH CUỐI TASKS 6.1–6.3:
- `cargo fmt --all -- --check`
- `cargo clippy -p af-protocol -p af-runtime -p svc-agentflow --all-targets -- -D warnings`
- `cargo test -p af-protocol -p af-runtime -p svc-agentflow`
- `rg -i "sendkeys|clipboard|cookie|session" bin/af-runtime` -> 0 kết quả liên quan.
- Chạy tay thử: tạo worktree -> mở VS Code -> sửa file -> Verify -> build review bundle; ghi thời gian & RAM vào `docs/AF_RUNTIME_SECURITY.md`.
- Tick checkbox Tasks 6.1–6.3 và commit.
```

---

## 4. Prompt Review Chéo & Test Chéo (Đợt 5 — Hai bên kiểm tra nhau)

### [Kilo Review & Test Chéo Copilot] Kiểm tra Phase 2, 4, 6.4, 7

```text
Bạn là Reviewer & QA độc lập (Kilo). Nhiệm vụ của bạn là REVIEW CHÉO và TEST CHÉO toàn bộ code do Copilot triển khai (Phase 2, Phase 4, Phase 6.4 ở `platform-web`, Phase 7).
Mặc định NGHI NGỜ: chỉ tin những gì bạn tự chạy lệnh và tự tấn công/kiểm thử được.

PHẠM VI KIỂM TRA:
1. Phase 2 (`crates/af-protocol`, `migrations/0015_*`, `svc-agentflow/src/api/command_queue.rs`, `tests/command_queue.rs`):
   - Kiểm tra SQL `claim` (`FOR UPDATE SKIP LOCKED`), chạy lại test 20 task claim đồng thời, kiểm tra lease hết hạn chỉ trả lại 1 lần, kiểm tra idempotency key và so sánh token hằng thời gian.
2. Phase 4 (`svc-agentflow/src/api/tool_loop.rs`, `scripts/af-runtime-smoke.mjs`):
   - Thử phá điều kiện dừng (mutation test thủ công): vòng lặp vô hạn, JSON arguments hỏng, secret `sk-TESTSECRET123` trong tool result có bị lọt ra `RunEvent` không, cancel run khi command đang chạy có kill được process không.
   - Chạy `node scripts/af-runtime-smoke.mjs` 3 lần liên tiếp và kiểm tra DB không có command kẹt `running`.
3. Phase 6.4 & Phase 7 (`platform-web` + `templates`):
   - Chạy `cd c:\laragon\www\platform-web && npm run verify:ci && npx playwright test tests/playwright/agentflow-runtimes.spec.ts`.
   - Kiểm tra DAG template Phase 7 không có bước `git push` / `git merge` và không có `as any`, `@ts-ignore`, dependency mới.

ĐẦU RA BẮT BUỘC:
Ghi báo cáo vào `c:\laragon\www\platform-api\docs\audit\2026-12-01-cross-review-by-kilo.md` gồm:
- Verdict: `APPROVE` / `APPROVE-WITH-CHANGES` / `REJECT`
- Bảng Finding: `ID | Mức (Cao/TB/Thấp) | File:dòng | Mô tả | Cách tái hiện | Đề xuất sửa`
- Output lệnh thật đã chạy. KHÔNG tự ý sửa code của Copilot (chỉ báo cáo lỗi để Copilot sửa nếu có finding Cao/TB).
```

---

### [Copilot Review & Test Chéo Kilo] Kiểm tra Phase 3, 5, 6.1–6.3

```text
Bạn là Reviewer & QA độc lập (Copilot). Nhiệm vụ của bạn là REVIEW CHÉO và TEST CHÉO toàn bộ code do Kilo triển khai (Phase 3, Phase 5, Phase 6.1–6.3 trong `bin/af-runtime/`, `crates/svc-agentflow/src/api/review_bundle.rs`, `migrations/0016_*`).
Mặc định NGHI NGỜ: chỉ tin những gì bạn tự chạy lệnh và tự thử payload tấn công được.

PHẠM VI KIỂM TRA:
1. Phase 3 (`bin/af-runtime/src/{jail.rs,redact.rs,tools/fs.rs,tools/exec.rs,tools/mod.rs}`):
   - Thử tối thiểu 10 payload thoát workspace trên Windows (`..`, `C:\Windows\System32`, `\\?\UNC\...`, `CON`, `NUL`, trailing dot/space, junction/symlink) -> xác nhận 100% bị từ chối.
   - Thử nối chuỗi shell (`&&`, `|`, `;`, `cmd /c`, `powershell`) trong `exec` -> xác nhận bị chặn hoặc truyền literal không qua shell.
   - Cho chuỗi `sk-TESTSECRET123`, `Bearer abc.xyz`, `AIzaTestKey` đi qua `fs_read`, `exec`, `redact` -> xác nhận bị che hoàn toàn.
   - Xác minh `requires_approval=true` không bao giờ chạy khi chưa được approve.
2. Phase 5 (`bin/af-runtime/src/mcp.rs`):
   - Kiểm tra crash restart giới hạn 3 lần/10 phút, `tool_description` dài/có ký tự điều khiển bị sanitize, và sau khi tắt daemon không còn process MCP mồ côi (`Get-Process`).
3. Phase 6.1–6.3 (`worktree.rs`, `verify.rs`, `review_bundle.rs`, `open_ide.rs`):
   - Kiểm tra ToS compliance: `rg -i "sendkeys|clipboard|cookie|session" bin/af-runtime` -> 0 vi phạm.
   - Kiểm tra giới hạn 2 worktree/repo, 1 job verify tại 1 thời điểm (debounce >= 10s), `review_bundle` loại bỏ `.env*`/`*.pem`/`*.key` và deterministic.
   - Chạy `cargo fmt --all -- --check`, `cargo clippy -p af-protocol -p af-runtime -p svc-agentflow --all-targets -- -D warnings`, `cargo test -p af-protocol -p af-runtime -p svc-agentflow`.

ĐẦU RA BẮT BUỘC:
Ghi báo cáo vào `c:\laragon\www\platform-api\docs\audit\2026-12-01-cross-review-by-copilot.md` gồm:
- Verdict: `APPROVE` / `APPROVE-WITH-CHANGES` / `REJECT`
- Bảng Finding: `ID | Mức (Cao/TB/Thấp) | File:dòng | Mô tả | Payload/Lệnh tái hiện | Đề xuất sửa`
- Output lệnh thật đã chạy. KHÔNG tự ý sửa code của Kilo (chỉ báo cáo lỗi để Kilo sửa nếu có finding Cao/TB).
```

---

## 5. Prompt Nghiệm Thu Cuối (Đợt 6 — Phase 9)

Sau khi 2 bên đã xử lý hết finding mức Cao/TB từ đợt Review Chéo:

- **Giao Copilot (Frontend + Full CI Parity):**
  ```text
  Thực hiện Task 9.1 (phần platform-web: `npm run verify:ci` + `npx playwright test`) và phối hợp kiểm thử kịch bản A1, A2, A8, A12 trong Task 9.2 của plan `2026-12-01-local-first-agent-orchestrator.md`. Ghi kết quả thật phần UI/E2E vào `docs/superpowers/plans/2026-12-01-local-first-agent-orchestrator-acceptance.md`.
  ```
- **Giao Kilo (Backend Full Workspace CI + Security Scenarios A3–A11):**
  ```text
  Thực hiện Task 9.1 (phần Rust: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown`) và kiểm thử kịch bản A3–A11 trong Task 9.2, sau đó hoàn tất Task 9.3 (cập nhật `AGENTS.md`, `SYSTEM_INDEX.md`, `continuous-learning/SKILL.md` và xuất `docs/audit/2026-12-01-agent-orchestrator-audit.md`).
  ```

---

## 6. Prompt Review & Audit TẤT CẢ (All-in-One: Phase 0 → Phase 7 + Phase 9)

Dùng prompt này khi muốn một agent (Kilo, Copilot, hoặc Reviewer độc lập) kiểm tra toàn diện cả `platform-api` và `platform-web` từ đầu đến cuối trong một lượt:

```text
Bạn là Principal Security & QA Reviewer độc lập (không tham gia implement).
NHIỆM VỤ: Review và Audit TOÀN BỘ các phase (Phase 0 -> Phase 7 và cổng Phase 9; bỏ qua Phase 8 Tauri trừ khi có phê duyệt) của:
- Plan: `c:\laragon\www\platform-api\docs\superpowers\plans\2026-12-01-local-first-agent-orchestrator.md`
- Spec: `c:\laragon\www\platform-api\docs\superpowers\specs\2026-12-01-local-first-agent-orchestrator-design.md`
- Repo: `c:\laragon\www\platform-api` và `c:\laragon\www\platform-web`

NGUYÊN TẮC BẮT BUỘC:
- Mặc định NGHI NGỜ: KHÔNG tin checkbox trong plan hay báo cáo cũ; chỉ tin những gì bạn tự đọc code/diff và tự chạy lệnh/payload xác minh được.
- KHÔNG tự ý sửa code triển khai (chỉ báo cáo finding để team sửa).

CHECKLIST KIỂM TRA TOÀN BỘ:
1. Phase 0 & 1 (Nền tảng & AI Hub):
   - `docs/AI_HUB_TOS_MATRIX.md`: đủ nguồn, URL, ngày, phân loại (`Tự động hóa | Handoff-only | Cấm`) và dòng xác nhận của user.
   - `svc-ai-hub/tests/tool_passthrough.rs`: passthrough `tools`/`tool_calls` (JSON, SSE delta, Anthropic).
   - `svc-agentflow/src/api/llm_client.rs`, `executor.rs`, `repo.rs` + `platform-web` `ProviderFormDialog.tsx`: tương thích ngược provider cũ, không log `Authorization`/API key.

2. Phase 2 (Protocol & Queue Lease):
   - `crates/af-protocol`, `migrations/0015_agentflow_command_lease.sql` (idempotent), `svc-agentflow/src/api/command_queue.rs`.
   - Kiểm tra `claim` dùng `FOR UPDATE SKIP LOCKED`, `reap_expired` trả lease hết hạn đúng 1 lần, `idempotency_key`, xác thực token hằng thời gian, và test claim đồng thời 20 task.

3. Phase 3 (Daemon `af-runtime` Security):
   - `bin/af-runtime/src/{jail.rs,redact.rs,tools/fs.rs,tools/exec.rs,tools/mod.rs}`, `docs/AF_RUNTIME_SECURITY.md`.
   - Thử/kiểm tra tối thiểu 10 payload thoát workspace Windows (`..`, ổ đĩa khác, `\\?\UNC\...`, symlink/junction, `CON`/`NUL`, trailing dot/space).
   - Xác nhận `exec` chỉ chạy allowlist, không qua shell (`rg "Command::new\(\"(cmd|powershell|sh|bash)" bin/af-runtime` -> 0), `kill_on_drop(true)`, lọc env secret.
   - Xác nhận `redact` che `Bearer`, `sk-`, `AIza`, `ghp_`, `KEY|TOKEN|SECRET|PASSWORD`, `.env`, cắt UTF-8 <= 256 KiB; `fs_write` atomic + chặn `.git/`, `.env*`, `.cargo/config.toml`, `.githooks/`.
   - Xác nhận `requires_approval=true` không chạy khi chưa được approve; không có `unwrap()/expect()` ngoài `#[cfg(test)]`.

4. Phase 4 (Tool-Calling Loop & Smoke E2E):
   - `svc-agentflow/src/api/tool_loop.rs`: `max_iterations`, ngân sách token, phát hiện lặp >= 3 lần, JSON arguments hỏng, `cancel` kill process con, redact `RunEvent`.
   - Chạy `node scripts/af-runtime-smoke.mjs` (nếu môi trường sẵn sàng) và kiểm tra DB không còn command kẹt `running`.

5. Phase 5 (MCP Stdio):
   - `bin/af-runtime/src/mcp.rs` + `GET /api/admin/agentflow/runtimes/:id/tools`: allowlist command, restart tối đa 3 lần/10 phút, `tool_description` được sanitize + giới hạn độ dài, không còn process MCP mồ côi khi tắt daemon.

6. Phase 6 & 7 (Worktree, Verify, Review Bundle, Handoff, UI & Pipeline):
   - `worktree.rs`, `verify.rs`, `migrations/0016_*`, `review_bundle.rs`, `open_ide.rs`:
     - Tối đa 2 worktree/repo trong `.wt/`, dùng chung `CARGO_TARGET_DIR`, mutex 1 job `verify` + debounce >= 10s.
     - `review_bundle` lọc `.env*`/`*.pem`/`*.key`, redact secret, giới hạn 200 KiB, deterministic.
     - ToS check: `rg -i "sendkeys|clipboard|cookie|session" bin/af-runtime` -> 0 kết quả vi phạm.
   - `platform-web` (`RuntimesPage.tsx`, `WorktreesPage.tsx`, `templates.ts`): đủ loading/empty/error/403, 320px không tràn ngang, Light/Dark, `prefers-reduced-motion`, a11y/axe, không `as any`/`@ts-ignore`, không thêm npm/cargo dependency mới.
   - Phase 7 template: không có bước tự `git push`/`git merge`; có guard token cap & 429 cho `model_review`.

7. Phase 9 (Full CI Parity & Hygiene — BẮT BUỘC TỰ CHẠY):
   - Trong `c:\laragon\www\platform-api`:
     - `cargo fmt --all -- --check`
     - `cargo clippy --workspace --all-targets -- -D warnings`
     - `cargo test --workspace`
     - `cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown`
   - Trong `c:\laragon\www\platform-web`:
     - `npm run verify:ci`
     - `npx playwright test`
   - Kiểm tra `git status` / `git diff` cả 2 repo: không secret, không file rác/ngoài phạm vi, `AGENTS.md` & `SYSTEM_INDEX.md` được cập nhật nếu có crate/binary mới.

ĐẦU RA BẮT BUỘC (ghi vào `c:\laragon\www\platform-api\docs\audit\2026-12-03-full-orchestrator-review.md`):
- **Verdict:** `APPROVE` | `APPROVE-WITH-CHANGES` | `REJECT` (còn finding mức Cao -> bắt buộc `REJECT`).
- **Tóm tắt trạng thái từng Phase (0 -> 7, 9):** Đã xong / Thiếu / Lệch plan.
- **Bảng Finding:** `ID | Mức (Cao/TB/Thấp) | Phase | File:dòng | Mô tả | Cách tái hiện (lệnh/payload) | Đề xuất sửa`
- **Đã xác minh bằng lệnh:** Dán output thật của các lệnh CI & test đã chạy.
- **Không thể xác minh (nếu có):** Ghi rõ lý do (ví dụ thiếu DB/env local cho E2E).
```

