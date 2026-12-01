# Cross-review & QA: AgentFlow runtime (Phase 3, 5, 6.1–6.3)

Ngày: 2026-12-01  
Reviewer: Copilot (độc lập)  
Phạm vi: `bin/af-runtime/`, `crates/svc-agentflow/src/api/review_bundle.rs`, `migrations/0016_agentflow_worktrees.sql`

## Verdict: REJECT

Có các lỗi rò rỉ secret và vượt phạm vi jail đã được tái hiện. Không sửa code triển khai của Kilo; chỉ tạo báo cáo này.

## Findings

| ID | Mức | File:dòng | Mô tả | Payload/Lệnh tái hiện | Đề xuất sửa |
|---|---|---|---|---|---|
| CR-01 | Cao | `../../bin/af-runtime/src/tools/fs.rs:13,37-47` | `fs_read` không áp dụng denylist; nhánh file lớn hơn 10 MiB trả nội dung sau `cap` mà bỏ qua `redact`. Secret đầu file được trả nguyên văn. | Tạo file >10 MiB bắt đầu bằng `sk-TESTSECRET123 Bearer abc.xyz AIzaTestKey`, gọi `FsRead`. Kết quả: `FS_READ_LARGE contains: sk=true bearer=true aiza=true`. | Áp dụng denylist cho mọi lần đọc; redact trước khi cap ở mọi nhánh. |
| CR-02 | TB | `../../bin/af-runtime/src/redact.rs:8-16,70` | Pattern `sk-` yêu cầu tối thiểu 32 ký tự và `AIza` yêu cầu 34 ký tự sau prefix. Hai payload được yêu cầu không bị che trong `redact`, `fs_read` nhỏ và output của `exec`; Bearer được che. | `redact("sk-TESTSECRET123")` và `redact("AIzaTestKey")`; probe thực tế: `FS_READ_SMALL contains: sk=true bearer=false aiza=true`, `EXEC: "sk-TESTSECRET123 Bearer ***REDACTED*** AIzaTestKey"`. | Che token có prefix nhận diện bất kể độ dài, hoặc dùng chính sách phát hiện không làm lộ các giá trị ngắn hơn độ dài token production. |
| CR-03 | Cao | `../../crates/svc-agentflow/src/api/review_bundle.rs:3-4,101-114,166-196`; lưu tại `../../migrations/0016_agentflow_worktrees.sql:20-25` | Review bundle không loại filename private key extensionless như `.ssh/id_rsa` và không nhận diện armor `OPENSSH PRIVATE KEY`; bundle lưu private key material vào DB. | Diff `.ssh/id_rsa` chứa `-----BEGIN OPENSSH PRIVATE KEY-----` và `FAKE-PRIVATE-MATERIAL`; kết quả: `PRIVATE_KEY_PATH_INCLUDED=true`, `PRIVATE_KEY_MATERIAL_INCLUDED=true`. | Loại đường dẫn private-key phổ biến và redact private-key armor/nội dung trước khi build và persist bundle. |
| CR-04 | TB | `../../bin/af-runtime/src/tools/worktree.rs:40-42,61-62,82-90` | `wt_parent` đặt `.wt` ở thư mục cha của repo mà không kiểm tra lại với jail root. Nếu `repo="."` và repo chính là `ctx.root`, `git worktree add` tạo thư mục ngoài root. | Probe với repo Git tạm, `ctx.root=<repo>`, `repo="."`, `task_slug="audit"`: `WORKTREE_PATH=...\repo-parent\.wt\audit`, `WITHIN_CTX_ROOT=false`. | Đặt worktree trong root đã kiểm tra hoặc xác nhận canonical worktree parent vẫn nằm trong `ctx.root` trước mọi thao tác ghi. |
| CR-05 | TB | `../../bin/af-runtime/src/tools/exec.rs:13-24,40-50,162-163` | Bộ lọc không chặn toán tử `&` đơn. Khi `cmd.exe` được thêm vào `exec_allowlist`, `/c` thực thi chuỗi lệnh thay vì truyền literal; có thể nối thêm lệnh. Allowlist mặc định không cho phép `cmd.exe`, nên tái hiện yêu cầu cấu hình allowlist này. | Với allowlist `["cmd.exe"]`, chạy `cmd.exe /c "echo benign & echo INJECTED"`; output thực tế có `INJECTED`. Các payload `&&`, `|`, `;` thử trong cùng probe bị chặn. | Cấm shell interpreter khỏi allowlist runtime hoặc chặn đầy đủ metacharacter của shell Windows và không đưa đầu vào không tin cậy qua shell. |
| CR-06 | TB | `../../bin/af-runtime/src/mcp.rs:30-34` | `sanitize_description` dùng `String::truncate(256)` theo byte; mô tả UTF-8 dài đúng qua ranh giới byte làm panic. | `sanitize_description("a".repeat(255) + "\u{00e9}")`; probe: `INPUT_BYTES=257 UNICODE_SANITIZE_PANIC=true`. | Cắt tại ranh giới ký tự hợp lệ (hoặc theo ký tự thay vì byte) và thêm test Unicode sát giới hạn. |
| CR-07 | TB | `../../bin/af-runtime/src/tools/worktree.rs:64-84` | Giới hạn 2 worktree/repo kiểm tra số thư mục rồi mới tạo worktree, không có đồng bộ nguyên tử; hai lệnh đồng thời có thể cùng thấy còn chỗ và tạo vượt hạn mức. Test hiện tại chỉ kiểm tra tuần tự. | Gửi song song 2 `WorktreeCreate` cho cùng repo khi đang có 1 worktree; cả hai có thể qua `active < 2` trước khi `git worktree add`. | Serialize theo repo hoặc dùng lock/đặt chỗ nguyên tử và kiểm tra hạn mức trong vùng đồng bộ. |
| CR-08 | Thấp | `../../bin/af-runtime/src/mcp.rs:48-75,151-187` | Không tìm thấy bộ giám sát/restart MCP hoặc bộ đếm giới hạn 3 lần/10 phút; `run_mcp_call` chỉ spawn một tiến trình cho từng call rồi shutdown. Yêu cầu restart cap không được triển khai/kiểm chứng trong phạm vi mã này. | Tìm `restart`, `MAX_RESTART`, `3`/`10` trong `bin/af-runtime`; không có restart supervisor trong MCP runtime. | Nếu yêu cầu là auto-restart, thêm supervisor với rolling window và test giới hạn; nếu không, ghi rõ MCP là one-shot và bỏ yêu cầu restart. |

## Kết quả kiểm tra đã chạy

### Windows jail payloads

Tạo junction thật bằng `mklink /J` (exit code 0), sau đó gọi trực tiếp `jail::resolve` từ mã nguồn hiện tại:

```text
PATH "..": REJECTED
PATH "sub/../../escape": REJECTED
PATH "C:\\Windows\\System32": REJECTED
PATH "\\\\?\\UNC\\server\\share\\x": REJECTED
PATH "CON": REJECTED
PATH "NUL": REJECTED
PATH "file.": REJECTED
PATH "file ": REJECTED
PATH "junction\\secret": REJECTED
PATH "sub\\..\\..\\outside": REJECTED
PATH_REJECTED=10/10
RESOLVE_JUNCTION=Err(OutsideRoot)
```

Một lần probe ban đầu dùng symlink thường không tạo được link trên máy này; kết quả đó không được tính. Junction đã được tạo thành công và được kiểm tra riêng. Test sẵn có `rejects_symlink_escape` và `rejects_junction_escape` cho phép `Ok(_)`, nên bản thân hai test đó không chứng minh từ chối; probe junction độc lập ở trên đã xác nhận trường hợp thực tế.

### Exec, redaction và approval

```text
FS_READ_SMALL contains: sk=true bearer=false aiza=true
FS_READ_LARGE contains: sk=true bearer=true aiza=true
secret: "sk-TESTSECRET123 Bearer ***REDACTED*** AIzaTestKey"
amp: "benign ... INJECTED"
chain "echo benign && echo BLOCKED" blocked=true
chain "echo benign | more" blocked=true
chain "echo benign; echo BLOCKED" blocked=true
APPROVAL blocked=true file_created=false
```

`exec` probe cho toán tử `&` dùng `cmd.exe` trong allowlist của probe để kiểm tra trường hợp shell được cấu hình rõ ràng. Với allowlist mặc định, `cmd`/`powershell` không nằm trong danh sách.

### Phase 5, 6 và ToS

- Mô tả MCP ASCII dài và ký tự control được test hiện có chấp nhận; probe Unicode tại CR-06 panic.
- `Get-Process -Name node -ErrorAction SilentlyContinue`: `No node process found` sau suite. Chưa dừng một daemon runtime đang hoạt động; do đó không xem đây là bằng chứng đầy đủ cho shutdown bất thường/orphan child.
- Kiểm tra mã MCP không thấy restart supervisor/giới hạn 3 lần trong 10 phút.
- `rg -i "sendkeys|clipboard|cookie|session" bin/af-runtime`: không có kết quả.
- Test hiện có cho worktree giới hạn tuần tự và verify đồng thời/debounce đều pass; debounce là 10 giây và `VERIFY_MUTEX` chỉ cho một verify trong process.
- Test hiện có `bundle_excludes_denylisted_files` và `bundle_stable_for_same_input` pass; probe private key extensionless ở CR-03 vẫn được bundle đưa vào.
- Migration `0016_agentflow_worktrees.sql` được đọc, nhưng không chạy migration trên DB vì các test cần `TEST_DATABASE_URL` bị bỏ qua.

### Lệnh xác minh

```text
cargo fmt --all -- --check
FMT_EXIT=0

cargo clippy -p af-protocol -p af-runtime -p svc-agentflow --all-targets -- -D warnings
CLIPPY_EXIT=0

cargo test -p af-protocol -p af-runtime -p svc-agentflow
af-protocol: 4 passed
af-runtime: 66 passed
svc-agentflow unit: 30 passed
svc-agentflow command_queue: 11 ignored (requires TEST_DATABASE_URL)
svc-agentflow router_wiring: 11 passed, 1 ignored
svc-agentflow tool_loop: 16 passed
TEST_EXIT=0
```

**Kết luận:** Các lệnh build/test mục tiêu đều pass, nhưng test hiện có bỏ sót các đường rò rỉ dữ liệu và escape đã tái hiện ở CR-01, CR-03, CR-04, cùng các lỗi runtime ở CR-05/CR-06. Không approve cho đến khi các finding Cao/TB được xử lý và có regression tests tương ứng.

## Tái kiểm tra sau sửa lỗi (2026-12-01)

Review độc lập commit `6f65152` phát hiện thêm ba bypass:

| Finding | Mức | Trạng thái sau sửa |
|---|---|---|
| `resolve_worktree` chỉ giới hạn canonical path trong jail root, nên `.wt/task/../../outside` thoát khỏi `.wt` nhưng vẫn nằm trong root. | Cao | Đã giới hạn kết quả trong `.wt` đầu tiên đã resolve; có regression test. |
| `node`, `npm`, `npx` có thể được allowlist để thực thi mã tùy ý mà không qua shell. | Cao | Các executable và Windows aliases bị từ chối kể cả khi được allowlist; có regression test. |
| `WorktreeRemove` nhận worktree bất kỳ trong jail thay vì chỉ worktree thuộc `repo/.wt`. | TB | Đã giới hạn thao tác xóa vào `.wt` của đúng repo; có regression test bảo đảm worktree ngoài phạm vi còn nguyên. |

### Xác minh sau sửa

```text
cargo fmt --all -- --check
PASS

cargo clippy -p af-protocol -p af-runtime -p svc-agentflow --all-targets -- -D warnings
PASS

cargo test -p af-protocol -p af-runtime -p svc-agentflow
af-protocol: 4 passed
af-runtime: 86 passed
svc-agentflow unit: 35 passed
svc-agentflow command_queue: 11 ignored (requires TEST_DATABASE_URL)
svc-agentflow router_wiring: 11 passed, 1 ignored (requires TEST_DATABASE_URL)
svc-agentflow tool_loop: 16 passed
TEST_EXIT=0
```

`cargo test` phát cảnh báo dependency `tokio-test` chưa được sử dụng trong `bin/af-runtime/Cargo.toml`; không có lỗi Clippy. MCP vẫn chạy one-shot và không tự restart; do đó không có restart loop cần áp dụng giới hạn 3 lần/10 phút. Nếu sản phẩm yêu cầu auto-restart, đó vẫn là yêu cầu riêng chưa được triển khai.

**Kết luận tái kiểm tra:** Các bypass mới nêu trên đã được sửa và regression tests pass. Verdict `REJECT` ở đầu báo cáo là verdict của đợt audit ban đầu; các yêu cầu chưa triển khai (đặc biệt auto-restart MCP nếu vẫn bắt buộc) cần được đánh giá riêng.
