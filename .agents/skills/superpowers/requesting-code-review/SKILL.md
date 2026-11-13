---
name: requesting-code-review
description: Dùng khi hoàn thành task, triển khai tính năng lớn, hoặc trước khi merge để xác minh công việc đáp ứng yêu cầu.
---

# Requesting Code Review (Backend)

Gửi một subagent reviewer để bắt các vấn đề trước khi chúng lan rộng. Reviewer nhận ngữ cảnh được thiết kế chính xác để đánh giá — không bao giờ là lịch sử phiên của bạn.

**Nguyên lý cốt lõi:** Review sớm, review thường xuyên.

## Khi yêu cầu review

**Bắt buộc:**
- Sau mỗi task trong subagent-driven development
- Sau khi hoàn thành tính năng lớn
- Trước khi merge vào nhánh chính

**Có giá trị nhưng tùy chọn:**
- Khi bị kẹt (góc nhìn mới)
- Trước khi refactor (kiểm tra cơ sở)
- Sau khi sửa lỗi phức tạp

## Cách yêu cầu

**1. Lấy các SHA git:**
```bash
BASE_SHA=$(git rev-parse HEAD~1)  # hoặc: git merge-base origin/main HEAD
HEAD_SHA=$(git rev-parse HEAD)
```

**2. Gửi code reviewer subagent:**

Gửi một subagent `general-purpose`, điền mẫu tại [code-reviewer.md](code-reviewer.md)

**Các chỗ trống:**
- `{MÔ TẢ}` — Tóm tắt ngắn những gì bạn đã xây dựng
- `{KE HOACH_HOAC_YEU_CAU}` — Điều nó nên làm
- `{BASE_SHA}` — Commit bắt đầu
- `{HEAD_SHA}` — Commit kết thúc

**3. Xử lý phản hồi:**
- Sửa các vấn đề Critical ngay lập tức
- Sửa các vấn đề Important trước khi tiếp tục
- Ghi chú các vấn đề Minor để sau
- Truyền nếu reviewer sai (với lý do kỹ thuật)

## Ví dụ

```
[Vừa hoàn thành Task 2: Thêm hàm xác thực]

Bạn: Hãy yêu cầu code review trước khi tiếp tục.

BASE_SHA=$(git log --oneline | grep "Task 1" | head -1 | cut -d' ' -f1)
HEAD_SHA=$(git rev-parse HEAD)

[Gửi code reviewer subagent]
  MÔ TẢ: Đã thêm verifyIndex() và repairIndex() với 4 loại vấn đề
  KE_HOACH_HOAC_YEU_CAU: Task 2 từ docs/superpowers/plans/ke-hoach-tri-en-khai.md
  BASE_SHA: a7981ec
  HEAD_SHA: 3df7661

[Subagent trả về]:
  Điểm mạnh: Kiến trúc sạch, kiểm thử thực
  Vấn đề:
    Important: Thiếu thanh tiến độ báo cáo
    Minor: Số kỳ diệu (100) cho khoảng thời gian báo cáo
  Đánh giá: Sẵn sàng tiếp tục

Bạn: [Sửa thanh tiến độ]
[Tiếp tục Task 3]
```

## Các lý luận propria phổ biến

| Lời solution | Thực tế |
|--------------|---------|
| "Tôi sẽ tự xem diff thay vì gửi một reviewer" | Bạn là điều khiển — xem diff inline đốt cháy ngữ cảnh cửa sổ bạn cần để tiếp tục lái công việc. Hãy gửi một reviewer subagent: diff và đánh giá sống trong ngữ cảnh của nó, và chỉ các phát hiện quay lại với bạn. |
| "Reviewer cần toàn bộ lịch sử phiên của tôi để hiểu thay đổi" | Handover cho nó ngữ cảnh được thiết kế chính xác, không bao giờ là lịch sử phiên của bạn. Điều đó giữ reviewer tập trung vào sản phẩm công việc, không phải quá trình suy nghĩ của bạn. |

## Cờ vàng

**Không bao giờ:**
- Bỏ qua review vì "nó đơn giản"
- Bỏ qua các vấn đề Critical
- Tiếp tục với các vấn đề Important chưa được sửa
- Tranh luận với phản hồi kỹ thuật chính xác

**Nếu reviewer sai:**
- Truyền lại với lý do kỹ thuật
- Thể hiện code/Kiểm thử chứng minh nó hoạt động
- Yêu cầu giải thích

Xem mẫu tại: [code-reviewer.md](code-reviewer.md)
