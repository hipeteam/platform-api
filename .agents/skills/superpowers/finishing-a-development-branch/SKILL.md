---
name: finishing-a-development-branch
description: Dùng khi triển khai hoàn tất, tất cả kiểm thử pass, và bạn cần quyết định cách tích hợp công việc.
---

# Finishing a Development Branch (Backend)

## Tổng quan

**Nguyên lý cốt lõi:** Xác minh kiểm thử → Phát hiện môi trường → Trình bày các lựa chọn → Thực hiện lựa chọn → Dọn dẹp.

**Khai báo khi bắt đầu:** "Tôi đang sử dụng kỹ năng superpowers:finishing-a-development-branch để hoàn tất công việc này."

## Bước 1: Xác minh kiểm thử

Chạy toàn bộ bộ kiểm thử của dự án (`python -m pytest -q tests`).

**Nếu kiểm thử fail**, hãy báo cáo các thất bại và dừng lại — menu đến sau khi bộ xanh:

```
Kiểm thử thất bại (<N> thất bại). Phải sửa trước khi hoàn tất:

[Hiển thị các thất bại]
```

**Nếu kiểm thử pass:** tiếp tục đến Bước 2.

## Bước 2: Phát hiện môi trường

```bash
GIT_DIR=$(cd "$(git rev-parse --git-dir)" 2>/dev/null && pwd -P)
GIT_COMMON=$(cd "$(git rev-parse --git-common-dir)" 2>/dev/null && pwd -P)
# Ghi lại ngay bây giờ, trong khi còn nằm trong workspace — Bước 5 thay đổi thư mục
# trước khi dọn dẹp (Bước 6) cần giá trị này
WORKTREE_PATH=$(git rev-parse --show-toplevel)
```

Điều này xác định menu nào hiển thị và cách dọn dẹp hoạt động:

| Trạng thái | Menu | Dọn dẹp |
|-----------|------|---------|
| `GIT_DIR == GIT_COMMON` (kho bình thường) | 3 tùy chọn chuẩn | Không cần dọn dẹp worktree |
| `GIT_DIR != GIT_COMMON`, nhánh được đặt tên | 3 tùy chọn chuẩn | Dựa trên nguồn gốc (xem Bước 6) |
| `GIT_DIR != GIT_COMMON`, detached HEAD | 2 tùy chọn giảm (không có merge) | Quản lý bên ngoài — để yên |

## Bước 3: Xác định nhánh cơ sở

Nhánh cơ sở là nhánh mà công việc này nhánh ra — thường được đặt tên trong kế hoạch, cuộc trò chuyện, hoặc nhánh上的 của nó. Nếu nó chưa được biết, hãy hỏi: "Nhánh này nhánh ra từ <sự đoán chính xác của bạn> — đúng không?" Xác nhận trước khi merge: merge vào nhánh cơ sở sai là tốn kém để hoàn tác.

## Bước 4: Trình bày các lựa chọn

**Kho bình thường và worktree nhánh đã đặt tên — trình bày chính xác 3 tùy chọn sau:**

```
Triển khai hoàn tất. Bạn muốn làm gì?

1. Merge ngược lại <nhánh-cơ-sở> cục bộ
2. Push và tạo Pull Request
3. Giữ nhánh như-is (tôi sẽ xử lý sau)

Tùy chọn nào?
```

**Detached HEAD — trình bày chính xác 2 tùy chọn sau:**

```
Triển khai hoàn tất. Bạn đang ở detached HEAD (vùng làm việc được quản lý bên ngoài).

1. Push như nhánh mới và tạo Pull Request
2. Giữ như-is (tôi sẽ xử lý sau)

Tùy chọn nào?
```

Trình bày menu chính xác như đã viết — ngắn gọn, với mọi tùy chọn đến từ danh sách trên. Việc hủy bỏ công việc chỉ xảy ra nếu người đồng nghiệp của bạn明确 yêu cầu (xem "Nếu người đồng nghiệp của bạn yêu cầu hủy bỏ công việc" dưới đây). Đợi câu trả lời của họ; quyết định tích hợp là của họ.

## Bước 5: Thực hiện lựa chọn

### Tùy chọn 1: Merge cục bộ

```bash
# Lấy root kho chính cho an toàn CWD
MAIN_ROOT=$(git -C "$(git rev-parse --git-common-dir)/.." rev-parse --show-toplevel)
cd "$MAIN_ROOT"

# Merge trước — xác minh thành công trước khi xóa bất cứ thứ gì
git checkout <nhánh-cơ-sở>
git pull
git merge <nhánh-tính-năng>

# Xác minh kiểm thử trên kết quả đã merge
python -m pytest -q tests
```

Nếu kiểm thử fail trên kết quả đã merge: dừng lại, để lại worktree và nhánh tại chỗ, và điều tra — chưa có gì được push, nên merge cục bộ này có thể phục hồi.

Khi kết quả đã merge xanh: dọn dẹp worktree (Bước 6), sau đó xóa nhánh:

```bash
git branch -d <nhánh-tính-năng>
```

### Tùy chọn 2: Push và tạo PR

```bash
git push -u origin <nhánh-tính-năng>
# Từ detached HEAD, đặt tên nhánh mới trên remote:
# git push origin HEAD:refs/heads/<nhánh-mới>
```

Rồi tạo pull/merge request đối với <nhánh-cơ-sở> bằng công cụ của forge — CLI của nó nếu có, hoặc URL tạo forge in ra khi bạn push — tuân theo mẫu và quy ước PR của kho nếu có, và báo URL cho người đồng nghiệp của bạn.

Giữ worktree — người đồng nghiệp của bạn lặp lại trên phản hồi PR ở đó.

### Tùy chọn 3: Giữ như-is

Báo cáo: "Giữ nhánh <tên>. Worktree được bảo tồn tại <đường dẫn>."

### Nếu người đồng nghiệp của bạn yêu cầu hủy bỏ công việc

Đường dẫn này chỉ tồn tại như một phản hồi đến yêu cầu rõ ràng để ném công việc đi. Xác nhận trước:

```
Điều này sẽ vĩnh viễn xóa:
- Nhánh <tên>
- Tất cả các commit: <danh-sach-commit>
- Worktree tại <đường dẫn>

Nhập 'discard' để xác nhận.
```

Đợi xác nhận chính xác đó. Khi nó đến:

```bash
MAIN_ROOT=$(git -C "$(git rev-parse --git-common-dir)/.." rev-parse --show-toplevel)
cd "$MAIN_ROOT"
```

Rồi dọn dẹp worktree (Bước 6) và force-delete nhánh:

```bash
git branch -D <nhánh-tính-năng>
```

## Bước 6: Dọn dẹp workspace

**Chạy cho Tùy chọn 1 và hủy bỏ đã xác nhận.** Tùy chọn 2 và 3 luôn bảo tồn worktree. Cả hai người gọi đã đã chuyển thư mục đến root kho chính — việc xóa worktree phải chạy từ bên ngoài worktree — và sử dụng các giá trị `GIT_DIR`/`GIT_COMMON`/`WORKTREE_PATH` được ghi lại trong Bước 2, trước khi thay đổi thư mục đó.

**Nếu `GIT_DIR == GIT_COMMON`:** Kho bình thường, không có worktree để dọn dẹp. Xong.

**Nếu `WORKTREE_PATH` nằm dưới `.worktrees/` hoặc `worktrees/:** Superpowers đã tạo worktree này — chúng ta sở hữu dọn dẹp:

```bash
git worktree remove "$WORKTREE_PATH"
git worktree prune  # Tự chữa lành: dọn dẹp mọi đăng ký lỗi thời
```

**Nếu xóa bị từ chối** (`chứa các tệp đã sửa hoặc chưa theo dõi`): worktree giữ các tệp không tồn tại ở đâu khác — các kế hoạch chưa commit, ghi chú, hoặc tệp scratch. Không bao giờ `--force` theo chủ ý của riêng bạn. Hãy cho người đồng nghiệp của bạn xem những gì đang bị đe dọa và hỏi:

```bash
git -C "$WORKTREE_PATH" status --porcelain -uall
```

```
Việc xóa worktree bị từ chối — những tệp sau chưa được commit:

<danh-sach-tep>

1. Commit chúng vào <nhánh> trước khi dọn dẹp
2. Di chuyển chúng vào <root kho chính>
3. Xóa chúng (không thể khôi phục)

Bạn chọn cái nào?
```

Thực hiện lựa chọn, sau đó xóa worktree.

**Nếu không:** Môi trường host sở hữu workspace này — để nó yên nguyên. Nếu nền tảng của bạn cung cấp một công cụ thoát workspace, hãy sử dụng nó.

## Tài liệu tham khảo nhanh

| Tùy chọn | Merge | Push | Giữ Worktree | Xóa Nhánh |
|---------|-------|------|--------------|-----------|
| 1. Merge cục bộ | có | - | - | có |
| 2. Tạo PR | - | có | có | - |
| 3. Giữ như-is | - | - | có | - |
| Hủy bỏ (yêu cầu rõ ràng chỉ) | - | - | - | có (force) |

## Các lý luận propia phổ biến

| Lời solution | Thực tế |
|--------------|---------|
| "Kiểm thử đã pass sớm hơn trong phiên này" | Chạy toàn bộ bộ trên cây bạn sắp tích hợp. Một chạy xanh chỉ chứng minh cây nó đã chạy. |
| "Họ rõ ràng muốn nó merge" | Quyết định tích hợp là của người đồng nghiệp của bạn. Trình bày menu và đợi. |
| "Họ dường như đã xong tính năng này — tôi sẽ đề xuất hủy bỏ nó" | Menu là hoàn chỉnh như đã viết. Hủy bỏ chỉ xảy ra khi người đồng nghiệp của bạn yêu cầu nó bằng các chữ thật. |
| "'Yeah, get rid of it' được tính là xác nhận" | Chỉ từ `discard` được nhập cho phép xóa. |
| "PR đã lên, nên worktree là rác bây giờ" | Phản hồi PR được sửa trong worktree đó. Nó ở đó cho đến khi công việc đi vào nhánh chính. |
| "Worktree khác này trông lỗi thời — tôi sẽ dọn dẹp nó cũng" | Chỉ dọn dẹp worktree dưới `.worktrees/` hoặc `worktrees/`. Tất cả mọi thứ khác thuộc về host. |
| "Xóa bị từ chối — `--force` chỉ là hoàn tất dọn dẹp" | Từ chối có nghĩa là các tệp chỉ tồn tại trong worktree đó. `--force` hủy chúng vĩnh viễn. Hãy cho người đồng nghiệp của bạn xem và hỏi. |
| "Kết quả đã merged thất bại có thể là flaky" | Một kết quả đã merged bị fail làm dừng mọi thứ. Nhánh và worktree vẫn ở nguyên place khi bạn điều tra. |
| "Nhánh cơ sở rõ ràng là main" | Xác nhận điểm nhánh ra hoặc hỏi. Merge vào nhánh cơ sở sai là tốn kém để hoàn tác. |
| "Push bị từ chối — force-push sẽ sửa nó" | Push bị từ chối có nghĩa là remote đã di chuyển. Điều tra; force-push chỉ khi người đồng nghiệp của bạn yêu cầu rõ ràng. |
