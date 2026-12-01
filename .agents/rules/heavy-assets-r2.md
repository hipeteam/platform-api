---
trigger: always_on
---

# Heavy Assets → Cloudflare R2 Convention (`platform-api`)

1. R2 Secret Key chỉ được lưu ở server (biến môi trường `R2_*`), không bao giờ rò rỉ
   lên frontend. Tất cả thao tác ghi/đổi/xóa asset trên R2 phải đi qua API
   `/api/admin/assets/*` bảo vệ bởi Admin middleware.
2. Endpoint `POST /api/admin/assets/upload` (hoặc Presigned PUT URL) cho phép upload
   mới hoặc **ghi đè** file theo key, kèm bước kiểm tra dung lượng < 8.5 GB trước khi
   cho phép upload; trả về mã lỗi cần xác nhận nếu vượt ngưỡng.
3. `DELETE /api/admin/assets` dùng để xóa file không còn dùng và giải phóng dung lượng R2.
4. `GET /api/admin/assets/stats` trả về tổng dung lượng, số lượng file, % so với hạn mức
   10 GB và trạng thái cảnh báo (> 8.5 GB).
5. Frontend `platform-web` tham chiếu asset thông qua `getAssetUrl(...)`; backend không
   hardcode secret R2 vào source code.
