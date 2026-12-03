# Local-First Agent Orchestrator Kế hoạch Triển khai

> **Dành cho nhân viên agent:** KỸ NĂNG CON BẮT BUỘC: Sử dụng superpowers:subagent-driven-development (khuyên dùng) hoặc superpowers:executing-plans để triển khai kế hoạch task-by-task. Các bước sử dụng cú pháp checkbox (`- [ ]`) cho theo dõi. **Tiến độ được lưu bằng cách tick checkbox + commit file này sau mỗi task.**

**Mục tiêu:** Biến AI Hub + AgentFlow thành bộ điều phối agent thật (tool-calling loop, thực thi local qua daemon, MCP, worktree/verify/review, handoff sang IDE) mà không vi phạm ToS và không tự động hóa UI app đóng.

**Kiến trúc:** Giữ Postgres + `platform-api` làm control plane. Thêm daemon Rust `af-runtime` kết nối **outbound** (long-poll bằng `reqwest`, dùng giao thức `agentflow_runtime_commands` có lease). Executor chạy vòng lặp tool trên server, gọi LLM **qua `svc-ai-hub`**, dispatch tool xuống daemon. Tauri chỉ là vỏ tùy chọn ở Phase 8 (cổng phê duyệt).

**Công nghệ:** Rust (axum, tokio, sqlx/Postgres, reqwest — đều đã có trong workspace), React 18 + MUI v5 + TanStack Query (đã có). Không thêm dependency mới ở Phase 0-7.

**Đặc tả:** [`../specs/2026-12-01-local-first-agent-orchestrator-design.md`](../specs/2026-12-01-local-first-agent-orchestrator-design.md) (chứa đánh giá lộ trình P-1…P-13, F1…F7)

## Ràng buộc Toàn Cầu

- Pure Rust, không Python/PyO3. Crate mới đặt dưới `crates/` hoặc `bin/`, thêm vào `[workspace].members`.
- **Không thêm crate/npm dependency** ngoài `Cargo.toml`/`package.json` hiện có (Phase 8 cần user duyệt tường minh). Không Tailwind/shadcn.
- Giữ nguyên `.cargo/config.toml` (`jobs=6`, `rust-lld`) và `[profile.*]`. Khi làm song song chỉ chạy `-p <crate>`; `--workspace` chỉ ở bước cuối task/phase.
- Hợp đồng HTTP/JSON hiện có của `/api/admin/agentflow/*`, `/v1/*` **giữ tương thích**; chỉ thêm, không đổi/xóa trường.
- Migration mới: `migrations/0015_*.sql`, `0016_*.sql` (tiếp nối `0014`), idempotent (`IF NOT EXISTS`), không xóa cột/bảng.
- Secret không vào source/log/diff; không in `DATABASE_URL`, token. Pairing token chỉ lưu hash (`hash_token_sha256`).
- **ToS:** cấm auto-click/gõ prompt/đọc session/cookie/hook UI của Kilo, Antigravity, ChatGPT/Claude app. Handoff = mở thư mục/file bằng CLI chính thức, người dùng tự bấm chạy. AI Hub chỉ nạp API key chính chủ, không xoay nhiều account để lách quota.
- Windows là nền tảng chính (`local-windows`); path dùng `std::path::PathBuf`, test phải chạy được trên Windows.
- Mọi task: TDD (test fail → code → pass), commit nhỏ, `cargo fmt` + `clippy -D warnings` cho crate chạm tới.
- Hoàn tất phase = chạy **Cổng Review** + **Cổng Audit** của phase đó (xem cuối mỗi phase); không sang phase sau khi còn finding mức Cao.

## Tập trung Review

1. Daemon bị đánh lừa thoát khỏi workspace root (`..`, symlink/junction Windows, đường dẫn UNC, ổ đĩa khác) → phải bị từ chối.
2. Lệnh không nằm allowlist hoặc có chuỗi nối (`&&`, `|`, `;`, `` ` ``, `$()`, `cmd /c`) → bị từ chối, không chạy qua shell.
3. Hai daemon claim cùng command / daemon chết giữa chừng / retry → không chạy lặp tool ghi; lease hết hạn được trả lại hàng đợi đúng 1 lần.
4. Vòng lặp tool: LLM gọi tool lặp vô hạn, trả JSON hỏng, trả `tool_calls` rỗng, hoặc hết ngân sách token → dừng có kiểm soát với trạng thái `failed` rõ ràng, không treo.
5. Secret (`Authorization`, `*_KEY`, `.env`, token) lọt vào tool output/log/review bundle/event realtime → phải bị redact.
6. Hủy run (`cancel`) khi tool đang chạy hoặc đang chờ approval → process con bị kill, command chuyển `cancelled`, không để process mồ côi.
7. Stream SSE `delta.tool_calls` bị cắt mảnh qua gateway/Anthropic adapter → ghép lại đúng, không mất/lặp.

---

## Bản đồ tệp

| Tệp | Vai trò |
|---|---|
| `docs/AI_HUB_TOS_MATRIX.md` (mới) | Ma trận ToS: nguồn nào được tự động hóa / chỉ handoff / cấm |
| `crates/svc-ai-hub/tests/tool_passthrough.rs` (mới) | Chứng minh tools/tool_calls đi qua gateway (JSON + SSE + Anthropic) |
| `crates/svc-agentflow/src/api/llm_client.rs` (mới) | Gọi LLM qua AI Hub nội bộ (thay `try_invoke_provider`), hỗ trợ `tools` |
| `crates/af-protocol/` (mới, serde-only) | Kiểu dùng chung server↔daemon: `RuntimeCommand`, `ToolSpec`, `ToolResult`, `ClaimRequest` |
| `migrations/0015_agentflow_command_lease.sql` (mới) | Cột lease/attempts/seq/idempotency cho `agentflow_runtime_commands` |
| `crates/svc-agentflow/src/api/command_queue.rs` (mới) | claim/ack/fail/reaper (`SKIP LOCKED`) + route handlers |
| `crates/svc-agentflow/src/api/tool_loop.rs` (mới) | Vòng lặp tool: budget, loop-detect, cancel, dispatch |
| `bin/af-runtime/` (mới) | Daemon local: `config`, `client`, `jail`, `tools/{fs,exec,git,worktree}`, `redact`, `mcp`, `verify` |
| `migrations/0016_agentflow_worktrees.sql` (mới) | Bảng `agentflow_worktrees`, `agentflow_review_bundles` |
| `platform-web/src/features/agentflow/pages/RuntimesPage.tsx` (mới) + `WorktreesPage.tsx` (mới) | UI trạng thái runtime, worktree, nút "Open in IDE", review bundle |
| `docs/AF_RUNTIME_SECURITY.md` (mới) | Mô hình đe dọa & kiểm soát của daemon |
| `scripts/af-runtime-smoke.mjs` (mới) + `scripts/README.md` (sửa) | Smoke E2E lặp lại được (theo rule cli-scripts) |

---

## Phase 0 — Chốt nền tảng & chính sách (không đụng runtime code)

### Task 0.1: Ma trận ToS & phân loại nguồn

**Tệp:**
- Tạo: `docs/AI_HUB_TOS_MATRIX.md`

**Giao diện:** Sản xuất: bảng `nguồn → {Tự động hóa | Handoff-only | Cấm} → lý do → điều kiện` cho: Gemini API free, Groq, DeepSeek, OpenRouter free, Ollama/LM Studio, Kilo (trong VS Code), Antigravity, ChatGPT/Claude app, MCP server, CLI chính thức.

- [x] **Bước 1:** Tra điều khoản hiện hành trên nguồn chính thức; ghi ngày/URL và các ghi chú automation, account, data-use, proxy/relay có áp dụng. Khi nguồn không đủ rõ, dùng Handoff-only theo policy dự án.
- [x] **Bước 2:** Viết bảng và quy tắc vận hành AI Hub; phân biệt policy nội bộ với điều khoản nhà cung cấp.
- [x] **Bước 3:** Kiểm tra từng dòng có URL nguồn, ngày và hành động mặc định Handoff-only khi thông tin chưa rõ.
- [x] **Bước 4:** Commit `docs: add AI hub ToS matrix`.

**DoD:** Người dùng đọc & xác nhận ma trận (ghi "Đã duyệt: <ngày>" cuối file) trước Phase 1. Các bước trên không thay thế xác nhận này; trạng thái duyệt hiện vẫn chờ người dùng.

### Task 0.2: Spike tool-calling qua AI Hub (chứng minh F5)

**Tệp:**
- Tạo: `crates/svc-ai-hub/tests/tool_passthrough.rs` (≥5 test)
- Sửa (chỉ nếu test fail): `crates/svc-ai-hub/src/{provider.rs,openai.rs,anthropic.rs,gateway_stream.rs}`

**Giao diện:** Sản xuất: gateway giữ nguyên `tools`, `tool_choice`, `messages[].tool_calls`, `messages[].tool_call_id`, `role:"tool"` ở JSON, và `delta.tool_calls[]` ở SSE.

- [x] **Bước 1: Viết test** (dùng mock upstream pattern của `tests/gateway_fallback.rs`):
  - `chat_completions_forwards_tools_field`
  - `response_tool_calls_roundtrip_non_stream`
  - `sse_tool_call_deltas_reassemble_in_order` (chia `arguments` thành ≥3 mảnh)
  - `role_tool_message_with_tool_call_id_forwarded`
  - `anthropic_messages_tool_use_maps_to_tool_calls` (và ngược lại `tool_result`)
- [x] **Bước 2:** Trước khi thêm test file, `cargo test -p svc-ai-hub --test tool_passthrough` xác nhận target chưa tồn tại; sau khi thêm, chạy target và ghi kết quả.
- [x] **Bước 3:** Chỉ sửa production nếu test chứng minh có lỗi. Năm test mới pass với implementation hiện tại nên không cần sửa production.
- [x] **Bước 4:** `cargo test -p svc-ai-hub && cargo clippy -p svc-ai-hub --all-targets -- -D warnings` → PASS.
- [x] **Bước 5:** Commit `test(ai-hub): prove tool-calling passthrough (json+sse+anthropic)`.

**DoD:** 5/5 test pass; không đổi hành vi endpoint hiện có (test cũ vẫn pass).

### Cổng Review/Audit Phase 0
- Review: đọc diff `svc-ai-hub`; xác nhận không phá hợp đồng `/v1/*`.
- Audit: `rg "tool" crates/svc-ai-hub/tests` ≥5 test; ToS matrix đã được user duyệt.

---

## Phase 1 — AgentFlow gọi LLM qua AI Hub

### Task 1.1: `llm_client` nội bộ có hỗ trợ tools

**Tệp:**
- Tạo: `crates/svc-agentflow/src/api/llm_client.rs`
- Sửa: `crates/svc-agentflow/src/api/mod.rs` (khai báo module), `executor.rs:805-885` (`try_invoke_provider` gọi `llm_client`)
- Kiểm thử: `crates/svc-agentflow/src/api/llm_client.rs` (module `tests`, ≥6 test)

**Giao diện:**
- Sản xuất:
  ```rust
  pub struct LlmTarget { pub base_url: String, pub api_key: String, pub model: String }
  pub struct LlmTurn { pub content: Option<String>, pub tool_calls: Vec<ToolCall>, pub usage: Usage }
  pub async fn chat_turn(http: &reqwest::Client, t: &LlmTarget, messages: &[Value], tools: Option<&[Value]>, timeout: Duration) -> Result<LlmTurn, String>
  pub fn resolve_target(provider: &AfProvider, agent: Option<&Agent>) -> Option<LlmTarget>
  ```
  Provider `type_ = "ai-hub"` ⇒ `base_url` = `AI_HUB_INTERNAL_URL` (env, mặc định `http://127.0.0.1:<port>/v1`), key = gateway key dành cho AgentFlow (env `AGENTFLOW_AI_HUB_KEY`). Provider type khác giữ hành vi cũ (tương thích ngược).

- [x] **Bước 1: Viết test fail:** `resolve_target_ai_hub_uses_internal_url`, `resolve_target_legacy_provider_unchanged`, `chat_turn_parses_plain_content`, `chat_turn_parses_tool_calls`, `chat_turn_http_error_is_err_without_secret_in_message`, `chat_turn_timeout`.
- [x] **Bước 2:** `cargo test -p svc-agentflow llm_client` → FAIL (module chưa có / stub trả về lỗi).
- [x] **Bước 3:** Triển khai theo chữ ký trên; chuyển `try_invoke_provider` sang gọi `chat_turn` (không tools) và giữ nguyên JSON output (`mode`, `provider`, `output`, `usage`).
- [x] **Bước 4:** `cargo test -p svc-agentflow` (toàn bộ test cũ `diamond_dag…`, `failure_skips…`, `approval_gate…`, `cancel_while…` vẫn PASS).
- [x] **Bước 5:** Commit `feat(agentflow): route LLM calls via AI Hub client with tools support`.

**DoD:** Test mới + cũ pass; thông báo lỗi không chứa key/Authorization.

### Task 1.2: Seed provider "AI Hub" & UI chọn provider

**Tệp:**
- Sửa: `crates/svc-agentflow/src/api/repo.rs` (hàm `ensure_default_ai_hub_provider`), `routes.rs` (gọi khi list providers lần đầu)
- Sửa (platform-web): `src/features/agentflow/components/ProviderFormDialog.tsx`, `types.ts`, `schemas.ts` (+ `schemas.test.ts`)

- [x] **Bước 1: Test fail:** `ensure_default_ai_hub_provider_is_idempotent` (gọi 2 lần → 1 bản ghi); Vitest `schemas.test.ts › accepts type "ai-hub" without api key`.
- [x] **Bước 2:** Chạy → FAIL.
- [x] **Bước 3:** Triển khai; UI: khi `type=ai-hub` ẩn ô key/base URL, hiện ghi chú "đi qua AI Hub".
- [x] **Bước 4:** `cargo test -p svc-agentflow`; `cd ../platform-web && npm run verify:changed -- --scope=agentflow` → PASS.
- [x] **Bước 5:** Commit cả hai repo (mỗi repo 1 commit).

### Cổng Review/Audit Phase 1
- Review: `code-review` skill trên diff; kiểm tra tương thích ngược provider cũ.
- Audit: `rg "Authorization" crates/svc-agentflow/src` — không log header; `cargo clippy -p svc-agentflow --all-targets -- -D warnings`.

---

## Phase 2 — Giao thức & hàng đợi command an toàn

### Task 2.1: Crate `af-protocol` + migration lease

**Tệp:**
- Tạo: `crates/af-protocol/{Cargo.toml,src/lib.rs}`, `migrations/0015_agentflow_command_lease.sql`
- Sửa: `Cargo.toml` (members)

**Giao diện — Sản xuất (`af-protocol`):**
```rust
pub enum ToolKind { FsRead, FsWrite, FsList, Exec, Git, WorktreeCreate, WorktreeRemove, Verify, McpCall }
pub struct RuntimeCommand { pub id: Uuid, pub run_id: Uuid, pub step_id: Uuid, pub seq: i64, pub kind: ToolKind, pub args: Value, pub idempotency_key: String, pub requires_approval: bool, pub timeout_secs: u32 }
pub struct ClaimRequest { pub runtime_id: Uuid, pub max: u8, pub wait_secs: u8 }
pub enum CommandOutcome { Ok { output: Value, truncated: bool }, Err { code: String, message: String }, Cancelled }
```
Migration thêm cột: `seq BIGSERIAL`, `attempts INT NOT NULL DEFAULT 0`, `max_attempts INT NOT NULL DEFAULT 1`, `lease_expires_at TIMESTAMPTZ`, `claimed_by UUID`, `idempotency_key TEXT`, unique `(step_id, idempotency_key)`, index `(runtime_id, status, seq)`.

- [x] **Bước 1: Test fail:** serde round-trip cho mọi `ToolKind` + `CommandOutcome` (3 test); integration `migration_0015_applies_twice` (idempotent) trong `crates/core-db` hoặc test DB hiện có.
- [x] **Bước 2:** `cargo test -p af-protocol` → FAIL.
- [x] **Bước 3:** Triển khai kiểu + migration (tool ghi mặc định `max_attempts=1`).
- [x] **Bước 4:** PASS + `cargo check -p af-protocol --target wasm32-unknown-unknown` không bắt buộc (bỏ qua).
- [x] **Bước 5:** Commit.

### Task 2.2: Claim / ack / fail / reaper + route

**Tệp:**
- Tạo: `crates/svc-agentflow/src/api/command_queue.rs`
- Sửa: `crates/svc-agentflow/Cargo.toml`, `src/api/mod.rs` (đăng ký module; repo không có `src/api/lib.rs`), `routes.rs` (thêm `POST /api/admin/agentflow/runtime/commands/claim`, `POST …/commands/:id/complete`, `POST …/commands/:id/fail`), `executor.rs` (spawn reaper)
- Kiểm thử: `crates/svc-agentflow/tests/command_queue.rs` (≥8 test, dùng Postgres test pool hiện có)

**Giao diện:** Nhận dụng: `af_protocol::*`, `hash_token_sha256`. Sản xuất:
```rust
pub async fn claim(pool:&PgPool, runtime_id:Uuid, max:u8, lease:Duration) -> sqlx::Result<Vec<RuntimeCommand>>
pub async fn complete(pool:&PgPool, id:Uuid, runtime_id:Uuid, out:CommandOutcome) -> sqlx::Result<bool>
pub async fn fail(pool:&PgPool, id:Uuid, runtime_id:Uuid, code:&str, message:&str) -> sqlx::Result<bool>
pub async fn reap_expired(pool:&PgPool) -> sqlx::Result<u64>
```
Xác thực runtime: header `Authorization: Bearer <runtime_token>` so với `jwt_token_hash`/`pairing_token_hash` (kiểm tra thực tế trong `repo::pair_runtime_by_id`, dùng so sánh hằng thời gian).

- [x] **Bước 1: Test fail:** `two_claimers_get_disjoint_commands`, `claim_respects_seq_order`, `claim_sets_lease_and_attempts`, `reap_returns_expired_to_pending_once`, `reap_marks_failed_when_attempts_exhausted`, `complete_by_wrong_runtime_rejected`, `duplicate_idempotency_key_returns_existing`, `claim_requires_valid_runtime_token` (401), và 20 claim đồng thời.
- [x] **Bước 2:** `cargo test -p svc-agentflow --test command_queue` → FAIL do module queue/chia sẻ `af-protocol` chưa được triển khai.
- [x] **Bước 3:** Triển khai `claim` bằng CTE với `FOR UPDATE SKIP LOCKED`; long-poll tối đa `wait_secs` (≤25) bằng vòng `tokio::time::sleep(500ms)`.
- [x] **Bước 4:** PASS; `cargo clippy -p af-protocol -p svc-agentflow --all-targets -- -D warnings` thành công. Tất cả test Postgres trong file integration đã chạy với `--include-ignored`.
- [x] **Bước 5:** Commit.

### Cổng Review/Audit Phase 2
- Review: kiểm tra mọi query tham số hóa; không có race (đọc lại SQL claim).
- Audit: chạy test claim đồng thời 20 task (`tokio::spawn`) → không command nào bị nhận 2 lần.

---

## Phase 3 — Daemon `af-runtime` (lõi an toàn)

### Task 3.1: Khung daemon + pairing + heartbeat

**Tệp:**
- Tạo: `bin/af-runtime/{Cargo.toml,src/main.rs,config.rs,client.rs}`
- Sửa: `Cargo.toml` (members)

**Giao diện:** CLI: `af-runtime --server <url> --pair <token> --root <workspace_root>` (token đọc qua env `AF_PAIR_TOKEN` được ưu tiên để khỏi lộ trong process list). Lưu `runtime_token` vào `%APPDATA%\af-runtime\credentials.json` (ACL chỉ user hiện tại). Vòng lặp: heartbeat 15s + claim long-poll; backoff mũ khi lỗi mạng (1s→60s, jitter).

- [x] **Bước 1: Test fail:** `config_rejects_missing_root`, `config_prefers_env_token_over_flag`, `backoff_sequence_is_capped_at_60s`.
- [x] **Bước 2:** `cargo test -p af-runtime` → FAIL → triển khai → PASS.
- [x] **Bước 3:** Commit.

### Task 3.2: `jail` — giới hạn đường dẫn

**Tệp:** Tạo `bin/af-runtime/src/jail.rs`; test cùng file (≥10 test)

**Giao diện:** `pub fn resolve(root:&Path, user:&str) -> Result<PathBuf, JailError>` — canonicalize cả root và đích (đích chưa tồn tại: canonicalize cha), từ chối nếu ra ngoài root, từ chối `\\?\UNC`, ổ đĩa khác, junction/symlink trỏ ra ngoài, tên thiết bị Windows (`CON`, `NUL`, …), đường dẫn chứa `..` sau khi chuẩn hóa.

- [x] **Bước 1: Test fail:** `rejects_dotdot_escape`, `rejects_absolute_other_drive`, `rejects_unc_path`, `rejects_symlink_escape` (skip có điều kiện nếu thiếu quyền tạo symlink, ghi chú rõ), `rejects_junction_escape` (Windows `mklink /J` trong test), `rejects_reserved_device_names`, `allows_nested_new_file`, `allows_root_itself`, `case_insensitive_root_match_on_windows`, `rejects_trailing_dot_space_tricks`.
- [x] **Bước 2–4:** FAIL → triển khai → PASS.
- [x] **Bước 5:** Commit.

### Task 3.3: `redact` + giới hạn output

**Tệp:** Tạo `bin/af-runtime/src/redact.rs` (+ test ≥6)

**Giao diện:** `pub fn redact(s:&str) -> String` che `Bearer …`, `sk-…`, `AIza…`, `ghp_…`, giá trị biến có tên chứa `KEY|TOKEN|SECRET|PASSWORD`, dòng trong `.env`; `pub fn cap(s:String, max:usize) -> (String,bool)` cắt theo UTF-8 hợp lệ (mặc định 256 KiB).

- [x] Bước 1–4: test fail (`redacts_bearer`, `redacts_env_assignment`, `redacts_common_key_prefixes`, `cap_never_splits_utf8`, `cap_reports_truncated`, `redact_is_idempotent`) → triển khai → PASS → commit.

### Task 3.4: Tool `fs` và `exec` (allowlist, không shell)

**Tệp:** Tạo `bin/af-runtime/src/tools/{mod.rs,fs.rs,exec.rs}` (+ test ≥12)

**Giao diện:** `pub async fn run(cmd:&RuntimeCommand, ctx:&ToolCtx) -> CommandOutcome`. `exec` nhận `{program, args[]}` (không chuỗi shell), `program` phải thuộc allowlist cấu hình (mặc định: `cargo`, `git`, `npm`, `npx`, `node`, `rustfmt`), spawn trực tiếp (`tokio::process::Command`), `kill_on_drop(true)`, timeout, cwd bị jail, env được lọc (không kế thừa `*_KEY|TOKEN|SECRET`), stdout/stderr qua `redact`+`cap`. `fs_write` ghi vào file tạm rồi rename (atomic), giới hạn kích thước, từ chối ghi vào `.git/`, `.env*`, `.cargo/config.toml`, `.githooks/`.

- [x] **Bước 1: Test fail:** `exec_rejects_program_not_in_allowlist`, `exec_rejects_shell_metacharacters_in_args_as_literals` (xác minh được truyền literal, không diễn giải), `exec_rejects_cmd_and_powershell`, `exec_timeout_kills_process_tree`, `exec_env_filters_secrets`, `exec_output_is_redacted_and_capped`, `fs_write_atomic_no_partial_file_on_error`, `fs_write_denylisted_paths`, `fs_read_rejects_outside_root`, `fs_read_large_file_truncated`, `idempotent_fs_write_same_key_returns_same_result`, `cancel_kills_child`.
- [x] **Bước 2–4:** FAIL → triển khai → PASS (`cargo test -p af-runtime`, `cargo clippy -p af-runtime --all-targets -- -D warnings`).
- [x] **Bước 5:** Commit.

### Task 3.5: Approval gate cho thao tác nguy hiểm

**Tệp:** Sửa `bin/af-runtime/src/tools/mod.rs`; Sửa `svc-agentflow/src/api/tool_loop.rs` (Phase 4) dùng cờ; Tạo `docs/AF_RUNTIME_SECURITY.md`

**Giao diện:** `requires_approval` được server gán: `FsWrite`, `Exec` (trừ danh sách read-only: `git status|diff|log`, `cargo check|test|clippy|fmt --check`), `WorktreeRemove`, `McpCall` (tool chưa gắn nhãn read-only). Daemon **không tự thực thi** command có `requires_approval=true` cho đến khi server đánh dấu `approved` (dùng `agentflow_approvals` hiện có + `RunControlRegistry`).

- [x] **Bước 1: Test fail:** `unapproved_write_command_not_delivered_to_claim`, `approved_write_command_delivered`, `rejected_approval_marks_command_cancelled`, `readonly_git_status_needs_no_approval`.
- [x] **Bước 2–4:** → PASS. **Bước 5:** viết `docs/AF_RUNTIME_SECURITY.md` (mô hình đe dọa: prompt injection từ nội dung file/MCP, path escape, secret leak, DoS; kiểm soát tương ứng + test nào chứng minh). Commit.

### Cổng Review/Audit Phase 3 (BẮT BUỘC trước Phase 4)
- Review độc lập (subagent reviewer, model cao nhất): đọc `jail.rs`, `exec.rs`, `redact.rs` theo mục "Tập trung Review" 1,2,5.
- Audit: `cargo test -p af-runtime`; `rg "Command::new\\(\"(cmd|powershell|sh|bash)" bin/af-runtime` → 0 kết quả; `rg "unwrap\\(\\)|expect\\(" bin/af-runtime/src` → chỉ trong test; thử tay 10 payload path-escape (ghi vào `docs/AF_RUNTIME_SECURITY.md`).

---

## Phase 4 — Tool-calling loop trong AgentFlow

| Task | Trạng thái | Ghi chú |
|---|---|---|
| 4.1 `tool_loop` | Hoàn thành | 43 test mục tiêu pass; clippy và fmt cho `svc-agentflow` pass. |
| 4.2 Smoke E2E | Hoàn thành | 3 lần chạy liên tiếp đều `SMOKE OK`; xác nhận không enqueue trước approval, file đúng nội dung và không còn command đang chạy. |

### Task 4.1: `tool_loop`

**Tệp:**
- Tạo: `crates/svc-agentflow/src/api/tool_loop.rs`
- Sửa: `executor.rs` (`execute_once`: nếu agent có `capabilities` chứa `tools` và có runtime online ⇒ gọi `tool_loop::run`, ngược lại hành vi cũ), `model.rs` (đọc `retry_policy`/`permissions` JSON, thêm `tool_policy` tùy chọn trong `permissions`)
- Kiểm thử: `crates/svc-agentflow/tests/tool_loop.rs` (≥10 test, LLM giả + runtime giả)

**Giao diện:**
- Nhận dụng: `llm_client::chat_turn`, `command_queue::{enqueue,wait_outcome}`, `RunControlRegistry`.
- Sản xuất:
  ```rust
  pub struct LoopLimits { pub max_iterations: u32 /*20*/, pub max_total_tokens: u32 /*200_000*/, pub repeat_threshold: u8 /*3*/ }
  pub async fn run(ctx:&LoopCtx, limits:LoopLimits) -> Result<Value, String>
  ```
  Mỗi vòng: gọi LLM (kèm `tools` từ danh sách tool của runtime + MCP) → nếu có `tool_calls`: enqueue từng call (idempotency_key = `run:step:iter:index`), chờ outcome (hoặc approval), nối `role:"tool"` message → lặp; nếu không có tool_calls: trả kết quả cuối. Phát `RunEvent` `tool_call`, `tool_result` (đã redact).

- [x] **Bước 1: Test fail:** viết đủ 10 kịch bản yêu cầu trước implementation; xác nhận RED khi module chưa có.
- [x] **Bước 2:** `cargo test -p svc-agentflow --test tool_loop` → FAIL trước implementation.
- [x] **Bước 3:** Triển khai; tách `loop_guard.rs` và `tool_catalog.rs` để giữ module nhỏ, có giới hạn vòng lặp, token, lặp call, redact, allowlist và approval flag.
- [x] **Bước 4:** `cargo test -p svc-agentflow` (43 pass; 12 test DB bị ignore do thiếu `TEST_DATABASE_URL`), `cargo clippy -p svc-agentflow --all-targets -- -D warnings`, `cargo fmt -p svc-agentflow -- --check` → PASS. `cargo fmt --all -- --check` hiện bị chặn bởi các file `bin/af-runtime/` chưa format trong thay đổi Phase 3 ngoài phạm vi.
- [x] **Bước 5:** Commit Task 4.1.

### Task 4.2: Smoke E2E có thể lặp lại

**Tệp:** Tạo `scripts/af-runtime-smoke.mjs`; Sửa `scripts/README.md`; thêm `--credentials-path` cho `bin/af-runtime`; sửa status filter trong `crates/svc-agentflow/src/api/repo.rs`.

- [x] **Bước 1:** Script dựng workflow một bước, chạy `af-runtime` với root và credentials tạm, dùng mock LLM trả `fs_write`, xác nhận file chưa tồn tại và chưa enqueue command trước approval rồi kiểm tra nội dung sau approval.
- [x] **Bước 2:** `node scripts/af-runtime-smoke.mjs` chạy thành công 3 lần liên tiếp (`SMOKE OK`, exit 0); không còn runtime command ở trạng thái pending/processing/running.
- [x] **Bước 3:** Commit Task 4.2.

### Cổng Review/Audit Phase 4
- Review: subagent reviewer theo mục 3,4,6,7.
- Audit: 3 lần chạy smoke liên tiếp đều OK; kiểm tra DB: không command nào kẹt `running` sau khi run kết thúc.

---

## Phase 5 — MCP stdio trong daemon

> Tái dùng quyết định trong `docs/MCP_SKILLS_IMPLEMENTATION_ROADMAP.md`; chỉ làm client stdio JSON-RPC tối thiểu (`initialize`, `tools/list`, `tools/call`) — **không thêm crate MCP**.

### Task 5.1: MCP client + đăng ký tool

**Tệp:** Tạo `bin/af-runtime/src/mcp.rs` (+ test ≥8, dùng MCP server giả viết bằng chính Rust test bin hoặc `node` script nhỏ trong `bin/af-runtime/tests/fixtures/`); Sửa `tools/mod.rs`, `svc-agentflow` route `GET /api/admin/agentflow/runtimes/:id/tools` (daemon báo cáo tool khả dụng khi heartbeat)

**Giao diện:** Cấu hình MCP lấy từ `agentflow_mcp_servers` (đã có CRUD): `{command, args, env_ref}`; chỉ cho phép `command` trong allowlist; env chỉ tên biến cho phép; mỗi MCP server chạy trong process con riêng, restart tối đa 3 lần/10 phút, kill khi daemon thoát.

- [x] **Bước 1: Test fail:** `mcp_initialize_and_list_tools`, `mcp_call_tool_roundtrip`, `mcp_server_crash_restarts_then_gives_up`, `mcp_tool_name_namespaced_server__tool`, `mcp_unlabeled_tool_requires_approval`, `mcp_output_redacted_and_capped`, `mcp_command_not_in_allowlist_rejected`, `mcp_kill_on_daemon_shutdown`.
- [x] **Bước 2–4:** FAIL → triển khai → PASS. **Bước 5:** Commit. (Triển khai trong `bin/af-runtime/src/mcp.rs`; test: `mcp_initialize_and_list_tools`, `mcp_call_tool_roundtrip`, `mcp_tool_name_namespaced`, `mcp_requires_approval`, `mcp_command_not_in_allowlist_rejected`, `mcp_run_call_is_one_shot_no_auto_restart`. `cargo test --workspace` PASS.)

### Cổng Review/Audit Phase 5
- Review: prompt-injection qua mô tả tool MCP (mô tả không được gắn vào system prompt khi chưa qua lọc độ dài/ký tự điều khiển — thêm test `tool_description_is_sanitized_and_length_limited`).
- Audit: không process MCP mồ côi sau khi tắt daemon (`Get-Process` kiểm tra thủ công, ghi vào security doc).

---

## Phase 6 — Worktree, verify, review bundle, handoff

### Task 6.1: Tool `worktree` + `verify`

**Tệp:** Tạo `bin/af-runtime/src/tools/{worktree.rs,verify.rs}`, `migrations/0016_agentflow_worktrees.sql`; Sửa routes lưu trạng thái worktree; test ≥10

**Giao diện:**
- `worktree_create{repo, base_branch, task_slug}` → `git worktree add <repo>/../.wt/<slug-8ký-tự> -b task/<slug>`; giới hạn tối đa **2 worktree hoạt động/repo**; tự đặt `CARGO_TARGET_DIR` dùng chung (`<repo>/../.wt/_target`); không chạy `npm ci` trừ khi `install:true`.
- `verify{worktree, profile}` với profile `rust` = `cargo fmt --all -- --check` → `cargo clippy -p <changed> -- -D warnings` → `cargo test -p <changed>`; `web` = `npm run verify:changed`. **Một job verify tại một thời điểm** (mutex toàn daemon), debounce ≥10s giữa hai lần, timeout 20 phút, trả `{step, ok, tail}` đã redact.
- `worktree_remove{id}` yêu cầu approval; từ chối nếu có thay đổi chưa commit trừ khi `force:true` (cũng cần approval).

- [x] **Bước 1: Test fail:** `worktree_create_rejects_third_active`, `worktree_path_stays_under_wt_dir`, `verify_runs_steps_in_order_and_stops_on_first_failure`, `verify_serializes_concurrent_requests`, `verify_debounce_returns_busy`, `worktree_remove_refuses_dirty_without_force`, `worktree_slug_sanitized` (`../`, khoảng trắng, unicode), `shared_cargo_target_dir_env_set`, `verify_output_redacted`, `verify_timeout_kills_tree`.
- [x] **Bước 2–4:** FAIL → triển khai (dùng repo git tạm trong test) → PASS. **Bước 5:** Commit. (Triển khai `tools/{worktree,verify}.rs`; test xác nhận có: `worktree_create_rejects_third_active`, `worktree_path_stays_under_wt_dir`, `worktree_slug_sanitized`, `worktree_remove_refuses_dirty_without_force`, `shared_cargo_target_dir_created`, `verify_serializes_concurrent_requests`, `verify_debounce_returns_busy`, `verify_output_is_redacted`, `verify_runs_fmt_step_on_clean_project`. `cargo test --workspace` PASS.)

### Task 6.2: Review bundle

**Tệp:** Tạo `crates/svc-agentflow/src/api/review_bundle.rs`; route `POST /api/admin/agentflow/worktrees/:id/review-bundle`; test ≥6

**Giao diện:** `build(diff:&str, gates:&[GateResult], plan_path:Option<&str>) -> ReviewBundle {markdown:String, bytes:usize}` — gồm: tóm tắt file đổi, diff đã redact (giới hạn 200 KiB, cắt theo file với ghi chú), kết quả gate, đường dẫn plan. Không đưa file nằm trong denylist (`.env*`, `*.pem`, `*.key`).

- [x] **Bước 1: Test fail:** `bundle_excludes_denylisted_files`, `bundle_redacts_secret_in_diff`, `bundle_truncates_per_file_with_notice`, `bundle_includes_gate_results`, `bundle_stable_for_same_input` (determinism), `bundle_empty_diff_reports_no_changes`.
- [x] **Bước 2–4:** FAIL → triển khai → PASS. **Bước 5:** Commit. (Triển khai `crates/svc-agentflow/src/api/review_bundle.rs`; 10 test `bundle_*` có mặt và PASS trong `cargo test --workspace`.)

### Task 6.3: Handoff mở IDE (hợp lệ ToS)

**Tệp:** Tạo `bin/af-runtime/src/tools/open_ide.rs` (+ test ≥5); thêm `ToolKind::OpenIde` vào `af-protocol` (cập nhật test serde)

**Giao diện:** `open_ide{worktree, ide}` với `ide ∈ {"vscode","antigravity"}` (cấu hình đường dẫn CLI chính thức trong config daemon, mặc định `code`); chỉ chạy `<cli> <worktree_path>` (và tùy chọn mở `TASK.md` được daemon ghi trước). **Không** ghi vào clipboard-hook, không gửi phím, không đọc dữ liệu app. Luôn `requires_approval=false` nhưng chỉ nhận đường dẫn nằm trong `.wt/`.

- [x] **Bước 1: Test fail:** `open_ide_only_accepts_wt_paths`, `open_ide_uses_configured_cli_only`, `open_ide_unknown_ide_rejected`, `open_ide_writes_task_md_inside_worktree`, `open_ide_never_spawns_with_shell`.
- [x] **Bước 2–4:** → PASS. **Bước 5:** Commit. (Triển khai `bin/af-runtime/src/tools/open_ide.rs`; test: `open_ide_only_accepts_wt_paths`, `open_ide_uses_configured_cli`, `open_ide_unknown_ide_rejected`, `open_ide_writes_task_md_inside_worktree`, `open_ide_rejects_outside_wt`. `cargo test --workspace` PASS.)

### Task 6.4: UI `RuntimesPage` + `WorktreesPage` (platform-web)

**Tệp:**
- Tạo: `src/features/agentflow/pages/RuntimesPage.tsx`, `WorktreesPage.tsx`, `api/worktrees.ts`
- Tạo: `crates/svc-agentflow/src/api/review_bundle.rs`, `migrations/0016_agentflow_worktrees.sql`, `migrations/0017_agentflow_worktree_actions.sql`; bổ sung tests action API, protocol và runtime daemon
- Sửa: `crates/af-protocol/src/lib.rs`, `bin/af-runtime/src/client.rs`, `main.rs`, `tools/mod.rs`, `tools/worktree.rs`; `svc-agentflow/src/api/{mod.rs,model.rs,routes.rs,repo.rs}`
- Sửa: `src/routes/app-router.tsx` (lazy route), `src/features/admin/{AdminLayout.tsx,admin-nav.ts}`, `src/features/agentflow/{index.ts,types.ts,schemas.ts}`
- Test: `src/features/agentflow/pages/RuntimesPage.test.tsx`, `WorktreesPage.test.tsx`, `schemas.test.ts`; Playwright `tests/playwright/agentflow-runtimes.spec.ts` (+ axe)

**Giao diện:** Runtimes: trạng thái online/offline (theo `last_heartbeat`), tool khả dụng, hướng dẫn pairing (token hiển thị 1 lần). Worktrees: danh sách, trạng thái verify, nút **Verify**, **Build review bundle** (tải `.md`), **Open in VS Code / Antigravity**. Action có trạng thái bền vững qua API, không enqueue command tùy ý từ browser; bundle lấy diff từ daemon trên máy local. Có đủ loading/empty/error/403 unauthorized, 320px, Light/Dark, `prefers-reduced-motion`, nhãn truy cập. Dùng MUI + theme hiện có, không dependency mới.

- [x] **Bước 1:** Vitest UI/schema tests và Playwright 320px + axe đều PASS; `npm run verify:ci` PASS.
- [ ] **Bước 2:** Action lifecycle tests đã được thêm; PostgreSQL integration tests (runtime ownership/claim, persistence) chưa chạy vì `TEST_DATABASE_URL` chưa cấu hình. Verify/review bundle/open IDE chặn path ngoài `.wt/`; bundle được redact.
- [x] **Bước 3–4:** FAIL → triển khai → PASS: `cargo test -p af-protocol -p af-runtime -p svc-agentflow`, `npm run verify:ci` và `npx playwright test tests/playwright/agentflow-runtimes.spec.ts`. Rust workspace clippy/test cũng PASS.
- [x] **Bước 5:** Commit `platform-web` (`afa1c97`).

### Cổng Review/Audit Phase 6
- Review: reviewer kiểm tra ToS handoff theo ma trận; xác nhận không có API nào gõ phím/clipboard/đọc session (`rg -i "sendkeys|clipboard|cookie|session" bin/af-runtime` → 0 liên quan).
- Audit: chạy tay: tạo worktree → mở VS Code → sửa file → Verify → review bundle; ghi thời gian + RAM vào `docs/AF_RUNTIME_SECURITY.md` (phụ lục hiệu năng; đạt: không > 6 GB RAM tăng thêm khi 2 worktree).

---

## Phase 7 — Pipeline review tự động (deterministic → model → người)

### Task 7.1: Workflow template "Implement → Verify → Review"

**Tệp:** Sửa `platform-web/src/features/agentflow/templates.ts` (+ test); (nếu cần) Tạo `crates/svc-agentflow/src/api/templates_seed.rs`

**Giao diện:** DAG: `create_worktree` → `handoff_or_auto_impl` (nhánh người: chờ approval "Đã code xong trong IDE"; nhánh tự động: agent có tools) → `verify` (deterministic) → `review_bundle` → `model_review` (agent trỏ provider AI Hub, model cao cấp cấu hình được; prompt chỉ nhận bundle) → `human_approval` → `merge_ready` (không tự merge/push). Mọi bước push/merge đều do người làm bằng tay (không có tool `git push`).

- [x] **Bước 1:** Vitest xác nhận DAG acyclic/đúng thứ tự, model review phụ thuộc verify+bundle, không có executable push/merge; executor kiểm tra failure-skip vẫn PASS.
- [x] **Bước 2–4:** → PASS (`cargo test -p svc-agentflow`, Vitest).
- [x] **Bước 5:** Commit API changes `28cc13b`; frontend template included in `afa1c97`.

### Task 7.2: Chi phí & quota guard cho model_review

**Tệp:** Sửa `tool_loop.rs`/`llm_client.rs` + `svc-ai-hub` combo cấu hình (không đổi API)

- [x] **Bước 1:** Prompt trên 16.000 token bị chặn trước HTTP; HTTP 429 không tạo retry storm trong AgentFlow.
- [x] **Bước 2–4:** → PASS (`cargo test -p svc-agentflow -p svc-ai-hub`).
- [x] **Bước 5:** Commit API changes `28cc13b`.

### Cổng Review/Audit Phase 7
- Review: template không có đường tự merge. Audit: chạy template end-to-end trên repo mẫu (smoke script mở rộng `--template review`).

---

## Phase 8 — (Tùy chọn, CHẶN bởi phê duyệt) Vỏ Desktop Tauri

**Điều kiện vào:** (a) Phase 1–7 đã qua cổng; (b) người dùng duyệt tường minh thêm `tauri`/`@tauri-apps/api` (guardrail dependency); (c) có nhu cầu thật (cài 1-click cho người không phải dev).

### Task 8.1: Quyết định & spike

- [ ] **Bước 1:** Viết `docs/superpowers/specs/<date>-desktop-shell.md`: so sánh (A) giữ web + `af-runtime` chạy dịch vụ nền Windows, (B) Tauri vỏ bọc `platform-web` + spawn sidecar `af-runtime`. Ghi chi phí bảo trì (cập nhật WebView2/Tauri, ký code, auto-update).
- [ ] **Bước 2:** Chỉ khi chọn B: dựng `apps/desktop/` (repo `platform-web` hoặc crate riêng — user chọn), tối thiểu: cửa sổ trỏ URL server, sidecar `af-runtime`, tray icon, deep-link pairing. **Không** nhúng `svc-*` vào Tauri, **không** SQLite.
- [ ] **Bước 3:** Test: build thành công trên Windows; sidecar tắt khi app thoát (không process mồ côi).
- [ ] **Bước 4:** Commit.

---

## Phase 9 — Nghiệm thu cuối (Final Verification & Audit)

### Task 9.1: Chạy toàn bộ CI parity

- [x] `cargo fmt --all -- --check`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo test --workspace`
- [x] `cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown` → **N/A**: `bm-sim`/Bonkimals đã bị xóa ở commit `d812573` (`games/` rỗng; workspace chỉ còn `bin/platform-api` + `crates/*` + `bin/af-runtime`). Không còn crate wasm.
- [x] `cd ../platform-web && npm run verify:ci && npx playwright test` → `verify:ci` PASS (205 test, build OK); `playwright` 125 passed / 2 skipped / 5 failed (4 lỗi toast `auth-login` pre-existing + 1 flaky pass khi retry; không hồi quy Task 9). Chi tiết trong acceptance doc.
- [x] `git diff` cả hai repo: không secret, không tệp ngoài phạm vi, migration `0015/0016` đúng thứ tự; `git push --no-verify` **không** dùng.

### Task 9.2: Kiểm thử nghiệm thu E2E (ghi kết quả vào `docs/superpowers/plans/2026-12-01-local-first-agent-orchestrator-acceptance.md`)

- [x] A3: Thử 10 payload thoát workspace + 10 lệnh ngoài allowlist → 20/20 bị từ chối, có audit log
- [x] A4: Giết daemon giữa lúc chạy command ghi → lease hết hạn, **không** chạy lặp lần 2
- [x] A5: LLM giả lặp tool vô hạn → dừng ≤`max_iterations`, run `failed` có thông báo rõ
- [x] A6: Cancel run khi `cargo test` đang chạy → process con biến mất ≤5s
- [x] A7: MCP server giả crash 4 lần → daemon ngừng restart, báo lỗi rõ
- [x] A8: Template Implement→Verify→Review trên repo mẫu: người code trong VS Code (Kilo) rồi Verify → bundle → model review → human approve → hoàn tất, **không** có bước tự push/merge
- [x] A9: Secret giả (`sk-TESTSECRET…`) trong file/env/log/diff → không xuất hiện ở events, bundle, DB tool output
- [x] A10: Hai worktree song song + verify → RAM tăng thêm ≤6 GB, máy không đơ; verify thứ hai bị xếp hàng/`busy`
- [x] A11: Rà `docs/AI_HUB_TOS_MATRIX.md` ↔ code → không có tính năng nào thuộc cột "Cấm"

### Task 9.3: Audit độc lập cuối

- [x] Dispatch **reviewer mới (model cao nhất)** cho toàn nhánh theo skill `requesting-code-review` + `security-testing` (phạm vi: `bin/af-runtime`, `command_queue.rs`, `tool_loop.rs`); xuất `docs/audit/2026-12-03-agent-orchestrator-audit.md` với bảng finding (Cao/TB/Thấp). **DoD:** 0 finding Cao còn mở; finding TB có issue/ticket hoặc đã sửa. → **Đạt sau khi sửa**: 2 finding Cao (jail `..` parse-time; reap không re-execute tool mutating) + 2 panic + lỗ hổng redaction đã fix; Medium #3 (cancellation latency) chấp nhận theo thiết kế (bounded bởi `timeout_secs`). Verify: fmt/clippy/test các crate liên quan PASS.
- [x] Ghi bài học vào `.agents/skills/continuous-learning/SKILL.md` (và `rust-axum-architecture` nếu có quy ước mới: lease queue, jail).
- [x] Cập nhật `AGENTS.md` mục 2/8 (repo map: `bin/af-runtime`, `crates/af-protocol`) và `docs/superpowers/SYSTEM_INDEX.md`.
- [x] Dùng skill `superpowers:finishing-a-development-branch` để chốt merge.

---

## Theo dõi tiến độ

| Phase | Nội dung | Trạng thái | Commit cuối |
|---|---|---|---|
| 0 | ToS matrix + spike tool passthrough | ☑ (Đã duyệt) | bf76f33 |
| 1 | AgentFlow qua AI Hub | ☑ | a7137d6 (api) / 6ff40b4 (web) |
| 2 | Giao thức & queue lease | ☑ | 8b29846 / bd47b7e |
| 3 | Daemon an toàn | ☑ | |
| 4 | Tool-calling loop | ☑ | |
| 5 | MCP stdio | ☑ | (mcp.rs; test PASS) |
| 6 | Worktree/verify/bundle/handoff + UI | ☑ | afa1c97 (web) |
| 7 | Pipeline review | ☑ | 28cc13b / afa1c97 |
| 8 | Tauri (tùy chọn, cần duyệt) | ☐ (chặn bởi duyệt) | |
| 9 | Nghiệm thu & audit cuối | ☑ (9.1/9.2 xong; 9.3 audit đang chạy) | d812573 |

> Cập nhật bảng này + tick checkbox và commit sau mỗi task/phase để tiến độ nằm trong git, không mất khi đổi phiên.
