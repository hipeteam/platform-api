# Review độc lập (Lần 2) — Local-First Agent Orchestrator, Phase 0

- **Ngày review:** 2026-12-01
- **Verdict:** **REJECT** (còn 2 finding mức **Cao**; theo quy tắc cổng, **không được sang Phase 1**)
- **Phạm vi Phase 0:** `a41215f..03f8472` (`platform-api`), đối chiếu hiện trạng nhánh `HEAD` (`5705d8d`) và `platform-web` (`0909567`, working tree sạch).
- **Nguyên tắc:** Độc lập, mặc định nghi ngờ, chỉ ghi nhận những gì tự đọc và tự chạy; không sửa code của implementer.

---

## Đối chiếu Plan ↔ Diff (Phase 0)

| Task / Cổng | Yêu cầu trong plan | Thực tế xác minh | Trạng thái |
|---|---|---|---|
| Task 0.1 (`docs/AI_HUB_TOS_MATRIX.md`) | Bảng phân loại đủ 10+ nguồn, mỗi dòng có URL nguồn + ngày, phân biệt policy nội bộ vs ToS, user duyệt (`Đã duyệt: <ngày>`) trước Phase 1 | Bảng có 11 dòng đủ URL + ngày `2026-12-01`, tách rõ policy nội bộ vs điều khoản nhà cung cấp, đã ghi chú khoảng cách enforcement cho routing nhiều account. **Tuy nhiên dòng 38 vẫn là `(chưa duyệt)`**. | **Chưa đạt DoD** |
| Task 0.2 (`crates/svc-ai-hub/tests/tool_passthrough.rs`) | ≥5 test chứng minh `tools`/`tool_choice`/`tool_calls`/`tool_call_id`/`role:"tool"` (JSON), `delta.tool_calls[]` cắt ≥3 mảnh (SSE), và Anthropic `tool_use`/`tool_result` đi qua gateway | Có 5/5 test pass và vượt qua mutation check trên `provider.rs`. **Tuy nhiên** chỉ test `OpenAiCompatibleProvider` trực tiếp và Anthropic non-streaming; `anthropic::build_anthropic_sse_stream` bỏ rơi hoàn toàn `delta.tool_calls` (xem `P0-R2-02`) và `to_openai_request` không chuyển đổi định dạng `tool_choice` (xem `P0-R2-03`). | **Chưa đạt mục tiêu Review #7** |
| Cổng Phase 0 & Tiến độ | Không sang Phase 1 khi chưa qua cổng; tick + commit đúng | Bảng tiến độ dòng 437 đã tick `☑` với commit cũ `b8d21c4` (thay vì `03f8472`), và nhánh `master` đã commit Phase 1 (`5705d8d`) + đang sửa dở `crates/svc-agentflow/src/api/{repo.rs,routes.rs}`. | **Vi phạm cổng** |
| AGENTS.md & Guardrails | Không dependency mới, giữ `.cargo/config.toml` & `[profile.*]`, không phá `/v1/*` | Diff `a41215f..03f8472` không chạm `Cargo.toml`, `Cargo.lock`, `.cargo/config.toml`, không chạm code production của `svc-ai-hub`, không chạm `platform-web`. | **Đạt** |

---

## Bảng Finding

| ID | Mức | File:dòng | Mô tả | Cách tái hiện (lệnh/payload) | Đề xuất sửa |
|---|---|---|---|---|---|
| P0-R2-01 | **Cao** | `docs/AI_HUB_TOS_MATRIX.md:38`; `docs/superpowers/plans/2026-12-01-local-first-agent-orchestrator.md:71,96,437`; commit `5705d8d` | **Vi phạm cổng Phase 0:** DoD của Task 0.1 và Cổng Audit Phase 0 bắt buộc người dùng đọc và ghi `Đã duyệt: <ngày>` ở cuối `docs/AI_HUB_TOS_MATRIX.md` trước khi sang Phase 1. Hiện dòng 38 vẫn ghi `(chưa duyệt)`. Dù vậy, bảng tiến độ đã tick `☑` cho Phase 0 và nhánh `master` đã triển khai tiếp Phase 1 (`5705d8d` + thay đổi chưa commit ở `crates/svc-agentflow/src/api/{repo.rs,routes.rs}`). | `rg "chưa duyệt" docs/AI_HUB_TOS_MATRIX.md` → khớp dòng 38; `git log --oneline -n 5` → thấy `5705d8d feat(agentflow): ...` nằm sau `03f8472`. | Tạm dừng Phase 1 cho đến khi người dùng đọc và tự xác nhận `Đã duyệt: <YYYY-MM-DD>` vào cuối `docs/AI_HUB_TOS_MATRIX.md`, đồng thời đóng `P0-R2-02`. |
| P0-R2-02 | **Cao** | `crates/svc-ai-hub/src/anthropic.rs:394-408,504-510`; `crates/svc-ai-hub/tests/tool_passthrough.rs:163-242,276-336` | **Anthropic SSE adapter làm mất toàn bộ `delta.tool_calls` (Tập trung Review #7):** `build_anthropic_sse_stream` chỉ đọc `choice.delta.content` (`text_delta`), bỏ qua hoàn toàn `choice.delta.extra["tool_calls"]` và hardcode `"stop_reason": "end_turn"` ở dòng 507. Bộ test `tool_passthrough.rs` không phát hiện lỗi này vì chỉ test `OpenAiCompatibleProvider::stream()` trực tiếp và chỉ test Anthropic non-streaming. | Đọc `crates/svc-ai-hub/src/anthropic.rs:394-408,507`: nếu upstream SSE trả `delta.tool_calls` cắt ≥3 mảnh qua `/v1/messages` (`stream: true`), `build_anthropic_sse_stream` chỉ phát `content_block_start(text)` → `content_block_stop` → `message_delta(stop_reason: "end_turn")`, mất sạch mọi `tool_use` block. | Triển khai chuyển đổi `delta.tool_calls` sang Anthropic SSE (`content_block_start` loại `tool_use`, `content_block_delta` loại `input_json_delta`, `content_block_stop`, `stop_reason: "tool_use"`) trong `anthropic.rs`, và thêm test integration cho cả `gateway_stream::build_tracked_sse_stream` lẫn `anthropic::build_anthropic_sse_stream` với arguments cắt ≥3 mảnh. |
| P0-R2-03 | **TB** | `crates/svc-ai-hub/src/anthropic.rs:230-232`; `crates/svc-ai-hub/tests/tool_passthrough.rs:297-313` | **`anthropic::to_openai_request` chuyển tiếp nguyên trạng `tool_choice` định dạng Anthropic sang OpenAI:** Anthropic dùng `{"type": "auto"}` / `{"type": "any"}` / `{"type": "tool", "name": "..."}`, trong khi OpenAI dùng `"auto"` / `"required"` / `{"type": "function", "function": {"name": "..."}}`. Gửi nguyên object Anthropic lên upstream OpenAI-compatible có thể gây HTTP 400. Test dòng 297 truyền `{"type": "auto"}` nhưng không assert trường `tool_choice` đầu ra. | Đọc `crates/svc-ai-hub/src/anthropic.rs:230-232`: `extra.insert("tool_choice".to_string(), tc);` giữ nguyên `{"type": "auto"}`. | Chuyển đổi `tool_choice` theo spec OpenAI (`auto`→`"auto"`, `any`→`"required"`, `none`→`"none"`, `tool`→`{"type":"function","function":{"name":...}}`) trong `to_openai_request` và thêm assertion trong `tool_passthrough.rs`. |
| P0-R2-04 | **Thấp** | `crates/svc-agentflow/src/api/{llm_client.rs,repo.rs,routes.rs}` | **`cargo fmt --all -- --check` FAIL trên workspace hiện tại:** Không thuộc diff Phase 0 (`svc-ai-hub` không có lỗi format), nhưng commit Phase 1 (`5705d8d`) và thay đổi chưa commit ở `svc-agentflow` làm cổng `cargo fmt --all -- --check` thất bại (exit 1). | `cargo fmt --all -- --check` → exit 1 với diff tại `crates/svc-agentflow/src/api/{llm_client.rs,repo.rs,routes.rs}`. | Chạy `cargo fmt --all` trước khi commit ở `svc-agentflow`. |
| P0-R2-05 | **Thấp** | `docs/superpowers/plans/2026-12-01-local-first-agent-orchestrator.md:437`; `crates/svc-ai-hub/tests/tool_passthrough.rs:163-242` | **Bảng tiến độ ghi commit cũ & thiếu test qua `build_tracked_sse_stream`:** Dòng 437 ghi `Commit cuối` là `b8d21c4` (Task 0.1) thay vì `03f8472` (Task 0.2). Ngoài ra, `sse_tool_call_deltas_reassemble_in_order` mới test `OpenAiCompatibleProvider::stream()`, chưa đi qua `gateway_stream::build_tracked_sse_stream` (dù đọc code `gateway_stream.rs:334-337` thấy `serde_json::to_string(&chunk)` giữ `extra`). | Xem dòng 437 của plan và `crates/svc-ai-hub/tests/tool_passthrough.rs:217-238`. | Cập nhật commit hash mới nhất sau khi khắc phục các finding Phase 0 và bổ sung test SSE qua `build_tracked_sse_stream`. |

---

## Đã xác minh bằng lệnh

1. **Lịch sử & phạm vi diff (`platform-api` + `platform-web`):**
   - `git log --oneline -n 15` (`platform-api`): `a41215f` → `b8d21c4` (Task 0.1) → `4630f74` → `87a9c15` (review lần 1) → `03f8472` (Task 0.2 + sửa ToS matrix) → `5705d8d` (Phase 1 Task 1.1).
   - `git diff --stat a41215f..03f8472`: 4 file (`crates/svc-ai-hub/tests/tool_passthrough.rs`, `docs/AI_HUB_TOS_MATRIX.md`, `docs/audit/2026-12-01-phase-0-review.md`, `docs/superpowers/plans/2026-12-01-local-first-agent-orchestrator.md`), `+444 / -11`.
   - `git diff a41215f..03f8472 -- Cargo.toml Cargo.lock .cargo/config.toml`: rỗng (không thêm dependency, không sửa anti-lag guardrails).
   - `git -C c:\laragon\www\platform-web status`: `nothing to commit, working tree clean` (HEAD `0909567`).
2. **Formatting:**
   - `cargo fmt --all -- --check` → **exit 1** (diff chỉ nằm ở `crates/svc-agentflow/src/api/{llm_client.rs,repo.rs,routes.rs}`; `crates/svc-ai-hub` không có diff).
3. **Clippy:**
   - `cargo clippy -p svc-ai-hub --all-targets -- -D warnings` → **exit 0** (`Finished dev profile ... in 3.14s`).
4. **Tests (`svc-ai-hub`):**
   - `cargo test -p svc-ai-hub` → **exit 0**: 48 unit tests + 8 `admin_surface` + 6 `gateway_fallback` + 6 `router_wiring` + 7 `streaming_and_health` + 5 `tool_passthrough` = **80 passed, 0 failed**, 0 doc-tests.
5. **Web changed-scope (`platform-web`):**
   - `npm --prefix c:\laragon\www\platform-web run verify:changed -- --scope=agentflow` → **exit 0**: 0 file TS/TSX thay đổi, `[PASS] tsc --noEmit (19.11s)`, `[PASS] vitest (2 files, 10 passed)`.
6. **Mutation test thủ công trên `tool_passthrough.rs`:**
   - Sửa tạm `crates/svc-ai-hub/src/provider.rs` đổi `#[serde(default, flatten)]` thành `#[serde(skip)]` ở `ChatMessage.extra`, `ChatRequest.extra`, `Delta.extra`.
   - Chạy `cargo test -p svc-ai-hub --test tool_passthrough` → **exit 101** (**0 passed; 5 failed** — cả 5 test mới đều phát hiện mutation và fail đúng assertion).
   - Hoàn nguyên tức thì bằng `git checkout -- crates/svc-ai-hub/src/provider.rs`, xác nhận `git diff crates/svc-ai-hub` rỗng, và chạy lại `cargo test -p svc-ai-hub --test tool_passthrough` → **exit 0** (5 passed; 0 failed).
7. **Audit ToS & Security:**
   - `rg -n "tool" crates/svc-ai-hub/tests` → xác nhận 5 test mới trong `tool_passthrough.rs` + 1 test cũ trong `gateway_fallback.rs`.
   - `rg -n -i "auto.?click|sendkeys|sendinput|mouse_event|clipboard|GetClipboard|SetClipboard|cookie.{0,30}(read|extract|dump)|session.{0,30}(read|extract|dump)|rotate.{0,30}account|account.{0,30}rotat" crates bin scripts games` → 0 kết quả auto-click/SendKeys/clipboard/cookie-scraping; chỉ có `routing.rs:12,16` (năng lực xoay account hiện hữu đã được ghi chú khoảng cách enforcement trong `docs/AI_HUB_TOS_MATRIX.md:34`), `core-auth` test đọc cookie session hợp lệ của chính platform, và `slither-arena` đọc `segments`.

---

## Không thể xác minh

- **Xác nhận duyệt ToS matrix của người dùng:** Chưa có trong `docs/AI_HUB_TOS_MATRIX.md` (dòng 38 vẫn là `chưa duyệt`); chỉ người dùng mới có thể duyệt.
- **Tập trung Review #1–#6 (path jail, allowlist/shell, lease queue, tool loop, secret redaction, cancel/kill process):** Thuộc Phase 2–4 (`af-runtime`, `command_queue.rs`, `tool_loop.rs`), chưa tồn tại ở Phase 0 nên không có đối tượng để chạy payload kiểm thử.
- **Tương tác thật với upstream Anthropic/OpenAI live:** Kiểm tra chỉ dựa trên mock server và đọc mã nguồn adapter; không gọi API live có tính phí/key thật.

---

## Kết luận cổng Phase 0

- **Verdict: REJECT.**
- Dù Task 0.1 (nội dung ma trận) và Task 0.2 (5 test `tool_passthrough` + mutation check) đã có tiến bộ lớn so với lần review trước, vẫn còn **2 finding mức Cao**:
  1. `P0-R2-01`: Ma trận ToS chưa được người dùng duyệt theo DoD nhưng nhánh đã nhảy sang Phase 1.
  2. `P0-R2-02`: Anthropic SSE adapter (`build_anthropic_sse_stream`) bỏ rơi hoàn toàn `delta.tool_calls` và hardcode `stop_reason: "end_turn"`, chưa đạt Tập trung Review #7.
- Theo quy tắc cổng, cần xử lý dứt điểm `P0-R2-01` và `P0-R2-02` (và khuyến nghị sửa luôn `P0-R2-03`) trước khi tiếp tục Phase 1.
