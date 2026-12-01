---
name: superpowers
description: "Framework kỹ năng agent (obra/superpowers): brainstorming -> writing-plans -> TDD -> subagent-driven-development -> requesting-code-review -> finishing-a-development-branch. Tự động áp dụng làm quy trình mặc định cho mọi tính năng mới và thay đổi quan trọng."
---

# Superpowers — Agentic Skills Framework (Backend)

Nguồn: [obra/superpowers](https://github.com/obra/superpowers) — kết hợp với ECC (`verification-loop`, `build-error-resolver`, `continuous-learning`) và Ponytail (`anti-overengineering`).

## Quy trình mặc định bắt buộc (Auto-Triggered)

Ngay cả khi người dùng **không** gõ tên skill trong prompt, khi bắt đầu một tác vụ phi thường (tính năng mới, thay đổi hành vi, sửa bug phức tạp, restructure), mọi agent **không nhảy thẳng vào code**. Thay vào đó phải tuân theo:

1. **brainstorming** — Mở ra ý định thực sự trước khi xây dựng. Kiểm tra **Ponytail 7-Rung Ladder** (`anti-overengineering`), đặt câu hỏi làm rõ nếu yêu cầu mơ hồ, thiết kế phương án, và xác nhận thiết kế trước khi build (`HARD-GATE`).
2. **writing-plans** — Lập kế hoạch triển khai chi tiết, chia thành các bước nhỏ (file bị ảnh hưởng, schema/API contract, kiểm thử, lệnh xác minh). Với tính năng lớn, lưu tại `docs/superpowers/plans/YYYY-MM-DD-<tên-tính-năng>.md`.
3. **test-driven-development / systematic-debugging** — Viết kiểm thử trước (`RED`), chạy xem fail, viết code tối thiểu để pass (`GREEN`), sau đó refactor (`REFACTOR`). Khi sửa bug, tái lập lỗi bằng kiểm thử trước khi sửa (`build-error-resolver`).
4. **subagent-driven-development** — Khi thực hiện kế hoạch lớn, chia task cho subagent hoặc thực thi từng bước độc lập và kiểm tra chéo.
5. **requesting-code-review & verification-loop** — Chạy đủ 6 bước `verification-loop` (`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown`, + `git diff` security audit) trước khi commit/push hoặc báo cáo hoàn thành.
6. **finishing-a-development-branch & continuous-learning** — Ghi nhận bài học (`continuous-learning`) nếu phát hiện lỗi phức tạp, trình bày kết quả kiểm thử và các lựa chọn merge/PR.

## Khi sử dụng
- Tự động kích hoạt cho mọi tính năng mới, thay đổi hành vi, sửa bug phức tạp, thay đổi DB schema/API contract, hoặc restructure code.
- Cũng có thể gọi tường minh bất kỳ bước con nào bằng: *"Tôi muốn dùng kỹ năng superpowers:<tên-kỹ-năng>"*.

## Không sử dụng (Bỏ qua bước lập file Plan dài) khi
- Sửa lỗi chính tả (typo) 1 dòng, câu hỏi chỉ đọc hiểu code, hoặc spike thử nghiệm nhanh do người dùng yêu cầu rõ.

## Kết nối với dự án này (`platform-api`)
- Kiểm thử & CI parity: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown`.
- Migration: SQLx migrations trong `migrations/`.
- Pure Rust Cargo Workspace: `bin/platform-api/`, `crates/*` (`core-common`, `core-db`, `core-auth`, `svc-ai-hub`, `svc-agentflow`, `svc-love-lab`, `svc-versions`), và `games/*` (`bonkimals`, `anima-arena`, `slither-arena`, `pet-world`). Hợp đồng WebSocket/snapshot xuất qua `ts-rs` sang `../platform-web/`.

## Danh sách kỹ năng con trong thư mục `superpowers/`

| Kỹ năng | Mục đích |
|---------|----------|
| `using-superpowers` | Giới thiệu hệ thống kỹ năng, tự kích hoạt đầu phiên |
| `brainstorming` | Khám phá ý định và thiết kế trước khi xây dựng |
| `writing-plans` | Viết kế hoạch triển khai chi tiết |
| `test-driven-development` | Chu kỳ RED-GREEN-REFACTOR |
| `subagent-driven-development` | Thực hiện kế hoạch qua subagent riêng mỗi task |
| `requesting-code-review` | Review code theo đặc tả và chất lượng |
| `finishing-a-development-branch` | Kết thúc nhánh phát triển, merge/PR, dọn dẹp |
| `systematic-debugging` | Quy trình 4 giai đoạn tìm gốc nguyên nhân (`Reproduce -> Isolate -> Fix -> Verify`) |
| `verification-before-completion` | Đảm bảo lỗi thực sự đã được sửa bằng bằng chứng chạy thực tế |
