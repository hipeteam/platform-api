---
name: verification-before-completion
description: Đảm bảo lỗi thực sự đã được sửa trước khi đánh dấu hoàn tất.
---

# Verification Before Completion (Backend)

Trước khi gọi công việc là xong, hãy xác minh thực sự đã sửa xong:

- [ ] Kiểm thử fail tái lập lỗi đã được viết
- [ ] Xem kiểm thử fail trước khi sửa
- [ ] Code tối thiểu đã được viết để pass kiểm thử
- [ ] Toàn bộ bộ kiểm thử pass: `python -m pytest -q tests`
- [ ] Không có hồi quy trong các kiểm thử liên quan
- [ ] Commit đã được thực hiện
- [ ] Lỗi đã được ghi lại (nếu liên quan)

Không bao giờ đánh dấu hoàn tất nếu bạn chỉ "hy vọng" nó đã sửa. Xác minh bằng bằng chứng chạy được.
