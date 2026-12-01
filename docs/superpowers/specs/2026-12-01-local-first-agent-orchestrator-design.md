# Local-First Agent Orchestrator — Thiết kế & Đánh giá lộ trình

**Ngày:** 2026-12-01 · **Repo:** `platform-api` (chính) + `platform-web` (UI) · **Plan triển khai:** [`../plans/2026-12-01-local-first-agent-orchestrator.md`](../plans/2026-12-01-local-first-agent-orchestrator.md)

## 1. Mục tiêu

Dùng AI Hub + AgentFlow làm **bộ điều phối** (orchestrator) cho các agent: tự động hóa hợp lệ bằng API chính chủ / local LLM / MCP / CLI, và **handoff 1-click** sang IDE/app trên máy (VS Code + Kilo, Antigravity…) mà không tự động hóa UI của app đóng.

## 2. Hiện trạng đã xác minh trong code (không suy đoán)

| # | Sự thật | Bằng chứng |
|---|---|---|
| F1 | AgentFlow chỉ gọi LLM **1 lần** (`stream:false`), không có vòng lặp tool | `svc-agentflow/src/api/executor.rs` `try_invoke_provider` (L805-885) |
| F2 | Executor **không bao giờ tạo** `runtime_commands`; bảng + CRUD + heartbeat có nhưng chưa nối vào thực thi | `rg runtime_command executor.rs` → 0 kết quả |
| F3 | `agentflow_runtime_commands` thiếu cột lease/attempt/seq → chưa đủ cho claim an toàn | `migrations/0004_create_agentflow_tables.sql` L158-173 |
| F4 | AgentFlow gọi provider qua `base_url` + `env://` riêng, **không qua `svc-ai-hub`** | `resolve_provider_api_key` |
| F5 | `ChatRequest`/`ChatMessage` có `#[serde(flatten)] extra` → `tools`/`tool_calls` **có khả năng** passthrough, chưa có test chứng minh (đặc biệt SSE delta + Anthropic `/v1/messages`) | `svc-ai-hub/src/provider.rs` |
| F6 | sqlx workspace chỉ bật feature `postgres`; ~19 file dùng `sqlx::query`, nhiều cast/`JSONB`/`gen_random_uuid()` | `Cargo.toml`, migrations |
| F7 | Đã có docs MCP/Skills roadmap (Phase 1-4) cần tái dùng, không làm lại | `docs/MCP_SKILLS_*.md` |

## 3. Đánh giá lộ trình cũ — các vấn đề phát hiện

| ID | Mức | Vấn đề | Quyết định sửa |
|---|---|---|---|
| P-1 | 🔴 Cao | **Chuyển SQLite để chạy desktop** = viết lại gần như toàn bộ lớp `repo` + migrations (F6), chạy 2 dialect, nhân đôi CI. Chi phí/rủi ro cao, lợi ích thấp. | **Không dual-DB.** Giữ Postgres. Desktop/daemon *kết nối* tới `platform-api` (local hoặc remote). Chỉ xem xét lại ở Phase 8 nếu có nhu cầu "cài 1-click offline". |
| P-2 | 🔴 Cao | **Nhúng cả `svc-ai-hub` + `svc-agentflow` vào Tauri** làm trùng auth/DB/deploy, 2 chế độ chạy khó bảo trì. | Daemon là **client mỏng** (outbound-only) dùng giao thức `runtime_commands`. Tauri (nếu làm) chỉ là *vỏ* bọc web + spawn sidecar daemon. |
| P-3 | 🔴 Cao | **Thiếu mô hình bảo mật cho thực thi local** (RCE surface): shell/file tool do LLM điều khiển. | Phase 3 bắt buộc: jail theo workspace root, allowlist lệnh, approval gate cho thao tác ghi/nguy hiểm, redact secret, audit log, pairing token băm + xoay vòng, timeout + giới hạn output. |
| P-4 | 🔴 Cao | **Sai lệch ToS ở lời khuyên "load-balance nhiều key free-tier"**: dùng nhiều tài khoản/project để lách quota free thường bị cấm; free tier có thể dùng dữ liệu để train. | AI Hub chỉ nạp key **của chính bạn, mỗi nhà cung cấp tối đa theo chính sách**; không xoay nhiều account để né giới hạn; ưu tiên Ollama/LM Studio local cho dữ liệu nhạy cảm. Có `docs/AI_HUB_TOS_MATRIX.md` + cờ `data_sensitivity` per provider (Phase 0). |
| P-5 | 🟠 TB | **Handoff sang Kilo/Antigravity**: ranh giới tự động hóa mơ hồ. | Chỉ làm: tạo worktree, ghi `TASK.md`, mở folder bằng CLI chính thức (`code <path>`), **người bấm chạy trong app**. Cấm auto-click/gõ prompt/đọc session/hook UI. Ghi vào ToS matrix. |
| P-6 | 🟠 TB | **Thiếu tiền đề**: tool-calling chưa được chứng minh qua AI Hub (F5) và executor không enqueue command (F2). Lộ trình cũ nhảy thẳng sang Tauri. | Đảo thứ tự: Gateway tool passthrough → AgentFlow qua AI Hub → protocol command → daemon → loop → MCP → worktree/review → Tauri **sau cùng**. |
| P-7 | 🟠 TB | **Queue command chưa an toàn** (F3): 2 daemon cùng claim, daemon chết giữa chừng, retry gây chạy lặp tool ghi. | Thêm `attempts`, `lease_expires_at`, `claimed_by`, `seq`, `idempotency_key`; claim bằng `FOR UPDATE SKIP LOCKED`; reaper trả lease hết hạn; tool ghi idempotent. |
| P-8 | 🟠 TB | **Vòng lặp tool không giới hạn** → đốt quota, treo. | `max_iterations`, ngân sách token, phát hiện lặp (cùng tool+args ≥3 lần), hủy qua `RunControlRegistry`. |
| P-9 | 🟠 TB | **Worktree trên Windows**: `target/` Rust + `node_modules` mỗi worktree rất nặng (máy 16 GB), path dài. | Dùng chung `CARGO_TARGET_DIR`, `npm ci` lazy/tuỳ chọn, giới hạn số worktree song song = 2, đặt worktree ngắn (`<repo>/../.wt/<id>`), kế thừa guardrail `jobs=6`. |
| P-10 | 🟡 Thấp | **Git watcher + auto verify liên tục** gây lag. | Verify **theo yêu cầu** hoặc debounce ≥10s, một job verify tại một thời điểm, theo guardrail anti-lag trong `AGENTS.md`. |
| P-11 | 🟡 Thấp | **Review bằng model cao cấp mà không có cổng deterministic** → tốn token, kết quả không lặp lại. | Pipeline: fmt/clippy/test (deterministic) → rút gọn diff → model review → người duyệt. Model review chỉ nhận diff + kết quả gate, không nhận secret. |
| P-12 | 🟡 Thấp | **Dependency mới** (Tauri, `@tauri-apps/*`) vi phạm guardrail "không thêm dep nếu chưa được duyệt". | Phase 8 bị chặn bởi **cổng phê duyệt người dùng**; Phase 1-7 không thêm crate/npm package ngoài workspace (dùng `reqwest` long-poll, không thêm websocket client). |
| P-13 | 🟡 Thấp | Lộ trình cũ không có tiêu chí nghiệm thu/đo lường. | Mỗi phase có DoD + gate review + audit; Phase 9 có checklist nghiệm thu end-to-end. |

## 4. Kiến trúc chốt

```text
platform-web (React/MUI)  ── HTTPS/SSE ──►  platform-api (axum, Postgres)
  Runs / Approvals / Runtimes / Worktrees UI     ├─ svc-ai-hub      (LLM gateway: routing, fallback, quota, tool passthrough)
                                                 └─ svc-agentflow   (DAG + tool-loop + command queue)
                                                         ▲  outbound long-poll (pairing token)
                                                         │
                                         af-runtime (Rust daemon, máy local, KHÔNG nhận kết nối vào)
                                           ├─ tools: fs / exec(allowlist) / git / worktree
                                           ├─ MCP stdio client (spawn & proxy tool)
                                           └─ verify runner (fmt/clippy/test, debounce, 1 job)
                                                         │ mở folder bằng CLI chính thức
                                                         ▼
                                    VS Code+Kilo · Antigravity · app khác (người thao tác trong app)
```

Nguyên tắc: **tự động hóa 100% chỉ với API chính chủ / local LLM / MCP / CLI chính thức; app có UI = handoff do người kích hoạt**.

## 5. Ngoài phạm vi (YAGNI)

SQLite/dual-DB, tự dựng editor/IDE, auto-click UI app đóng, proxy session/cookie của ChatGPT/Claude/Antigravity/Kilo, websocket client mới, Tauri trước khi Phase 1-7 ổn định.

## 6. Bổ sung hợp đồng Worktrees UI (Task 6.4)

Các endpoint worktree hiện có chỉ đọc danh sách, nhận `diff` do client gửi để dựng bundle, và trả tools rỗng; runtime command lại yêu cầu run/step. Vì API không có quyền truy cập filesystem của daemon, không dùng giả lập command từ browser hay tạo bundle rỗng.

**Phương án:** Dùng hàng đợi `agentflow_worktree_actions` độc lập, có action ID, runtime/worktree ID, loại action, trạng thái, lease và kết quả. API quản trị tạo action theo worktree ID; runtime claim/complete qua bearer runtime token; daemon chỉ nhận đường dẫn worktree từ record đã xác thực và vẫn kiểm tra path nằm trong `.wt/`. Các loại action giới hạn ở `verify`, `open_ide`, `review_bundle`; review bundle lấy diff tại daemon rồi API áp dụng redaction, lưu bundle và trả Markdown để tải xuống. Heartbeat đăng ký tools khả dụng để endpoint tools trả dữ liệu thật.

**Đã cân nhắc:** (A) gửi lệnh tự do từ trình duyệt — bị loại vì không ràng buộc run/step và mở rộng bề mặt thực thi; (B) tạo run/step giả cho mỗi nút — tái dùng queue nhưng làm bẩn lịch sử workflow và buộc action vận hành qua executor; (C) action queue có kiểu riêng — được chọn vì giữ quyền thực thi tại daemon, không cần LLM, và cho phép UI theo dõi trạng thái bền vững.

**Model review:** Ước lượng prompt trước mỗi request, từ chối vượt 16.000 token; không retry AgentFlow khi AI Hub trả HTTP 429. Không thêm dependency hay thay đổi hợp đồng public AI Hub.
