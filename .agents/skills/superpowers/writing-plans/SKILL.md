---
name: writing-plans
description: Dùng khi bạn có đặc tả hoặc yêu cầu cho một tác vụ nhiều bước, trước khi chạm vào code.
---

# Writing Plans (Backend)

Viết kế hoạch triển khai cho một kỹ sư chưa từng thấy kho mã nguồn này hoặc đặc tả này. Giả sử họ viết code đาษ ngữ trong ngôn ngữ của dự án khi họ biết chính xác giao diện và chính xác kiểm thử, và họ sẽ đưa ra một lựa chọn hợp lý bất cứ nơi nào kế hoạch để lại cái mở. Họ không thể biết những gì bạn đã quyết định: các tệp nào, các tên và chữ ký, các giá trị từ đặc tả, các kiểm thử chứng minh từng task. Hãy ghi lại những thứ đó. Đưa cho họ toàn bộ kế hoạch dưới dạng các task nhỏ. DRY. YAGNI. TDD. Commit thường xuyên.

**Khai báo khi bắt đầu:** "Tôi đang sử dụng kỹ năng superpowers:writing-plans để tạo kế hoạch triển khai."

**Ngữ cảnh:** Nếu làm việc trong một worktree cô lập, nó nên đã được tạo qua kỹ năng `superpowers:using-git-worktrees` tại thời điểm thực thi.

**Lưu kế hoạch vào:** `docs/superpowers/plans/YYYY-MM-DD-<tên-tính-năng>.md`
- (Sở thích về vị trí kế hoạch của người dùng ghi đè giá trị mặc định này)

## Kiểm tra phạm vi

Nếu đặc tả bao quát một số hệ thống phụ độc lập, nó nên đã được chia thành các đặc tả dự con trong quá trình brainstorming. Nếu nó không, hãy đề xuất chia ra thành các kế hoạch riêng biệt — một cho mỗi hệ thống phụ. Mỗi kế hoạch nên tạo ra phần mềm có thể hoạt động và kiểm thử được độc lập.

## Cấu trúc tệp

Trước khi định nghĩa các task, hãy vẽ ra các tệp sẽ được tạo hoặc sửa đổi và vai trò của mỗi tệp. Đây là nơi các quyết định phân rã được khóa.

- Thiết kế các đơn vị với ranh giới rõ ràng và giao diện được định nghĩa tốt. Mỗi tệp nên có một trách nhiệm rõ ràng.
- Bạn lý giải tốt nhất về code bạn có thể nắm trong ngữ cảnh cùng một lúc, và các sửa đổi của bạn tin cậy hơn khi các tệp tập trung. Ưu tiên các tệp nhỏ, tập trung hơn các tệp lớn làm quá nhiều việc.
- Các tệp thay đổi cùng nhau nên ở cùng nhau. Chia theo trách nhiệm, không theo lớp kỹ thuật.
- Trong kho mã nguồn hiện có, hãy tuân theo các mẫu đã thiết lập. Nếu kho mã nguồn sử dụng các tệp lớn, đừng tái cấu trúc một bên — nhưng nếu một tệp bạn đang sửa đã trở nên khó quản lý, việc bao gồm một phân tách trong kế hoạch là hợp lý.

Cấu trúc này báo cho phân rã nhiệm vụ. Mỗi task nên tạo ra các thay đổi tự hoạt động có ý nghĩa độc lập.

## Quy mô task hợp lý

Một task là đơn vị nhỏ nhất mang theo chu kỳ kiểm thử của riêng nó và đáng giá cho một reviewer mới đánh giá. Khi vẽ ranh giới task: gộp bước thiết lập, cấu hình, cấu tạo và tài liệu bước vào task có sản phẩm cần chúng; chia ra chỉ nơi một reviewer có thể ý nghĩa từ chối một task trong khi phê duyệt hàng xóm. Mỗi task kết thúc bằng một sản phẩm có thể kiểm thử độc lập.

## Độ chi tiết bước

**Mỗi bước là một hành động với một kết quả có thể kiểm tra:**
- "Viết kiểm thử fail" — bước
- "Chạy nó để xem fail" — bước
- "Triển khai code tối thiểu để làm test pass" — bước
- "Chạy các kiểm thử và đảm bảo chúng pass" — bước
- "Commit" — bước

## Header tài liệu kế hoạch

**Mọi kế hoạch PHẢI bắt đầu bằng header này:**

```markdown
# [Tên tính năng] Kế hoạch Triển khai

> **Dành cho nhân viên agent:** KỸ NĂNG CON BẮT BUỘC: Sử dụng superpowers:subagent-driven-development (khuyên dùng) hoặc superpowers:executing-plans để triển khai kế hoạch task-by-task. Các bước sử dụng cú pháp checkbox (`- [ ]`) cho theo dõi.

**Mục tiêu:** [Một câu mô tả điều này xây dựng gì]

**Kiến trúc:** [2–3 câu về phương pháp tiếp cận]

**Công nghệ:** [Các công nghệ/thư viện chính]

**Đặc tả:** [đường dẫn đến tài liệu thiết kế mà kế hoạch này triển khai — kế hoạch tranh từ đặc tả, vì vậy đặc tả đi kèm với nó; người thực thi đọc cả hai]

## Ràng buộc Toàn Cầu

[Các yêu cầu toàn dự án của đặc tả — sàn phiên bản, giới hạn phụ thuộc, quy tắc đặt tên và sao chép, yêu cầu nền tảng — mỗi dòng một, với các giá trị chính xác sao chép từ đặc tả. Tất cả yêu cầu của từng task ngầm bao quát phần này.]

## Tập trung Review

[Năm lớp đầu vào hoặc chế độ thất bại mà đặc ngĩa ngụ ý nhưng kiểm thử của nhiệm vụ nào đó không tập trung vào nó, có khả năng nhất sẽ gây ngâu cho người sử dụng phần mềm này — mỗi dòng một, đặt tên đầu vào hoặc điều kiện và hành vi một người ngay lành sẽ mong đợi, có khả năng nhất đầu tiên. Đặc tả là tài liệu tầm nhìn: nó nói phần mềm phải làm gì, không phải mọi thứ nó sẽ gặp, và sự im lặng của nó về một đầu vào không phải là quyền cho đầu vào đó phá vỡ chương trình. Viết danh sách ở đây, một lần, với đặc tả trước mặt bạn. Sau đó, đối với mỗi dòng, hãy thêm kiểm thử ghim nó vào nhiệm vụ sở hữu mã, theo phong cách bước của riêng nhiệm vụ đó.]

---
```

## Cấu trúc Task

````markdown
### Task N: [Tên Thành Phần]

**Tệp:**
- Tạo: `đường-dẫn/tới/tệp.py`
- Sửa: `đường-dẫn/tới/tệp-hiện-tại.py:123-145`
- Kiểm thử: `tests/đường-dẫn/tới/test.py`

**Giao diện:**
- Nhận dụng: [cái task này dùng từ các task trước — các chữ ký chính xác]
- Sản xuất: [cái các task sau dựa vào — tên hàm chính xác, kiểu tham số và kiểu trả về. Người thực thi một task chỉ thấy task của họ; khối này là cách họ học các tên và kiểu mà các nhiệm vụ láng giềng sử dụng.]

- [ ] **Bước 1: Viết kiểm thử fail**

```python
def test_buoc_cu_the():
    ket_qua = ham(input)
    assert ket_qua == du_kien
```

- [ ] **Bước 2: Chạy kiểm thử để xác nhận fail**

Chạy: `python -m pytest tests/duong-dan/test.py::ten_ham -v`
Kết quả mong đợi: FAIL với "ham không được định nghĩa"

- [ ] **Bước 3: Triển khai `ham(input: KieuDauVao) -> KieuTraVe` trong `duong-dan/tới/tệp.py`**

Một dòng về phương pháp tiếp cận khi chữ ký và kiểm thử để lại một lựa chọn (thư viện gọi, cấu trúc dữ liệu); một khối code chỉ cho một thuật toán họ không xác định.

- [ ] **Bước 4: Chạy kiểm thử để xác nhận pass**

Chạy: `python -m pytest tests/duong-dan/test.py::ten_ham -v`
Kết quả mong đợi: PASS

- [ ] **Bước 5: Commit**

```bash
git add tests/duong-dan/test.py duong-dan/t/tệp.py
git commit -m "feat: thêm tính năng cụ thể"
```
````

## Một bước chứa gì

Một bước được hoàn thành khi người thực thi có thể viết một thứ duy nhất hợp lý từ nó. Đó là yêu cầu duy nhất: không mơ hồ, không hoàn chỉnh. Mỗi loại bước mang theo những gì làm nó rõ ràng và không có gì hơn:

- **Bước kiểm thử:** tên kiểm thử và các khẳng định của nó, dưới dạng code, với các giá trị chính xác từ đặc tả trong chúng.
- **Bước code:** chữ ký chính xác (tên, tham số, kiểu trả về), tệp nó nằm, và các giá trị cụ thể đặc tả ghim. Người thực thi viết phần thân. Một phần thân chỉ xuất hiện cho một thuật toán chữ ký và kiểm thử không xác định, hoặc sao chép chính xác đặc tả quy định.
- **Bước xác minh:** lệnh chạy và đầu ra có nghĩa là đã pass.
- **Tham chiếu đến một nhiệm vụ khác:** khối Giao diện của nhiệm vụ đó nói cái nào để dùng; kế hoạch không lặp lại code của nhiệm vụ đó.

Một kế hoạch là tập hợp các quyết định người thực thi không thể tự ra. Một kế hoạch dài hơn code nó mô tả đã viết code thay vì kế hoạch. Các dòng không quyết định gì ("TBD", "xử lý trường hợp biên", "thêm xác thực thích hợp", "viết kiểm thử cho trên", một kiểu hoặc hàm không có nhiệm vụ nào định nghĩa) là sự thất bại ngược, và auto-review bắt cả hai.

Nếu bạn phát hiện vấn đề, hãy sửa trực tiếp. Không cần tự review lại — chỉ sửa và tiếp tục. Nếu bạn tìm thấy một yêu cầu đặc tả không có nhiệm vụ, hãy thêm nhiệm vụ.

## Giao nhận thực thi

Sau khi lưu và tự review kế hoạch, hãy liên kết nó cho người đồng nghiệp của bạn để đọc. Nếu họ đã cung cấp rõ ràng một phương pháp thực thi, hãy yêu cầu họ xem xét kế hoạch và xác nhận nó nắm bắt những gì họ muốn; chờ xem xét đó trước khi triển khai, sau đó sử dụng phương pháp đã bảo tồn. Nếu không, hãy yêu cầu họ xem xét kế hoạch và chọn phương pháp thực thi trước khi triển khai.

**Khi chưa có phương pháp thực thi nào được cung cấp:**

**"Kế hoạch hoàn tất và lưu tại `docs/superpowers/plans/<tên-tệp>.md`. Vui lòng xem xét kế hoạch. Phương pháp thực thi nào bạn thích?**

- **Subagent-driven** — Một subagent mới triển khai từng task và một reviewer mới kiểm tra trước khi task tiếp theo bắt đầu, sau đó một review toàn branch ở cuối. Chi tiết nhất; chi phí một ngữ cảnh mới cho mỗi task và cho mỗi review.
- **Native** — Tôi triển khai mọi task tôi stesso trong phiên này, theo cách phiên này chạy công việc, sau đó một reviewer mới trên model khả năng cao nhất kiểm tra toàn branch. Rẻ nhất và nhanh nhất; không có đánh giá độc lập cho đến cuối. Chạy tốt với một model phiên giữa, vì kế hoạch mang thiết kế.

**Với kế hoạch này tôi khuyên dùng <một trong hai>, vì <một câu từ kế hoạch: mức độ các task phụ thuộc vào giao diện của nhau, số lượng chúng, chi phí của một lỗi khi shipped>. Kế hoạch có nắm bắt những gì bạn muốn không, và phương pháp nào chúng ta nên dùng?"**

**Khi một phương pháp thực thi đã được cung cấp:**

**"Kế hoạch hoàn tất và lưu tại `docs/superpowers/plans/<tên-tệp>.md`. Vui lòng xem xét kế hoạch. Nó có nắm bắt những gì bạn muốn không?"**

**Nếu chọn Subagent-driven:**
- **KỸ NĂNG CON BẮT BUỘC:** Sử dụng superpowers:subagent-driven-development

**Nếu chọn Native:**
- **KỸ NĂNG CON BẮT BUỘC:** Sử dụng superpowers:executing-plans
