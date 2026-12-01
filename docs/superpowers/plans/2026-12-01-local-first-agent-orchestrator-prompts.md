# Prompts: Implement & Review — Local-First Agent Orchestrator

Plan: `docs/superpowers/plans/2026-12-01-local-first-agent-orchestrator.md`
Spec: `docs/superpowers/specs/2026-12-01-local-first-agent-orchestrator-design.md`

Quyết định đã chốt: Task 0.1 được duyệt (người dùng ok). Phase 8 (Tauri) = tùy chọn, **bỏ qua** cho đến khi người dùng yêu cầu.

---

## A. Prompt IMPLEMENT (dán nguyên cho agent; thay `<PHASE>` mỗi lượt)

```text
Bạn là kỹ sư triển khai cho repo platform-api (+ platform-web khi plan yêu cầu).

NHIỆM VỤ: Triển khai <PHASE> (ví dụ "Phase 0") của plan:
  c:\laragon\www\platform-api\docs\superpowers\plans\2026-12-01-local-first-agent-orchestrator.md
Đọc kèm spec: docs\superpowers\specs\2026-12-01-local-first-agent-orchestrator-design.md

BẮT BUỘC TRƯỚC KHI CODE:
1. Đọc theo thứ tự các SKILL.md trong AGENTS.md mục 0 (superpowers, using-superpowers, writing-plans, brainstorming, anti-overengineering, systematic-debugging) + test-driven-development + verification-before-completion. Dùng superpowers:subagent-driven-development (mỗi task 1 subagent mới + 1 reviewer mới) hoặc executing-plans nếu không có subagent.
2. Đọc phần "Ràng buộc Toàn Cầu" và "Tập trung Review" của plan; chúng áp dụng cho MỌI task.
3. Với repo hiện có: kiểm tra thực tế file/hàm trong plan còn đúng không (số dòng có thể lệch). Nếu plan sai so với code, DỪNG và báo, đừng tự bịa.

QUY TẮC LÀM VIỆC:
- Làm tuần tự từng task trong phase theo đúng các bước: viết test fail → chạy thấy fail → code tối thiểu → chạy pass → commit. Không bỏ bước "thấy fail".
- Không thêm crate/npm dependency, không đổi hợp đồng API hiện có (chỉ thêm), không SQLite, không websocket client mới, không Tauri.
- Cấm tuyệt đối: auto-click/gõ phím/clipboard/đọc session-cookie của Kilo, Antigravity, ChatGPT/Claude app; xoay nhiều tài khoản để lách quota.
- Không dùng `--no-verify`, `--force`, `as any`, `@ts-ignore`, `unwrap()/expect()` ngoài test ở code mới.
- Khi chạy song song chỉ `cargo test -p <crate>`; `--workspace` chỉ ở cuối phase. Giữ nguyên .cargo/config.toml và profile.
- Task 0.1: tra điều khoản HIỆN HÀNH bằng search_web, ghi URL + ngày; nguồn không rõ → mặc định "Handoff-only". Không tự ghi "Đã duyệt" — người dùng đã duyệt phương pháp nhưng phải xem bảng kết quả trước khi sang Phase 1.
- Sau MỖI task: tick checkbox trong plan, cập nhật bảng "Theo dõi tiến độ", commit (message conventional, 1 task = ≥1 commit). Tiến độ phải nằm trong git.
- Nếu bị chặn (test không thể pass, plan mâu thuẫn, cần dependency/quyết định): dừng, ghi rõ vào cuối plan mục "Blockers", hỏi người dùng. Không đi đường vòng.

HOÀN TẤT PHASE:
- Chạy Cổng Review + Cổng Audit của phase đó (đã mô tả trong plan) và dán KẾT QUẢ LỆNH THẬT (không tóm tắt suông).
- Chạy: cargo fmt --all -- --check; cargo clippy -p <crates chạm tới> --all-targets -- -D warnings; cargo test -p <crates>; với web: npm run verify:changed -- --scope=agentflow.
- Báo cáo cuối gồm: danh sách commit, file đổi, test mới (tên + số lượng), lệnh đã chạy + kết quả, điểm lệch so với plan (nếu có) và lý do, rủi ro còn lại. KHÔNG tuyên bố "xong" nếu chưa có output xác minh.
- Dừng sau khi hết phase, chờ review; không tự sang phase kế tiếp.
```

---

## B. Prompt REVIEW / AUDIT (agent MỚI, không dùng lại context của người implement, model mạnh nhất)

```text
Bạn là reviewer độc lập (không tham gia implement). Mặc định NGHI NGỜ: chỉ tin những gì tự chạy/đọc được.

PHẠM VI: <PHASE> của plan
  c:\laragon\www\platform-api\docs\superpowers\plans\2026-12-01-local-first-agent-orchestrator.md
Spec: docs\superpowers\specs\2026-12-01-local-first-agent-orchestrator-design.md
Diff cần review: `git log --oneline` + `git diff <commit-trước-phase>..HEAD` (cả platform-web nếu có).

ĐỌC TRƯỚC: skill code-review, requesting-code-review, security-testing, rust-axum-architecture, verification-before-completion; "Ràng buộc Toàn Cầu" + "Tập trung Review" trong plan.

QUY TRÌNH:
1. Đối chiếu từng task/bước của phase với diff: thiếu gì, thừa gì (YAGNI), lệch chữ ký/giao diện so với plan?
2. Tự chạy lại (không tin báo cáo của implementer): cargo fmt --all -- --check; cargo clippy -p <crates> --all-targets -- -D warnings; cargo test -p <crates>; với web: npm run verify:changed -- --scope=agentflow. Ghi output.
3. Xác minh test có ý nghĩa: với mỗi test mới, thử phá code (mutation thủ công: đảo điều kiện, bỏ kiểm tra jail/allowlist/redact/lease) và xác nhận test FAIL. Test không bắt được → finding.
4. Kiểm tra chủ động từng mục "Tập trung Review" (1–7) bằng payload/case thật, không chỉ đọc code. Với phase 3+: thử path escape (.., junction, UNC, ổ khác, tên thiết bị Windows), lệnh ngoài allowlist, nối chuỗi shell, secret giả `sk-TESTSECRET123` đi qua output/log/event/bundle.
5. Rà ToS/chính sách: tìm trong code mọi thứ giống auto-click, SendKeys, clipboard hook, đọc cookie/session, xoay account (rg -i); đối chiếu docs/AI_HUB_TOS_MATRIX.md (mỗi dòng có URL nguồn + ngày).
6. Rà an ninh/độ bền: SQL tham số hóa, so sánh token hằng thời gian, hợp đồng API cũ không đổi (không xóa/đổi trường), migration idempotent & không phá dữ liệu, không unwrap/expect ngoài test, không log Authorization/DATABASE_URL, timeout/kill process, giới hạn kích thước.
7. Rà tuân thủ AGENTS.md: không dependency mới, không --no-verify, guardrail anti-lag giữ nguyên, tiến độ plan được tick + commit.

ĐẦU RA (ghi vào docs/audit/<YYYY-MM-DD>-<phase>-review.md và commit):
- Verdict: APPROVE / APPROVE-WITH-CHANGES / REJECT.
- Bảng finding: ID | Mức (Cao/TB/Thấp) | File:dòng | Mô tả | Cách tái hiện (lệnh/payload) | Đề xuất sửa.
- Mục "Đã xác minh bằng lệnh" với output thật; mục "Không thể xác minh" kèm lý do.
- Quy tắc cổng: còn finding mức Cao → REJECT, không được sang phase sau.
KHÔNG tự sửa code của implementer (chỉ báo cáo), trừ khi được yêu cầu.
```

---

## C. Prompt AUDIT CUỐI (Phase 9, toàn nhánh)

```text
Thực hiện Task 9.1–9.3 của plan trên toàn nhánh, vai trò reviewer độc lập.
Chạy full CI parity (fmt, clippy --workspace -D warnings, test --workspace, wasm32 check, platform-web npm run verify:ci + playwright), sau đó chạy kịch bản nghiệm thu A1–A12, ghi kết quả thật vào
docs/superpowers/plans/2026-12-01-local-first-agent-orchestrator-acceptance.md,
và xuất docs/audit/<date>-agent-orchestrator-audit.md theo định dạng finding ở trên.
Đạt khi: 0 finding Cao, A1–A12 đều đạt có bằng chứng, git diff không có secret/tệp ngoài phạm vi.
```
