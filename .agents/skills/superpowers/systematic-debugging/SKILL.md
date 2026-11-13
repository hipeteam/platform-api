---
name: systematic-debugging
description: Quy trình 4 giai đoạn tìm gốc nguyên nhân khi gặp lỗi trong backend FastAPI.
---

# Systematic Debugging (Backend)

Khi gặp lỗi, đừng đoán. Hãy theo đuổi quy trình 4 giai đoạn để tìm gốc nguyên nhân.

## Giai đoạn 1: Sinh lại (Reproduce)

Viết một kiểm thử fail tái lập lỗi (theo `superpowers:test-driven-development`). Xem nó fail vì lý do dự kiến. Ghi lại các bước tái lập chính xác.

## Giai đoạn 2: Tách biệt (Isolate)

Thu hẹp phạm vi:
- Xác định endpoint, service, hoặc module gây lỗi.
- Thay thế các phụ thuộc bên ngoài bằng mock/stub để cô lập.
- Chạy kiểm thử đơn lẻ để xem lỗi có tồn tại độc lập không.

## Giai đoạn 3: Sửa (Fix)

Sửa code tối thiểu để kiểm thử pass. Đừng refactor code khác trong cùng commit.

## Giai đoạn 4: Xác minh (Verify)

- Chạy toàn bộ bộ kiểm thử: `python -m pytest -q tests`
- Xác nhận không có hồi quy
- Commit bản sửa

## Quy tắc

- Không bao giờ sửa lỗi mà không có kiểm thử fail tái lập trước.
- Không patch tạm thời mà không ghi chú.
- Sau khi sửa, chạy toàn bộ suite để kiểm tra hồi quy.
