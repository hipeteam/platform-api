---
name: using-superpowers
description: Giới thiệu hệ thống kỹ năng Superpowers. Tự kích hoạt đầu phiên và trước khi bắt đầu tác vụ có cấu trúc.
---

# Using Superpowers

Superpowers là hệ thống kỹ năng agent composable. Mỗi kỹ năng là một đoạn hướng dẫn sharpen hành vi agent cho một giai đoạn trong vòng đời phát triển phần mềm.

## Các kỹ năng có sẵn (trong dự án này)

- `superpowers:brainstorming` — trước mọi công việc sáng tạo/tính năng mới
- `superpowers:writing-plans` — sau khi thiết kế được phê duyệt, viết kế hoạch triển khai
- `superpowers:test-driven-development` — trước khi viết code production cho tính năng/sửa lỗi
- `superpowers:subagent-driven-development` — thực hiện kế hoạch, mỗi task một subagent, review sau mỗi task
- `superpowers:requesting-code-review` — trước khi merge, sau tính năng lớn, khi bị kẹt
- `superpowers:finishing-a-development-branch` — khi hoàn tất, chạy kiểm thử, trình bày lựa chọn merge/PR/giữ nhánh
- `superpowers:systematic-debugging` — khi gặp lỗi, tìm gốc nguyên nhân theo 4 giai đoạn
- `superpowers:verification-before-completion` — đảm bảo lỗi thực sự đã được sửa

## Quy tắc cốt lõi

- **Không viết code trước khi thiết kế được phê duyệt** (trừ khi con người từ chối câu hỏi hoặc spike được chấp thuận).
- **Không viết production code trước kiểm thử fall** (TDD).
- **Mỗi task trong kế hoạch phải có kiểm thử riêng, chạy độc lập, có commit riêng.**
- **Review trước khi tiến hành**, không đợi đến cuối.

## Cách gọi

Nhắn: *"Tôi muốn dùng kỹ năng superpowers:<tên-kỹ-năng>"*. Agent sẽ tải skill tương ứng trước khi thực hiện.
