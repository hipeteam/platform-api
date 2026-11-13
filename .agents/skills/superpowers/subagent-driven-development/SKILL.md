---
name: subagent-driven-development
description: Dùng khi thực hiện kế hoạch triển khai với các task độc lập trong phiên hiện tại.
---

# Subagent-Driven Development (Backend)

Thực hiện kế hoạch bằng cách gửi một subagent triển khai mới cho mỗi task, một task review (tuân thủ đặc tả + chất lượng code) sau mỗi, và một review toàn branch ở cuối.

**Tại sao subagent:** Bạn giao các task cho các agent chuyên biệt với ngữ cảnh cô lập. Bằng cách thiết kế chính xác các hướng dẫn và ngữ cảnh của chúng, bạn đảm bảo chúng tập trung và thành công. Chúng không nên thừa nhận ngữ cảnh hoặc lịch sử của phiên của bạn — bạn tạo chính xác những gì chúng cần. Điều này cũng bảo tồn ngữ cảnh của bạn cho công tác phối hợp.

**Nguyên lý cốt lõi:** Subagent mới mỗi task + task review (đặc tả + chất lượng) + review toàn branch cuối cùng = chất lượng cao, lặp lại nhanh

**Narration:** giữa các cuộc gọi công cụ, kể lại nhiều nhất một dòng ngắn — sổ quỹết và kết quả công cụ mang bản ghi.

**Thực thi liên tục:** Đừng tạm dừng để hỏi thăm người đồng nghiệp giữa các task. Thực thi tất cả các task từ kế hoạch mà không dừng lại. Chỉ các lý do sau dừng bạn, hoặc tất cả các task hoàn tất. "Tôi nên tiếp tục không?" và các bản tóm tắt tiến độ lãng phí thời gian của họ — họ đã yêu cầu bạn thực thi kế hoạch, nên hãy thực thi nó.

**Quyết định, không stall.** Một kế hoạch đang chạy không đợi con người. Mâu thuẫn, sự mơ hồ, lỗi kế hoạch, một hạn mức bạn sẽ vượt qua — hãy quyết định chúng. Đặc tả là thẩm quyền ràng buộc, kế hoạch là lập luận của nó, và sự phán đoán của bạn giải quyết cái nào cả hai đều không trả lời. Ghi lại mọi quyết định trong sổ quỹết dưới dạng `Quyết định: <bạn đã quyết định gì> — <tại sao> — <cái gì mà nó tốn nếu sai>`, và tiếp tục. Một quyết định sai tốn việc làm lại mà người đồng nghiệp của bạn có thể thấy và hoàn tác; một phiên đỗ trên một câu hỏi tốn cả ngày của họ và không mua được gì.

Bốn thứ làm bạn dừng, và chỉ những thứ này: một thao tác không thể đảo ngược hoặc phá hủy; một hành động nhạy cảm bảo mật; một ảnh bên ngoài worktree mà chuẩn mực nói bạn hỏi trước (một merge, một push đến nhánh chung, một publish); và một kế hoạch quá hỏng đến vậy mọi con đường tiến tới đều là một đắn đo. Đối với những thứ đó, dừng và hỏi.

## Khi sử dụng

```dot
digraph when_to_use {
    "Có kế hoạch triển khai?" [shape=diamond];
    "Các task chủ yếu độc lập?" [shape=diamond];
    "Người đồng nghiệp chọn inline, hoặc không có công cụ subagent?" [shape=diamond];
    "subagent-driven-development" [shape=box];
    "executing-plans" [shape=box];
    "Thực thi thủ công hoặc brainstorm trước" [shape=box];

    "Có kế hoạch triển khai?" -> "Các task chủ yếu độc lập?" [label="có"];
    "Có kế hoạch triển khai?" -> "Thực thi thủ công hoặc brainstorm trước" [label="không"];
    "Các task chủ yếu độc lập?" -> "Người đồng nghiệp chọn inline, hoặc không có công cụ subagent?" [label="có"];
    "Các task chủ yếu độc lập?" -> "Thực thi thủ công hoặc brainstorm trước" [label="không - gắn kết chặt"];
    "Người đồng nghiệp chọn inline, hoặc không có công cụ subagent?" -> "executing-plans" [label="có"];
    "Người đồng nghiệp chọn inline, hoặc không có công cụ subagent?" -> "subagent-driven-development" [label="không"];
}
```

**So với Executing Plans (inline):**
- Subagent mới mỗi task (không có ô nhiễm ngữ cảnh) thay vì một ngữ cảnh làm mọi task
- Review sau mỗi task (tuân thủ đặc tả + chất lượng code) thay vì chỉ ở cuối
- Chi phí một ngữ cảnh mới mỗi task và mỗi review; inline chi phí một ngữ cảnh cộng với một reviewer cuối cùng
- Cả hai đều chạy trong phiên này, chia sẻ cùng một vùng làm việc kế hoạch và sổ quỹết, và không bao giờ tạm dừng giữa các task

## Quy trình

```dot
digraph process {
    rankdir=TB;
    "Cài đặt: worktree, kiểm tra sổ quỹết, đọc kế hoạch, review trước khi bay" [shape=box];
    "Gửi subagent triển khai (./implementer-prompt.md)" [shape=box];
    "Subagent triển khai hỏi?" [shape=diamond];
    "Trả lời câu hỏi, cung cấp ngữ cảnh bổ sung" [shape=box];
    "Subagent triển khai, kiểm thử, commit, tự review" [shape=box];
    "Tạo gói review, gửi reviewer nhiệm vụ (./task-reviewer-prompt.md)" [shape=box];
    "Đặc tả ✅ và chất lượng đã được phê duyệt?" [shape=diamond];
    "Vòng lặp sửa: đọc references/fix-loop.md trước mỗi vòng" [shape=box];
    "Thêm hoàn tất vào sổ quỹết, đánh dấu todo hoàn tất" [shape=box];
    "Còn task không?" [shape=diamond];
    "Review và hoàn tất cuối cùng: đọc references/final-review.md" [shape=box];
    "Review cuối cùng sạch: xóa vùng làm việc của kế hoạch này" [shape=box];
    "Sử dụng superpowers:finishing-a-development-branch" [shape=box style=filled fillcolor=lightgreen];

    "Cài đặt: worktree, kiểm tra sổ quỹết, đọc kế hoạch, review trước khi bay" -> "Gửi subagent triển khai (./implementer-prompt.md)";
    "Gửi subagent triển khai (./implementer-prompt.md)" -> "Subagent triển khai hỏi?";
    "Subagent triển khai hỏi?" -> "Trả lời câu hỏi, cung cấp ngữ cảnh bổ sung" [label="có"];
    "Trả lời câu hỏi, cung cấp ngữ cảnh bổ sung" -> "Subagent triển khai, kiểm thử, commit, tự review";
    "Subagent triển khai hỏi?" -> "Subagent triển khai, kiểm thử, commit, tự review" [label="không"];
    "Subagent triển khai, kiểm thử, commit, tự review" -> "Tạo gói review, gửi reviewer nhiệm vụ (./task-reviewer-prompt.md)";
    "Tạo gói review, gửi reviewer nhiệm vụ (./task-reviewer-prompt.md)" -> "Đặc tả ✅ và chất lượng đã được phê duyệt?";
    "Đặc tả ✅ và chất lượng đã được phê duyệt?" -> "Thêm hoàn tất vào sổ quỹết, đánh dấu todo hoàn tất" [label="có"];
    "Đặc tả ✅ và chất lượng đã được phê duyệt?" -> "Vòng lặp sửa: đọc references/fix-loop.md trước mỗi vòng" [label="không"];
    "Vòng lặp sửa: đọc references/fix-loop.md trước mỗi vòng" -> "Thêm hoàn tất vào sổ quỹết, đánh dấu todo hoàn tất" [label="đã xử lý, hoặc dừng tại hạn mức"];
    "Thêm hoàn tất vào sổ quỹết, đánh dấu todo hoàn tất" -> "Còn task không?";
    "Còn task không?" -> "Gửi subagent triển khai (./implementer-prompt.md)" [label="có"];
    "Còn task không?" -> "Review và hoàn tất cuối cùng: đọc references/final-review.md" [label="không"];
    "Review và hoàn tất cuối cùng: đọc references/final-review.md" -> "Review cuối cùng sạch: xóa vùng làm việc của kế hoạch này";
    "Review cuối cùng sạch: xóa vùng làm việc của kế hoạch này" -> "Sử dụng superpowers:finishing-a-development-branch";
}
```

## Cài đặt

Đảm bảo công việc diễn ra trong một workspace cô lập: sử dụng superpowers:using-git-worktrees để tạo một cái hoặc xác minh cái đang có. Không bao giờ bắt đầu triển khai trên nhánh main/master nếu không có sự đồng ý rõ ràng của người đồng nghiệp của bạn.

Ký nhớ cuộc trò chuyện không tồn tại sau khi nén lại. Trong các phiên thực tế, các điều khiển đã mất vị trí của họ đã gửi lại toàn bộ dãy task đã hoàn tất — thất bại tốn kém nhất được quan sát. Theo dõi tiến độ trong một tệp sổ quỹết, không chỉ trong todo.

- Mỗi kế hoạch sở hữu một workspace: khi bắt đầu kỹ năng, hãy chạy script `bash scripts/sdd-workspace PLAN_FILE` bằng đường dẫn tuyệt đối, từ cây làm việc bạn đang thực thi — nó in ra thư mục git-ignored của kế hoạch (dưới `<repo-root>/.superpowers/sdd/`), nơi chứa mọi-CHỨA-KHU-VỰC-CỦA-KẾ-HOẠCH-NÀY: sổ quỹết, bản tóm tắt, báo cáo, gói review. Thư mục của kế hoạch khác không bao giờ là của bạn để đọc hoặc ghi.
- Kiểm tra sổ quỹết của kế hoạch này tại `<workspace>/progress.md`. Nếu một cái tồn tại, hãy đọc [references/resuming.md](references/resuming.md) trước khi làm gì khác: nó nói sổ quỹết của ai là và nơi tiếp tục.
- Tạo sổ quỹết với bản nhận dạng của nó là dòng đầu tiên: `# SDD sổ quỹết — kế hoạch: <đường dẫn tệp kế hoạch>`.
- Sổ quỹết là bản đồ phục hồi của bạn: các commit nó đặt tên tồn tại trong git ngay cả khi ngữ cảnh của bạn không còn nhớ tạo chúng. Sau khi nén lại, hãy tin sổ quỹết và `git log` hơn là ký nhớ của riêng bạn.
- `git clean -fdx` sẽ phá hủy workspace (nó là scratch bị git-ignored); nếu điều đó xảy ra, hãy phục hồi từ `git log`.

Đọc kế hoạch một lần, lưu ý ngữ cảnh và Ràng buộc Toàn Cầu của nó, và tạo một todo cho mỗi task. Nếu kế hoạch đặt tên một Spez, hãy đọc nó cũng: đặc tả là thẩm quyền kế hoạch tranh từ, và mâu thuẫn bên trong kế hoạch giải quyết đối nghịch với nó. Một kế hoạch không có spec có thể truy cập được sẽ ghi một chú thích sổ quỹết nói như vậy — các phán trọng không có spec là tạm thời.

Trước khi gửi Task 1, hãy đọc [references/preflight.md](references/preflight.md) và chạy quét xung đột nó mô tả. Bảng và phán trọng của nó đi vào sổ quỹết.

## Chọn model

Sử dụng model ít mạnh nhất có thể xử lý mỗi vai trò để tiết kiệm chi phí và tăng tốc độ.

**Nhiệm vụ triển khai cơ học** (hàm tách biệt, spec rõ ràng, 1–2 tệp): sử dụng model nhanh, rẻ. Hầu hết các nhiệm vụ triển khai là cơ học khi kế hoạch được chỉ định tốt.

**Nhiệm vụ tích hợp và phán quyết** (đa tệp phối hợp, khớp mẫu, gỡ lỗi): sử dụng model tiêu chuẩn.

**Nhiệm vụ kiến trúc và thiết kế:** sử dụng model khả năng cao nhất có sẵn. Review toàn branch cuối cùng là một trong những nhiệm vụ này — hãy gửi nó trên model khả năng cao nhất có sẵn, không phải model mặc định của phiên.

**Nhiệm vụ review:** chọn model với cùng sự phán đoán, quy mô theo kích thước, độ phức tạp và rủi ro của diff. Một diff nhỏ cơ học không cần model khả năng nhất; một thay đổi đồng bộ tinh tế thì cần. Các review lại trong phạm vi nhỏ của các diff sửa nhỏ lấy cấp trung bình–rẻ.

**Đột phá vòng lặp sửa (vòng 4–5):** sử dụng model ít nhất một cấp trên đối với implementer đã bị kẹt.

**Luôn chỉ định model rõ ràng khi gửi một subagent.** Một model bị bỏ sót sẽ kế thừa model của phiên của bạn — thường là model khả năng nhất và đắt nhất — điều này thầm battant phần này.

**Số vòng lặp đánh bại giá token.** Thời gian thực và chi phí ngữ cảnh quy mô theo số vòng lặp một subagent lấy, và các model rẻ nhất thường mất 2–3 lần số vòng lặp trên công việc nhiều bước — tốn kém hơn tổng thể. Sử dụng model cấp trung như sàn cho reviewer và cho implementers làm việc từ mô tả văn bản. Khi văn bản kế hoạch của nhiệm vụ chứa toàn bộ code cần viết, việc triển khai là transcribing cộng với kiểm thử: sử dụng cấp rẻ nhất cho implementer đó. Sửa lỗi đơn tệp cơ học cũng lấy cấp rẻ nhất.

**Tín hiệu độ phức tạp nhiệm vụ (nhiệm vụ triển khai):**
- Chạm 1–2 tệp với spec hoàn chỉnh → model rẻ
- Chạm nhiều tệp với mối quan tâm tích hợp → model tiêu chuẩn
- Yêu cầu phán quyết thiết kế hoặc hiểu biết rộng về kho mã nguồn → model khả năng nhất

## Vòng lặp nhiệm vụ

**Công việc cùng hình dạng nhỏ:** khi kế hoạch liệt kê một số chỉnh sửa cùng hình dạng qua các tệp, hãy đọc [references/batching.md](references/batching.md) trước khi gửi chúng.

Mọi thứ bạn dán vào lời nhắc gửi — và mọi thứ một subagent in lại — vẫn ở lại trong ngữ cảnh của bạn cho phần còn lại của phiên và được đọc lại trên mỗi lượt sau đó. Hãy chuyển các artifact dưới dạng tệp.

**Chờ đợi các subagent gửi:** không bao giờ tra cứu giao diện chờ đợi với thời gian chờ ngắn, và không bao giờ ngồi ở một chờ đợi vô thời hạn yên tĩnh. Khi bạn có công việc cục bộ — cập nhật sổ quỹết, đóng gói review tiếp theo, đọc báo cáo — hãy tiếp tục làm; kết quả con sẽ đến theo ý riêng. Khi bạn thực sự rảnh, hãy chờ đợi trong các khoảng thời gian có giới hạn (năm đến mười phút, nơi nền tảng cho phép), và giữa các khoảng hãy đăng một dòng trạng thái và đối chiếu các cuộc sống con của bạn: liệt kê chúng, và truy vết bất kỳ cái nào đã hoàn thành mà không báo cáo. Một khoảng thời gian có giới hạn giữ hầu hết hiệu quả của một chờ đợi dài trong khi đảm bảo một con bị kẹt hoặc bị mất được chú ý trong vài phút, không phải ở cuối phiên.

### 1. Gửi implementer

Ghi lại BASE (`git rev-parse HEAD`) trước khi gửi — gói review và các diff vòng sửa cần nó.

- **Brief nhiệm vụ:** trước khi gửi một implementer, hãy chạy script `bash scripts/task-brief PLAN_FILE N` bằng đường dẫn tuyệt đối, từ cây làm việc bạn đang thực thi — nó trích xuất toàn bộ văn bản nhiệm vụ sang một tệp duy nhất và in ra đường dẫn. Hãy soạn thảo lời nhắc gửi để brief ở nơi duy nhất là nguồn yêu cầu. Lời nhắc gửi của bạn nên chứa: (1) một dòng về nơi nhiệm vụ này phù hợp trong dự án; (2) đường dẫn brief, được đưa vào là "đọc thứ này trước — đây là yêu cầu của bạn, với các giá trị chính xác cần dùng theo đúng nghĩa"; (3) giao diện và quyết định từ các nhiệm vụ trước mà brief không thể biết; (4) sự giải quyết của bạn đối với bất kỳ sự mơ hồ nào bạn thấy trong brief; (5) đường dẫn tệp báo cáo và hợp đồng báo cáo. Các giá trị chính xác (số, chuỗi kỳ diệu, chữ ký, trường hợp kiểm thử) chỉ xuất hiện trong brief. Không bao giờ để một subagent đọc toàn bộ tệp kế hoạch.
- **Tệp báo cáo:** đặt tên tệp báo cáo của implementer theo brief (brief `…/task-N-brief.md` → báo cáo `…/task-N-report.md`) và hãy đặt nó trong lời nhắc gửi. Implementer viết toàn bộ báo cáo ở đó và chỉ trả về trạng thái, các commit, một bản tóm tắt kiểm thử một dòng, và các mối quan ngại.
- Một lời nhắc gửi mô tả một nhiệm vụ, không phải lịch sử phiên của bạn. Không bao giờ dán các bản tóm l목을 tích lũy ("trạng thái sau các tác vụ 1-3") vào các lời nhắc gửi sau — một lời nhắc gửi phiên thực tế đã vào 42k ký tự trong đó 99% là lịch sử đã qua. Một subagent mới cần nhiệm vụ của nó, các giao diện nó chạm đến, và các ràng buộc toàn cầu. Không có gì khác.
- Lời nhắc gửi mang theo hợp đồng không có subagents (nó nằm trong mẫu implementer): implementer không bao giờ gửi subagent — không helper, và không bao giờ là một reviewer. Review đến từ bạn, sau khi báo cáo. Trong các phiên thực tế, mọi reviewer mà một nhân viên tạo ra đã lặp lại review nhiệm vụ mà điều khiển gửi — một ghế review bổ sung hoàn toàn mỗi nhiệm vụ.
- Nếu một nhiệm vụ trước đã để lại một phát hiện trong khu vực nhiệm vụ này chạm đến, hãy mang một con trỏ đến mục nhập sổ quỹết đó trong lời nhắc gửi.
- Ghi lại nhận dạng agent của implementer từ kết quả gửi — vòng sửa 1–3 tiếp tục agent này.
- Không bao giờ gửi nhiều triển khai subagent song nhiên (xung đột).

Mẫu: [implementer-prompt.md](implementer-prompt.md)

### 2. Xử lý báo cáo

Implementer subagent báo cáo một trong bốn trạng thái. Xử lý từng cái một cách thích hợp:

**DONE:** Tạo gói review (`bash scripts/review-package PLAN_FILE BASE HEAD` bằng đường dẫn tuyệt đối, từ cây làm việc bạn đang thực thi — nó in ra đường dẫn duy nhất mà nó đã viết; BASE là commit bạn đã ghi lại trước khi gửi implementer — không bao giờ là `HEAD~1`, điều này thầm loại tất cả trừ commit cuối cùng của một tác vụ nhiều commit), sau đó gửi reviewer nhiệm vụ với đường dẫn được in ra.

**Bất kỳ trạng thái nào khác** (DONE_WITH_CONCERNS, NEEDS_CONTEXT, BLOCKED): hãy đọc [references/handling-reports.md](references/handling-reports.md) và tuân theo nó, mỗi khi bạn nhận được một.

Nếu implementer hỏi câu hỏi — trước khi bắt đầu hoặc giữa nhiệm vụ — hãy trả lời rõ ràng và hoàn toàn, cung cấp ngữ cảnh bổ sung nếu cần, và không thúc đẩy nó vào triển khai.

### 3. Review nhiệm vụ

Review mỗi nhiệm vụ là các cổng đánh giá theo phạm vi nhiệm vụ. Review rộng rãi xảy ra một lần, ở cuối review toàn branch. Không bao giờ bỏ qua review nhiệm vụ, và không bao giờ chấp nhận báo cáo thiếu cả hai phán xét — tuân thủ đặc tả và chất lượng nhiệm vụ đều bắt buộc. Tự review của implementer không thay thế review nhiệm vụ; cả hai đều cần thiết.

- Handover cho reviewer diff của nó dưới dạng tệp: hãy chạy script `bash scripts/review-package PLAN_FILE BASE HEAD` bằng đường dẫn tuyệt đối, từ cây làm việc bạn đang thực thi, và hãy truyền cho reviewer đường dẫn tệp mà nó in ra (hoặc, không có bash: `git log --oneline`, `git diff --stat`, và `git diff -U10` cho phạm vi, chuyển hướng đến một tệp duy nhất đặt tên). Đầu ra không bao giờ đi vào ngữ cảnh của chính bạn, và reviewer thấy danh sách commit, bản tóm tắt stat, và diff đầy đủ với ngữ cảnh trong một cuộc gọi Read duy nhất. Sử dụng BASE bạn đã ghi lại trước khi gửi implementer — không bao giờ là `HEAD~1`, điều này thầm cắt ngắn nhiều tác vụ commit. Không bao giờ gửi reviewer nhiệm vụ mà không có tệp diff.
- **Các đầu vào của reviewer:** reviewer nhiệm vụ nhận ba đường dẫn — cùng tệp brief, cùng tệp báo cáo, và cùng gói review — cộng với các ràng buộc toàn cầu ràng buộc nhiệm vụ.
- Khối ràng buộc toàn cầu bạn chuyển cho reviewer là kính chú ý của nó. Hãy sao chép các yêu cầu ràng buộc trực tiếp từ phần Ràng buộc Toàn Cầu của kế hoạch hoặc từ spec: các giá trị chính xác, các định dạng chính xác, và các mối quan hệ đã nêu giữa các thành phần ("cùng bố trí như X", "khớp với Y"). Mẫu reviewer đã mang theo các quy tắc quy trình (YAGNI, vệ sinh kiểm thử, phương pháp review) — khối ràng buộc là cho những gì đặc tả CỦA DỰ ÁN NÀY đòi hỏi.
- Không thêm các chỉ thị mở đầu như "kiểm tra tất cả các sử dụng" hoặc "chạy kiểm thử đua nếu hữu ích" nếu không có một lý do cụ thể, liên quan đến nhiệm vụ.
- Không yêu cầu reviewer chạy lại các kiểm thử implementer đã chạy trên cùng một code — báo cáo của implementer mang bằng chứng kiểm thử.
- Không phán đoán trước các phát hiện cho reviewer — không bao giờ hướng dẫn reviewer để bỏ qua hoặc không cờ một vấn đề cụ thể. Nếu bạn tin rằng một phát hiện sẽ là một false positive, hãy để reviewer đưa ra nó và xét xử nó trong vòng lặp review. Nếu lời nhắc bạn đang viết chứa "đừng cờ", "đừng coi X như một lỗi", "tối đa Nhỏ", hoặc "kế hoạch đã chọn" — hãy dừng lại: bạn đang phán đoán trước, thường là để tự tránh một vòng lặp review.

Nếu reviewer báo cáo các mục "⚠️ Không thể xác nhận từ diff", hãy đọc [references/cannot-verify.md](references/cannot-verify.md) trước khi bạn đánh dấu nhiệm vụ hoàn tất.

Mẫu: [task-reviewer-prompt.md](task-reviewer-prompt.md)

### 4. Vòng lặp sửa

Vòng lặp được kích hoạt khi review báo cáo đặc tả ❌, bất kỳ phát hiện Critical hoặc Important nào, hoặc một mục ⚠️ bạn đã xác nhận là một khoảng trống thực.

Khi nó kích hoạt, hãy đọc [references/fix-loop.md](references/fix-loop.md) và tuân theo nó. Đọc lại trước mỗi vòng, ngay cả khi bạn đã đọc nó trước đó trong phiên này: nó nắm giữ hạn mức vòng, công cụ phá vỡ, và dòng sổ quỹết mỗi vòng viết, và ký nhớ của bạn về nó không tồn tại sau khi nén lại.

### 5. Hoàn tất nhiệm vụ

Khi review quay về sạch — hoặc mọi phát hiện mở được đỗ khi hạn mức với phán trọng — hãy thêm dòng hoàn tất vào sổ quỹết trong cùng tin nhắn với công tác sổ sách khác của bạn:

- `Task <N>: hoàn tất (commits <base7>..<head7>, review sạch)`
- `Task <N>: hoàn tất (commits <base7>..<head7>, <K> đã đỗ)` sau khi kích hoạt công cụ phá vỡ

Rồi đánh dấu todo hoàn tất và chuyển tiếp. Không bao giờ chuyển đến nhiệm vụ tiếp theo trong khi review có các vấn đề Critical/Important mở mà không được sửa hoặc đỗ khi hạn mức với phán trọng.

## Review cuối cùng

Khi mọi nhiệm vụ hoàn tất, hãy đọc [references/final-review.md](references/final-review.md) và tuân theo nó. Nó bao quát review toàn branch, một vòng sửa duy nhất, và cách bạn hoàn tất.

## Các lý luận propia phổ biến

| Lời solution | Thực tế |
|--------------|---------|
| "Không đủ khớp đặc tả" | Reviewer tìm thấy khoảng trống đặc tả = chưa xong. Sửa hoặc đỗ khi hạn mức và xét xử — những cái này là hai 출구 duy nhất. |
| "Tôi sẽ tự sửa, gửi subagent là chi phí dư thừa" | Sửa của controller ô nhiễm ngữ cảnh của bạn và bỏ qua review. Hãy tiếp tục implementer. |
| "Một vòng nữa sẽ hội tụ" | Quá hạn mức, các vòng không hội tụ — thất bại là cấu trúc. Xét xử và chuyển tiếp. |
| "Reviewer sẽ tìm thấy thứ mới mặt đời nào đó" | Scoped re-reviews xác minh các bản sửa; chúng không thể lùi lại. Phát hiện mới trên code không bị chạm đi vào sổ quỹết, không phải vòng lặp. |
| "Phát hiện này rõ ràng là sai, tôi sẽ bỏ qua" | Bạn xét xử chỉ khi hạn mức, và mọi phán trọng đều là một mục nhập sổ quỹết. Các xóa lặng là cấm. |
| "Sửa nhỏ, bỏ qua re-review" | Các sửa không được review là cách hồi quy đến. Mọi vòng kết thúc với một scoped re-review. |
| "Review làm chậm vòng lặp" | Vòng lặp không có review chỉ là churn không được xác minh. Review là phanh và lái của vòng lặp. |
| "Sổ sách sổ quỹết là chi phí dư thừa" | Sổ quỹết là cái mà tồn tại sau khi nén lại. Những điều khiển không có sổ quỹết đã gửi lại toàn bộ dãy nhiệm vụ đã hoàn tất. |
| "Implementer đã tạo reviewer của nó — đảm bảo bổ sung miễn phí" | Nó là một ghế bổ sung đánh giá cùng một diff; review nhiệm vụ là cổng. Một reviewer do nhân viên tạo ra là một khiếm khuyết để gắn cờ, không phải sự chặt chẽ. |
