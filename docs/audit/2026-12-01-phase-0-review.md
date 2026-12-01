# Review độc lập — Local-First Agent Orchestrator, Phase 0

- **Verdict: REJECT**
- **Phạm vi diff:** `1836c87..4630f74` (`platform-api`)
- **Kết quả diff:** 4 file tài liệu mới; không có thay đổi code, migration, dependency hoặc file `platform-web`.
- **Nguyên tắc:** Chỉ ghi nhận điều tự đọc/chạy/xác minh được. Không sửa code của implementer.

## Findings

| ID | Mức | File:dòng | Mô tả | Cách tái hiện (lệnh/payload) | Đề xuất sửa |
|---|---|---|---|---|---|
| P0-01 | **Cao** | `docs/superpowers/plans/2026-12-01-local-first-agent-orchestrator.md:66-96`; `docs/AI_HUB_TOS_MATRIX.md:37` | Phase 0 chưa đạt DoD. Task 0.1 còn bỏ trống bước 1–3 và chưa được người dùng duyệt; chỉ bước commit được tick. Task 0.2 vẫn bỏ trống toàn bộ, không có test target đã cam kết (5 test JSON/SSE/Anthropic), nên cổng phase không thể pass. | `cargo test -p svc-ai-hub --test tool_passthrough` → `error: no test target named 'tool_passthrough'`; `rg --files crates\svc-ai-hub\tests` chỉ liệt kê 4 test file hiện hữu. | Hoàn tất và ghi bằng chứng cho 0.1; lấy xác nhận của người dùng theo DoD. Hoàn tất Task 0.2, chạy đủ 5 test được nêu và cập nhật tick/cổng trước khi chuyển phase. |
| P0-02 | **TB** | `docs/AI_HUB_TOS_MATRIX.md:17-18`; `docs/superpowers/plans/2026-12-01-local-first-agent-orchestrator.md:21` | Phân loại và diễn giải ToS chưa khớp ranh giới đã chốt. Kilo gộp VS Code, CLI và Desktop dưới “Tự động hóa”, trong khi plan cấm tự động hóa UI và yêu cầu handoff do người dùng kích hoạt. Ngược lại, dòng Antigravity khẳng định dùng/đóng gói `agy` trong agent khác vi phạm ToS, nhưng điều khoản hiện hành cho phép gọi harness nguyên trạng qua giao diện hỗ trợ, kể cả CLI headless và dùng làm tool/subagent. Có thể giữ chính sách nội bộ nghiêm hơn ToS, nhưng phải ghi rõ đó là policy của dự án, không khẳng định sai điều khoản nhà cung cấp. | Đối chiếu 2 dòng trên với https://kilo.ai/terms và https://antigravity.google/terms (mục 6 cho phép các giao diện hỗ trợ, CLI headless và gọi làm tool/subagent). | Tách từng modality: Kilo UI/extension là handoff và chỉ tác vụ CLI/API được nhà cung cấp hỗ trợ mới có thể automation; ghi Antigravity handoff-only là policy nội bộ nếu đó là lựa chọn dự án, đồng thời mô tả chính xác giới hạn runtime/proxy trong ToS. |
| P0-03 | **TB** | `docs/AI_HUB_TOS_MATRIX.md:14` | Câu “50 req/day” và việc tạo nhiều tài khoản/keys để lách hạn mức bị cấm không được chứng minh bởi URL đang dẫn. Tài liệu giới hạn chính thức của OpenRouter lại nói thêm tài khoản hoặc API key không làm tăng rate limit; do đó mô tả hiện tại ít nhất gây hiểu nhầm về cơ chế hạn mức. | Mở https://openrouter.ai/docs/limits: nội dung nêu “Making additional accounts or API keys will not affect your rate limits”. Các URL hiện được trích ở dòng 14 là Terms và provider logging, không phải trang limits. | Dẫn trang limits/pricing hiện hành và mô tả chính xác hạn mức theo loại model/tài khoản; chỉ gắn nhãn vi phạm ToS nếu điều khoản được trích dẫn nói rõ như vậy. |
| P0-04 | **TB** | `docs/AI_HUB_TOS_MATRIX.md:13,19` | Một số nguồn quan trọng không truy xuất/không đủ để xác nhận nội dung. URL Anthropic ở dòng 19 chứa literal `...` nên không phải link nguồn; OpenAI Service Terms chủ yếu là API terms nhưng dòng này kết luận về dữ liệu ChatGPT cá nhân; dòng DeepSeek nêu User Agreement §4.3 nhưng không dẫn URL trực tiếp tới User Agreement. | Mở URL Anthropic đang ghi ở dòng 19: path có `...`; đối chiếu https://www.anthropic.com/legal/consumer-terms và https://openai.com/policies/terms-of-use; dòng 13 hiện không dẫn `https://cdn.deepseek.com/policies/zh-CN/deepseek-terms-of-use.html`. | Thay bằng URL chính thức, truy cập được, đúng phạm vi consumer/app/API; dẫn riêng văn bản gốc cho từng kết luận về training, retention và proxy/relay. |
| P0-05 | **TB** | `docs/AI_HUB_TOS_MATRIX.md:25`; `crates/svc-ai-hub/src/routing.rs:82`; `crates/svc-ai-hub/src/admin/accounts.rs:133`; `crates/svc-ai-hub/src/repo/accounts.rs:99`; `crates/svc-ai-hub/src/gateway.rs:531` | Ma trận quy định một tài khoản chủ sở hữu cho mỗi provider và không xoay account để lách quota, nhưng code hiện hữu cho phép tạo nhiều account cùng provider và chọn/đổi candidate qua `RoundRobin`/`HealthAware`, sau đó gateway thử lần lượt các account. Không thấy ở đường đi này kiểm tra rằng các account cùng một chủ sở hữu hoặc việc xoay không nhằm né quota. Đây là năng lực hiện có, không phải thay đổi của diff; ma trận hiện không nêu khoảng cách này. | `rg -n 'RoutingMode::RoundRobin \\| RoutingMode::HealthAware|for account_id in candidates|pub async fn create_account' crates\\svc-ai-hub\\src` → các vị trí ở trên. | Ghi nhận đây là capability cần gate; trước khi cho workflow tự động dùng routing này, xác định/kiểm chứng policy account ownership và cấm quota evasion, hoặc giới hạn routing phù hợp. Không coi nguyên tắc trong tài liệu là enforcement đã có. |

## Đã xác minh bằng lệnh

- `git --no-pager log --oneline --reverse 1836c87..HEAD` → 4 commit tài liệu, kết thúc tại `4630f74`.
- `git --no-pager diff --name-status 1836c87..HEAD` → chỉ 4 file docs mới: ToS matrix, plan, spec, prompts; không có code/migration/dependency diff.
- `git --no-pager diff --check 1836c87..HEAD` → không có lỗi whitespace.
- `cargo fmt --all -- --check` → exit 0.
- `cargo clippy -p svc-ai-hub --all-targets -- -D warnings` → exit 0.
- `cargo test -p svc-ai-hub` → exit 0; 75 test unit/integration pass, 0 fail; 0 doc tests.
- `cargo test -p svc-ai-hub --test tool_passthrough` → exit 101; target không tồn tại. Các test hiện hữu gồm `admin_surface`, `gateway_fallback`, `router_wiring`, `streaming_and_health`. Trong đó chỉ có test tool passthrough hiện hữu ở `gateway_fallback`; không tương đương bộ 5 case của plan.
- `rg -n -i 'auto.?click|sendkeys|sendinput|mouse_event|clipboard|GetClipboard|SetClipboard|cookie.{0,30}(read|extract|dump)|session.{0,30}(read|extract|dump)|rotate.{0,30}account|account.{0,30}rotat' crates bin apps scripts games` → không thấy auto-click/SendKeys/clipboard hook; có dấu vết routing account đã nêu tại P0-05.
- `rg --files` không tìm thấy crate/thư mục `af-runtime`.
- Tại `platform-web`, `npm run verify:changed -- --scope=agentflow` → exit 0; 0 file TS/TSX thay đổi, `tsc --noEmit` pass, 2 test files/10 tests pass. Có cảnh báo Node `DEP0190` từ script hiện hữu; không thuộc diff review.
- `git status --short` trước khi tạo báo cáo → sạch.
- Đã mở các URL nhà cung cấp được trích trong ma trận bằng `web_fetch`; đối chiếu trực tiếp phát hiện các vấn đề P0-02–P0-04. Các nguồn được mở gồm Gemini, Groq, DeepSeek, OpenRouter, Ollama, LM Studio, Kilo, Antigravity, OpenAI, Anthropic, MCP và OpenCode.

## Mutation / kiểm tra chủ động

- Không có test mới trong diff để mutation-test. Test target được yêu cầu ở Task 0.2 không tồn tại, nên không thể thực hiện mutation trên 5 test đó.
- Không chạy payload path escape, shell metacharacter, secret redaction, lease/cancel hoặc tool-loop: phase 0 chưa có `af-runtime` hay các runtime thay đổi; plan đánh dấu phase này không triển khai runtime. Không thể kết luận các kiểm soát 1–7 hoạt động từ các test gateway hiện có.
- Không có API contract, SQL, migration, auth, timeout/kill-process hay giới hạn output nào được sửa trong diff; không áp dụng kiểm thử mutation cho các phần này.

## Không thể xác minh

- User approval của ToS matrix: chưa có; file ghi rõ chưa duyệt. Đây là DoD cần người dùng xác nhận, không thể suy ra từ commit.
- Việc một workflow cụ thể tuân ToS trong từng trường hợp sử dụng thực tế: chỉ đối chiếu văn bản nguồn công khai, không thay thế tư vấn pháp lý.
- Các test payload cho path jail, command allowlist, lease, loop, redaction, cancel và SSE fragmented tool calls: không có runtime/đầu vào chạy tương ứng trong diff phase 0.

## Kết luận

Các gate format, clippy, test AI Hub và web changed-scope hiện chạy qua, nhưng không đóng các thiếu hụt của Phase 0. Còn finding **Cao** P0-01; theo cổng trong plan, **không chuyển sang Phase 1**.

## Remediation follow-up

Scope được người dùng chọn: sửa docs và hoàn tất Task 0.2; không đổi routing runtime và không tự ghi xác nhận ToS thay người dùng.

- P0-01: đã thêm `crates/svc-ai-hub/tests/tool_passthrough.rs` với 5 test theo plan; test/clippy pass. Phần DoD cần người dùng duyệt ma trận vẫn đang chờ.
- P0-02–P0-04: ma trận đã phân biệt policy dự án với ToS nhà cung cấp, sửa giới hạn OpenRouter, và thay/thêm nguồn chính thức. Antigravity/Kilo được phân tách theo UI handoff và CLI.
- P0-05: ma trận nay ghi rõ routing nhiều account/fallback là capability hiện hữu và policy chưa được enforce; không thay đổi runtime theo scope người dùng chọn.
- Mutation check: bỏ `flatten` của `ChatRequest.extra` làm test forward-tools fail; bỏ `ChatMessage.extra` làm response, role-tool và Anthropic mapping tests fail; bỏ `Delta.extra` làm SSE delta test fail. Các mutation đã được hoàn nguyên; `provider.rs` không có diff cuối.
- Gate sau hoàn nguyên: `cargo fmt --all -- --check` pass; `cargo clippy -p svc-ai-hub --all-targets -- -D warnings` pass; `cargo test -p svc-ai-hub` pass (80 tests, 0 fail); `git diff --check` pass.

**Trạng thái phase:** ToS matrix vẫn chưa được người dùng duyệt. Verdict của review range gốc không đổi; cần xác nhận người dùng trước Phase 1.
