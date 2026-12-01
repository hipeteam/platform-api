# Báo cáo Kiểm toán & Xác minh Độc lập — Phase 0 & Phase 1

- **Ngày kiểm toán:** 2026-12-01
- **Vai trò:** Reviewer độc lập (không tham gia implement, không sửa code)
- **Plan đối chiếu:** `docs/superpowers/plans/2026-12-01-local-first-agent-orchestrator.md`
- **Spec đối chiếu:** `docs/superpowers/specs/2026-12-01-local-first-agent-orchestrator-design.md`
- **Commits kiểm tra:**
  - `platform-api`: `b8d21c4`, `03f8472`, `bf76f33`, `1f33614` (Phase 0); `5705d8d`, `a7137d6`, `5deb2e6` (Phase 1) + trạng thái working tree hiện tại (`git status`/`git diff`)
  - `platform-web`: `6ff40b4` (Phase 1)

## Verdict: `REJECT`

**Tóm tắt lý do:**
- **Phase 0 (`svc-ai-hub`):** Phần mã nguồn và kiểm thử tool passthrough (`03f8472`, `bf76f33`) **đạt chất lượng tốt** (9/9 test trong `tool_passthrough.rs`, 84/84 test toàn crate `svc-ai-hub`, `clippy -D warnings` sạch, không phá hợp đồng `/v1/*`). Tuy nhiên **cổng ToS Matrix vẫn chưa được người dùng duyệt** (`docs/AI_HUB_TOS_MATRIX.md` chưa có dòng `"Đã duyệt: <ngày>"`).
- **Phase 1 (`svc-agentflow`):** **Không đạt** do có 2 lỗi mức Cao và 1 lỗi CI gate mức TB:
  1. Working tree có sửa đổi chưa commit ở `crates/svc-agentflow/src/api/llm_client.rs:51` (`if provider.type_ == "not-ai-hub"`) làm **FAIL** unit test `resolve_target_legacy_provider_unchanged` và phá tương thích ngược legacy provider.
  2. Test `chat_turn_parses_tool_calls` trong `llm_client.rs:283-294` là **test rỗng (no-op)** — mock server không trả `tool_calls`, test bỏ qua `Result` (`let _turn = ...`) và không có bất kỳ `assert!` nào.
  3. `cargo fmt --all -- --check` **FAIL** ở 3 file Phase 1 (`llm_client.rs`, `repo.rs`, `routes.rs`).
- **Phase 1 (`platform-web`, `6ff40b4`):** `npm run verify:changed -- --scope=agentflow` PASS (14/14 tests, `tsc --noEmit` sạch), không dùng `as any`/`@ts-ignore`, không thêm dependency mới; chỉ có 1 lỗi nhỏ về chuẩn hóa chữ hoa/thường `AI-HUB` giữa UI và backend.

---

## Bảng Finding

| ID | Mức | File:dòng | Mô tả | Bằng chứng / Lệnh tái hiện | Đề xuất sửa |
|---|---|---|---|---|---|
| F-01 | **Cao** | `crates/svc-agentflow/src/api/llm_client.rs:51` | Working tree có chỉnh sửa chưa commit đổi `if provider.type_ != "ai-hub"` thành `if provider.type_ == "not-ai-hub"`. Mọi legacy provider (`openai`, `gemini`, ...) bị `resolve_target` nhận nhầm là `ai-hub`, làm fail test và phá tương thích ngược. | `git diff` + `cargo test -p svc-agentflow` → `resolve_target_legacy_provider_unchanged ... FAILED` (`panicked at crates\svc-agentflow\src\api\llm_client.rs:265:9`). | Khôi phục `if provider.type_ != "ai-hub" { return None; }` và chạy lại `cargo test -p svc-agentflow`. |
| F-02 | **Cao** | `crates/svc-agentflow/src/api/llm_client.rs:283-294` | Test `chat_turn_parses_tool_calls` là **test rỗng (no-op)**: `MockState::default()` luôn trả text `"hello world"` (không có `tool_calls`), test chỉ gọi `let _turn = chat_turn(...).await;` mà không `expect()` và không có bất kỳ `assert!` nào kiểm tra `tools` gửi đi hay `turn.tool_calls` được parse. | Đọc `crates/svc-agentflow/src/api/llm_client.rs:214-237, 283-294`. | Cho phép `MockState` trả response chứa `tool_calls`; unwrap kết quả `chat_turn`; assert request body chứa `tools` và `turn.tool_calls` parse đúng `id`, `kind`, `function.name`, `function.arguments`. |
| F-03 | **Cao** | `docs/AI_HUB_TOS_MATRIX.md:38` | Ma trận ToS có đủ 10 nhóm nguồn + URL + ngày tra cứu `2026-12-01` + phân loại, nhưng **chưa được người dùng duyệt** (chưa có dòng `"Đã duyệt: <ngày>"`). Theo DoD Task 0.1 và Cổng Audit Phase 0, mục này là điều kiện bắt buộc trước khi chuyển sang Phase 1. | `docs/AI_HUB_TOS_MATRIX.md:38`: `**Duyệt bởi người dùng:** (chưa duyệt — người dùng đọc và ghi “Đã duyệt: <ngày>” ở đây trước Phase 1)`. | Người dùng rà soát và ghi `Đã duyệt: <YYYY-MM-DD>` vào cuối `docs/AI_HUB_TOS_MATRIX.md`. |
| F-04 | **TB** | `crates/svc-agentflow/src/api/llm_client.rs`, `repo.rs`, `routes.rs` | Vi phạm định dạng Rust (`cargo fmt --all -- --check` trả exit code 1), đặc biệt `routes.rs:389-455` bị thụt lề dư 4 khoảng trắng từ commit `a7137d6`. | `cargo fmt --all -- --check` → exit code 1, diff tại 3 file trên. | Chạy `cargo fmt --all` và commit lại. |
| F-05 | **TB** | `crates/svc-agentflow/src/api/llm_client.rs:239-318` | 6 test `#[tokio::test]` chạy song song cùng mutate biến môi trường toàn cục (`AI_HUB_INTERNAL_URL`, `AGENTFLOW_AI_HUB_KEY`) qua `env_set()`/`env_clear()` mà không đồng bộ hóa bằng `Mutex`, dễ gây race condition / flaky test. | Đọc `crates/svc-agentflow/src/api/llm_client.rs:239-318`. | Dùng `static ENV_LOCK: std::sync::Mutex<()>` trong module test hoặc tách helper nhận env trực tiếp thay vì mutate process env. |
| F-06 | **TB** | `crates/svc-agentflow/src/api/repo.rs:286-303` & `tests/router_wiring.rs:813` | `ensure_default_ai_hub_provider` dùng mẫu check-then-insert (`SELECT` rồi `create_provider`) trong khi bảng `agentflow_providers` có `CONSTRAINT uq_agentflow_provider_name UNIQUE (name)` (`migrations/0004_create_agentflow_tables.sql:48`). Hai request `GET /providers` đồng thời trước khi seed có thể gây lỗi unique violation `23505`. Ngoài ra test `ensure_default_ai_hub_provider_is_idempotent` đang `#[ignore]` nên chưa chạy trong `cargo test -p svc-agentflow`. | Đọc `repo.rs:286-303`, `migrations/0004_create_agentflow_tables.sql:48`; `cargo test -p svc-agentflow --test router_wiring` → `1 ignored`. | Dùng `INSERT ... ON CONFLICT (name) DO NOTHING` rồi `SELECT` lại theo `"type" = 'ai-hub'`; chạy kiểm chứng test idempotent với `TEST_DATABASE_URL`. |
| F-07 | **Thấp** | `crates/svc-agentflow/src/api/llm_client.rs:106-110, 297-305` | `chat_turn` gọi `resp.json().await` trước khi kiểm tra `!status.is_success()`. Nếu upstream trả lỗi HTTP 502/503/504 với body HTML/text không phải JSON, lỗi trả về sẽ là `Provider response decode error` thay vì mã HTTP. Test `chat_turn_http_error_is_err_without_secret_in_message` mới kiểm tra lỗi connect refused (`127.0.0.1:1`), chưa kiểm tra HTTP 4xx/5xx. | Đọc `crates/svc-agentflow/src/api/llm_client.rs:106-110, 297-305`. | Kiểm tra `if !status.is_success()` trước khi parse JSON, và bổ sung test mock server trả HTTP 401/500 xác nhận không lộ secret. |
| F-08 | **Thấp** | `platform-web/src/features/agentflow/components/ProviderFormDialog.tsx:33,66-82` | UI kiểm tra `type.trim().toLowerCase() === 'ai-hub'` (và `schemas.test.ts` chấp nhận `'AI-HUB'`), nhưng khi submit lại gửi `values.type.trim()` nguyên chữ hoa trong khi backend (`executor.rs:816`, `llm_client.rs`, `repo.rs:288`) so sánh phân biệt hoa thường `== "ai-hub"`. Đồng thời `ProviderFormDialog.tsx` tự viết lại logic validate thay vì gọi `validateProviderForm` từ `schemas.ts`. | `git -C ../platform-web show 6ff40b4` + `executor.rs:816`. | Chuẩn hóa `type: aiHubType ? 'ai-hub' : values.type.trim()` (hoặc so sánh case-insensitive ở backend) và dùng `validateProviderForm` trong `ProviderFormDialog.tsx`. |

---

## Kiểm tra chi tiết theo phạm vi

### 1. Phase 0
- **`docs/AI_HUB_TOS_MATRIX.md`:**
  - Đủ toàn bộ 10 nhóm nguồn theo yêu cầu (Gemini API free, Groq, DeepSeek API, OpenRouter free, Ollama local/cloud, LM Studio local/cloud, Kilo VS Code/Desktop/CLI, Antigravity, ChatGPT/Claude desktop app, MCP server, CLI chính thức OpenCode/Claude Code).
  - Mỗi dòng đều có URL nguồn chính thức, ngày kiểm tra `2026-12-01` và phân loại theo policy dự án (mặc định Handoff-only khi điều khoản chưa rõ, phân tách policy nội bộ với điều khoản nhà cung cấp).
  - **Chưa duyệt:** Dòng 38 vẫn ghi `(chưa duyệt — người dùng đọc và ghi “Đã duyệt: <ngày>” ở đây trước Phase 1)` → xem **F-03**.
- **`crates/svc-ai-hub/tests/tool_passthrough.rs` & `crates/svc-ai-hub/src/anthropic.rs` (`03f8472`, `bf76f33`):**
  - Có **9 test** trong `tool_passthrough.rs` (vượt yêu cầu ≥ 5), bao gồm đủ 5 test bắt buộc (`chat_completions_forwards_tools_field`, `response_tool_calls_roundtrip_non_stream`, `sse_tool_call_deltas_reassemble_in_order`, `role_tool_message_with_tool_call_id_forwarded`, `anthropic_messages_tool_use_maps_to_tool_calls`) cộng thêm 4 test bổ sung (`tracked_sse_frames_preserve_fragmented_tool_call_deltas`, `anthropic_tool_choice_maps_to_openai_format`, `anthropic_sse_stream_forwards_fragmented_tool_call_arguments`, `anthropic_sse_text_only_stream_keeps_end_turn_events`).
  - `anthropic.rs` mapping `tool_choice` (`auto`/`any`/`none`/`tool`) và stream `content_block_start`/`input_json_delta`/`content_block_stop`/`stop_reason: "tool_use"` gọn, không phá hợp đồng `/v1/*` (toàn bộ 84 test của `svc-ai-hub` đều PASS).

### 2. Phase 1
- **`crates/svc-agentflow` (`5705d8d`, `a7137d6` + working tree):**
  - `llm_client.rs` có đủ 6 tên test theo plan, nhưng `resolve_target_legacy_provider_unchanged` đang **FAIL** do thay đổi chưa commit ở L51 (**F-01**), `chat_turn_parses_tool_calls` là test rỗng (**F-02**), và các test có env race (**F-05**).
  - `executor.rs`: `try_invoke_provider` định tuyến `provider.type_ == "ai-hub"` qua `llm_client`, giữ nguyên nhánh legacy phía dưới và giữ nguyên JSON output (`mode`, `provider`, `output`, `usage`).
  - `rg "Authorization" crates/svc-agentflow/src`: chỉ xuất hiện 2 chỗ khi gắn header HTTP (không log header, không ghép vào thông báo lỗi).
  - `repo.rs` & `routes.rs`: `ensure_default_ai_hub_provider` được gọi trong `list_providers`, nhưng cần xử lý race `ON CONFLICT` (**F-06**) và `cargo fmt` (**F-04**).
- **`platform-web` (`6ff40b4`):**
  - Chỉ sửa 3 file (`ProviderFormDialog.tsx`, `schemas.ts`, `schemas.test.ts`); `types.ts` đã có `type: string` nên không cần đổi.
  - Khi `type = ai-hub`: ẩn `Config Schema`, hiển thị `<Alert severity="info">` giải thích dùng AI Hub nội bộ và không cần API key/config schema.
  - 0 kết quả `as any` / `@ts-ignore`, không thêm dependency mới trong `package.json`. Lưu ý nhỏ về case-sensitivity `'AI-HUB'` và trùng lặp logic validate (**F-08**).

---

## Đã xác minh bằng lệnh

### 1. `cargo test -p svc-ai-hub` (EXIT 0 — PASS)
```text
Finished `test` profile [unoptimized + debuginfo] target(s) in 0.33s
unittests src\lib.rs: 48 passed; 0 failed; 0 ignored
tests\admin_surface.rs: 8 passed; 0 failed; 0 ignored
tests\gateway_fallback.rs: 6 passed; 0 failed; 0 ignored
tests\router_wiring.rs: 6 passed; 0 failed; 0 ignored
tests\streaming_and_health.rs: 7 passed; 0 failed; 0 ignored
tests\tool_passthrough.rs: 9 passed; 0 failed; 0 ignored
  - anthropic_tool_choice_maps_to_openai_format ... ok
  - anthropic_messages_tool_use_maps_to_tool_calls ... ok
  - tracked_sse_frames_preserve_fragmented_tool_call_deltas ... ok
  - anthropic_sse_text_only_stream_keeps_end_turn_events ... ok
  - anthropic_sse_stream_forwards_fragmented_tool_call_arguments ... ok
  - chat_completions_forwards_tools_field ... ok
  - response_tool_calls_roundtrip_non_stream ... ok
  - sse_tool_call_deltas_reassemble_in_order ... ok
  - role_tool_message_with_tool_call_id_forwarded ... ok
```

### 2. `cargo clippy -p svc-ai-hub --all-targets -- -D warnings` (EXIT 0 — PASS)
```text
Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.49s
```

### 3. `rg "tool" crates/svc-ai-hub/tests` (EXIT 0 — PASS, ≥5 test xác nhận)
```text
crates/svc-ai-hub/tests\tool_passthrough.rs:async fn chat_completions_forwards_tools_field() {
crates/svc-ai-hub/tests\tool_passthrough.rs:async fn response_tool_calls_roundtrip_non_stream() {
crates/svc-ai-hub/tests\tool_passthrough.rs:async fn sse_tool_call_deltas_reassemble_in_order() {
crates/svc-ai-hub/tests\tool_passthrough.rs:async fn tracked_sse_frames_preserve_fragmented_tool_call_deltas() {
crates/svc-ai-hub/tests\tool_passthrough.rs:async fn role_tool_message_with_tool_call_id_forwarded() {
crates/svc-ai-hub/tests\tool_passthrough.rs:fn anthropic_messages_tool_use_maps_to_tool_calls() {
crates/svc-ai-hub/tests\tool_passthrough.rs:fn anthropic_tool_choice_maps_to_openai_format() {
crates/svc-ai-hub/tests\tool_passthrough.rs:async fn anthropic_sse_stream_forwards_fragmented_tool_call_arguments() {
crates/svc-ai-hub/tests\gateway_fallback.rs:async fn tools_and_multimodal_payloads_pass_through_losslessly() {
```

### 4. `rg "Authorization" crates/svc-agentflow/src` (EXIT 0 — PASS, không log header)
```text
crates/svc-agentflow/src\api\executor.rs:                .header("Authorization", format!("Bearer {api_key}"))
crates/svc-agentflow/src\api\llm_client.rs:            .header("Authorization", format!("Bearer {}", target.api_key))
```

### 5. `cargo fmt --all -- --check` (EXIT 1 — FAIL)
```text
Diff in \\?\C:\laragon\www\platform-api\crates\svc-agentflow\src\api\llm_client.rs
Diff in \\?\C:\laragon\www\platform-api\crates\svc-agentflow\src\api\repo.rs
Diff in \\?\C:\laragon\www\platform-api\crates\svc-agentflow\src\api\routes.rs
Command exited with code 1.
```

### 6. `cargo clippy -p svc-agentflow --all-targets -- -D warnings` (EXIT 0 — PASS)
```text
Checking svc-agentflow v0.1.0 (C:\laragon\www\platform-api\crates\svc-agentflow)
Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.01s
```

### 7. `cargo test -p svc-agentflow` (EXIT 1 — FAIL)
```text
running 17 tests
test api::llm_client::tests::resolve_target_legacy_provider_unchanged ... FAILED
...
---- api::llm_client::tests::resolve_target_legacy_provider_unchanged stdout ----
thread 'api::llm_client::tests::resolve_target_legacy_provider_unchanged' panicked at crates\svc-agentflow\src\api\llm_client.rs:265:9:
legacy provider must not resolve via llm_client

test result: FAILED. 16 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.00s
```
Chạy riêng integration test `cargo test -p svc-agentflow --test router_wiring` (EXIT 0):
```text
running 12 tests
test ensure_default_ai_hub_provider_is_idempotent ... ignored, requires TEST_DATABASE_URL pointing at a disposable PostgreSQL database
...
test result: ok. 11 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.32s
```

### 8. `Set-Location c:\laragon\www\platform-web; npm run verify:changed -- --scope=agentflow` (EXIT 0 — PASS)
```text
> platform-web@1.0.1 verify:changed
> node scripts/verify-changed.mjs --scope=agentflow

[PASS] tsc --noEmit (4.39s)

 ✓ src/features/agentflow/schemas.test.ts (9 tests) 6ms
 ✓ src/features/agentflow/api/realtime.test.ts (5 tests) 13ms

 Test Files  2 passed (2)
      Tests  14 passed (14)
[PASS] vitest (2 files) (1.25s)
```

### 9. Kiểm tra `as any` / `@ts-ignore` và `package.json` trên `platform-web` (`6ff40b4`)
```text
commit 6ff40b4681389e7cf74ad988600955745cf4636b
 .../agentflow/components/ProviderFormDialog.tsx    | 43 +++++++++++--------
 src/features/agentflow/schemas.test.ts             | 48 +++++++++++++++++++++-
 src/features/agentflow/schemas.ts                  | 38 +++++++++++++++++
 3 files changed, 112 insertions(+), 17 deletions(-)
rg "as any|@ts-ignore" ... -> 0 matches
```

---

## Nhắc duyệt ToS Matrix

> [!IMPORTANT]
> Tệp `docs/AI_HUB_TOS_MATRIX.md` hiện **chưa có xác nhận của người dùng** ở dòng cuối (`**Duyệt bởi người dùng:** (chưa duyệt ...)`). Vui lòng đọc kỹ bảng phân loại ToS và thêm dòng `"Đã duyệt: <ngày>"` để đóng Cổng Audit Phase 0 trước khi tiếp tục triển khai Phase 2.
