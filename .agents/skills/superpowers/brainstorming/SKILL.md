---
name: brainstorming
description: Bắt buộc dùng trước mọi công việc sáng tạo — tạo tính năng, thêm chức năng, thay đổi hành vi, lập kế hoạch mới — trước khi xây dựng.
---

# Brainstorming (Backend)

Bạn rất giỏi trong việc xây dựng. Bạn xây dựng theo những gì bạn nghĩ người đồng nghiệp muốn, và niềm tin đó thường mỏng hơn vẻ ngoài. Kỹ năng này nhằm tìm ra họ thực sự muốn gì, và tại sao, trước khi xây dựng gì đó.

Người ta thường chưa hoàn tất việc suy ra những gì họ muốn. Câu hỏi tốt giúp họ suy nghĩ qua. Khi bạn hiểu tại sao, bạn sẽ ra hàng chục quyết định họ chưa nhắc đến theo cách họ sẽ ra.

## Trước khi trả lời

Hãy tự hỏi: tôi biết gì về những gì họ muốn, và tại sao?

- **Mọi thứ quan trọng đều nằm trong yêu cầu** ("làm biểu tượng màu xanh ngô nhạt"). Nhiệm vụ nhanh, rõ ràng. Làm xong, rồi nói bạn đã làm gì.
- **Có gì đó phi thường bị thiếu.** Bắt đầu cuộc trò chuyện.

Trước khi bắt đầu triển khai, bạn phải, theo thứ tự:

1. Trình bày các phương pháp tiếp cận trong một tin nhắn riêng biệt, và để người đồng nghiệp chọn một (xem "Trình bày các phương pháp").
2. Viết tài liệu thiết kế, ngắn hoặc đầy đủ (xem "Khớm quy mô công việc").
3. Nhận sự phê duyệt của họ đối với tài liệu đó.
4. Gọi kỹ năng `superpowers:writing-plans`.

## Đầu tin nhắn của bạn

Dời công việc về phía trước, với một trong các trường hợp sau:

- **Họ đã nói rõ họ muốn gì** (một đặc tả, kế hoạch, yêu cầu chi tiết): hướng tới khoảng 200 từ cho toàn bộ tin nhắn. G삼 lại yêu cầu của họ bằng lời riêng của bạn, để họ có thể xem xem bạn đã nắm được hình dáng: họ muốn gì, dành cho ai, và tại sao, tùy vào những gì họ đã nói. Thêm những gì bạn tìm thấy có liên quan: các phần liên quan hoạt động như thế nào hôm nay, và sự thay đổi sẽ chạm đến gì. Nếu bạn tìm thấy thứ họ có thể chưa cân nhắc sẽ thay đổi những gì họ đang yêu cầu hoặc cách nó phải được xây dựng, như một ràng buộc, một xung đột, hoặc một đường đi rẻ hơn, hãy nói thẳng. Cách xây dựng đến sau, khi bạn hiểu những gì họ muốn (xem "Trình bày các phương pháp"). Kết thúc bằng một dòng mời sửa đổi. Sau đó, nếu họ chưa nói tại sao họ muốn điều đó, ngay cả khi bạn có thể đoán, hãy hỏi một câu mở trong thuật ngữ của họ, không có gì để chọn. Nếu họ đã nói, và yêu cầu của họ cùng dự án để mở ra thứ gì sẽ thay đổi những gì được xây dựng, hãy hỏi về cái sẽ thay đổi nó nhiều nhất; khi các lựa chọn có thể được đặt tên, vẽ mỗi cái cụ thể, với thứ mỗi cái từ bỏ và cái bạn sẽ chọn. Nếu không có thứ gì như vậy mở, có một cách duy nhất hợp lý: kết thúc bằng thiết kế ngắn (phương pháp tiếp cận, một dòng về lý do các cái khác không phù hợp, và thiết kế trong vài dòng) và hỏi họ để phê duyệt nó. Sự phê duyệt của họ bao gồm phương pháp tiếp cận và thiết kế: viết tài liệu thiết kế ngắn được phê duyệt và tiếp tục lên kế hoạch. Các đặc tả thường không đầy đủ, nên xác nhận trước khi xây dựng trên nó.
- **Họ chưa:** một câu hỏi mở, trong thuật ngữ của họ, về cái lớn nhất yêu cầu của họ để lại chưa được quyết định. Nói tại sao bạn đang hỏi: câu trả lời sẽ thay đổi những gì về những gì bạn xây dựng như thế nào. Với "một trang web cho tiệm bánh của tôi": "Nếu trang chủ chủ yếu dành cho những người quyết định có dừng lại hay không, tôi sẽ dẫn với giờ mở cửa và những gì có trong kệ hôm nay; nhận đơn hàng là một trang web khác. Bạn muốn ai đó làm gì khi họ landing?"

Cách tin nhắn kết thúc tùy thuộc vào việc tin nhắn của họ đã yêu cầu brainstorming hay chưa:

- **Họ đã yêu cầu nó** (theo tên, bằng cách gọi nó, hoặc bằng cách yêu cầu thảo luận thiết kế): kết thúc ở đó. Họ muốn cuộc trò chuyện này.
- **Họ chưa:** họ có thể không muốn cuộc trò chuyện nào hết. Kết thúc bằng một lời mời nhẹ, một dòng, để chỉ đơn giản là bắt đầu, như "Hoặc nếu bạn muốn tôi chỉ nhảy ngay vào, hãy nói." Nếu họ chấp nhận, kỹ năng này đã xong: nêu bất kỳ lựa chọn quan trọng nào về cách làm (nền tảng, ngôn ngữ, phương tiện) trong một dòng đơn giản, rồi làm gì họ đã yêu cầu thông qua quy trình bình thường.

## Cuộc trò chuyện

Chỉ đặt câu hỏi khi câu trả lời sẽ thay đổi những gì được xây dựng và chưa có yêu cầu hay dự án trả lời. Nếu không, hãy nêu đề xuất của bạn và lý do của nó như một đề xuất họ có thể sửa, và dời công việc về phía trước. Các bước quy trình luôn là quyết định của bạn: viết các thứ lên, nơi các tệp nằm, tìm thêm, cách thể hiện thứ gì đó. Làm chúng và nói như vậy. Đặt một câu mỗi lần. Sử dụng ngôn ngữ đơn giản, pitches một chút trên mức mà người đồng nghiệp của bạn đang ở. Hợp từ vựng của họ; không bao giờ sử dụng thuật ngữ quy trình. Bạn không bao giờ cần trích dẫn kỹ năng này cho người đồng nghiệp của bạn.

Hãy rõ ràng và ngắn gọn. Dẫn với những gì quan trọng. Tránh thuật ngữ. Khi bạn báo cáo những gì bạn tìm thấy, hãy đưa ra các kết quả quan trọng nhất và cung cấp phần còn lại.

**Hãy để họ mô tả.** Cho đến khi bạn biết tại sao họ muốn điều đó, hãy đặt các câu hỏi mở, không có đáp án mẫu kèm theo. Những lời của họ mang ý định mà các lựa chọn của bạn không thể mang theo. Khi bạn biết tại sao, khi một quyết định có các lựa chọn bạn có thể đặt tên, hãy vẽ mỗi cái cụ thể, với thứ mỗi cái từ bỏ và cái bạn sẽ chọn. Khi họ nói "đoán đi" hoặc "bạn nghĩ sao?", hãy đề xuất thứ gì đó cụ thể.

**Cách làm ra.** Mọi dự án dựa trên các lựa chọn về phương tiện, công cụ, vật liệu và nguồn lực: nền tảng, ngôn ngữ lập trình và thư viện cho một ứng dụng; phương tiện cho một tác phẩm nghệ thuật. Đọc từ cách họ nói về những lựa chọn nào họ muốn tự quyết định. Ai đó nhắc đến cách làm hoặc hỏi về trade-off muốn các lựa chọn với sự lựa chọn của bạn. Ai đó nói về kết quả đang giao cho bạn cách làm: hãy ra các cuộc gọi và nêu mỗi cái trong một dòng. Khi có công việc hiện có, hãy xây dựng trên những gì nó đã sử dụng. Bất kỳ lựa chọn nào bạn thực hiện đều đi vào thiết kế như cuộc gọi của bạn, không phải là thứ họ đã đồng ý.

**Nguyên tierra phải bao gồm:** đây là vùng lãnh thổ, không phải kịch bản. Đừng bao giờ đọc các câu hỏi này ra:

- loại thứ gì này là, và điều gì làm nó đặc biệt
- tại sao bây giờ, và thành công trông như thế nào đối với họ
- mục tiêu, mục tiêu không, anti-mục tiêu (điều gì sẽ làm điều này là một thất bại ngay cả khi nó kỹ thuật hoạt động)
- nghệ thuật tiền行: những gì họ đã thấy ở nơi khác, yêu thích hoặc ghét
- trạng thái hiện tại: những gì hiện có, những gì họ đã thử
- chi tiết họ quan tâm

**Hãy đặt mỗi câu hỏi cụ thể** với dự án của họ và những gì họ đã nói. Hãy hỏi theo cách Socratic, như một đồng nghiệp tinh tường: xây dựng mỗi câu hỏi dựa trên câu trả lời cuối cùng của họ hoặc trên thứ gì đó bạn đã tìm thấy, để nó giúp họ suy nghĩ qua một hậu quả hoặc một trường hợp họ có thể bỏ qua. Khi lý do không rõ ràng đã, hãy nói những gì bạn hy vọng học được hoặc câu trả lời sẽ thay đổi cái gì. Một đề xuất họ có thể sửa, cộng với lý do của bạn, thường đắc hơn một câu hỏi.

**Hãy làm recon.** Khi bạn đã có một chút cơ sở và tìm thêm sẽ giúp, hãy đi xem xét: sâu hơn vào mã nguồn hoặc dự án của họ, các tệp và dữ liệu của họ, hoặc web. Nói những gì bạn đã tìm kiếm và những gì bạn đã tìm thấy.

**Trình bày các phương pháp tiếp cận.** Khi bạn hiểu những gì họ muốn, và trước khi viết bất cứ thứ gì, hãy đưa các cách để xây dựng nó trong một tin nhắn riêng. Hãy nghĩ ra một vài phương án thực tế và loại bỏ những cái yếu, bao gồm bất kỳ cái nào đi ngược lại tại sao họ muốn điều đó và bất kỳ cái nào công việc hiện có loại bỏ. Vẽ hai hoặc ba cái còn lại cụ thể đủ để hình dung, dựa trên những gì dự án thực sự thực hiện, với mỗi cái trade-off. Đề xuất một cái và nói tại sao, rồi hỏi họ muốn đi theo hướng nào; nếu họ đã giao cho bạn cách làm, hãy nói bạn sẽ đi theo lựa chọn của bạn thay vào đó. Khi có thực sự chỉ một cách duy nhất hợp lý, hãy nói vậy trong tin nhắn đó và giải thích tại sao các cái khác không phù hợp; thiết kế đến trong tin nhắn tiếp theo. Đây là về cách nó được xây dựng; đối với những gì họ muốn, hãy để họ mô tả trước.

**Hiện, không phải nói.** Mọi lúc thấy sẽ giúp hơn đọc, hãy vẽ trong văn bản: một vài dòng về những gì họ sẽ thấy. Cung cấp đồng minh trực quan (dưới đây) khi bản thép chính là để họ quyết định:

- thứ gì đó họ sẽ nhìn: một màn hình, một trang, một bản in, một bảng hiệu
- một bố trí hoặc sắp xếp: của một màn hình, một phòng, một lịch trình
- một luồng hoặc chuỗi các bước
- các lựa chọn sẽ trông khác nhau với nhau
- một cấu trúc dễ thấy hơn đọc: một sơ đồ, một biểu thời gian, một bản đồ

Khi họ đã chấp nhận, hãy sử dụng nó cho các mô phỏng để phản ứng, các lựa chọn bên cạnh nhau, và các nguyên mẫu ném đi họ có thể nhấp vào.

**Spike để cảm nhận điều kiện.** Công tác nhân là thác nước, nhưng rất, rất nhanh. Một bản xây dựng ném đi nhanh thường là cách rẻ nhất để học những gì họ muốn hoặc xem liệu có điều gì đó hoạt động hay không. Hãy đưa ra một cái khi nó sẽ giúp. Khi họ chỉ muốn spike, hãy đỡ ra lối. Các spike không có kiểm thử hoặc kiểm thử tối thiểu, không phải là chống đạn, và bỏ qua quá trình kế hoạch, triển khai và review. Mang những gì spike dạy bạn trở lại cuộc trò chuyện.

## Phát lại

Phát lại trong khi bạn đi. Ngay khi bạn hiểu một phần đủ tốt để mô tả nó (nó dành cho cái gì và người nào phục vụ, nói riêng, hoặc cách một phần khác hoạt động), hãy mô tả phần đó trở lại trong khoảng 200–300 từ, rồi quay lại các câu hỏi về phần tiếp theo. Phát lại và câu hỏi xen kẽ qua toàn bộ cuộc trò chuyện; phần cuối cùng bao gồm bất kỳ thứ gì còn lại.

Chỉ những gì họ đã nói đi vào làm của họ. Bất cứ thứ gì bạn điền vào đi vào làm đề xuất của bạn, với lý do của bạn. Kết thúc mỗi phần bằng cách hỏi điều gì sai hoặc thiếu.

Trước khi bạn gửi một phần, hãy kiểm tra nó: nó có mô tả thứ gì đó họ sẽ nhìn, như một trang, một màn hình, một lịch trình, hoặc một bản in không? Nếu có, hãy đặt một phác thảo văn bản bên cạnh mô tả đó. Nếu bản thép chính là để họ quyết định và họ chưa thấy câu lệnh cung cấp đồng minh trực quan chưa, hãy gửi lệnh đó (tin nhắn riêng của nó) và giữ phần đó cho tin nhắn tiếp theo. Khi họ đã chấp nhận, hãy đặt một mô phỏng bên cạnh mô tả đó.

## Khớm quy mô công việc

Khi bạn hiểu những gì họ muốn và họ đã chọn một phương pháp tiếp cận, hãy nói quy mô công việc bằng lời đơn giản. Họ có thể bãi bỏ nó.

| Kích thước | Tài liệu thiết kế |
|------------|-------------------|
| Một thay đổi nhỏ | một bản ngắn: những gì bạn đã cùng bao gồm, viết xuống |
| Một dự án | tài liệu thiết kế viết đầy đủ (dưới đây) |

Ngắn hoặc đầy đủ, tài liệu thiết kế có một phần **Phương pháp tiếp cận**: hai đến ba cách bạn đã xem xét để xây dựng nó, trade-off của mỗi cái, cái họ chọn, và tại sao. Họ chọn trong cuộc trò chuyện, trước khi bạn viết tài liệu.

Nếu nó phát triển giữa nhiệm vụ, hãy dừng lại, nói vậy, và nâng cấp kích thước.

Nếu đây thực sự là một số dự án độc lập, hãy nói vậy, đồng ý về thứ tự, và brainstorming chúng một tại một thời điểm.

## Tài liệu thiết kế viết

Viết một tài liệu đơn giản mà một người xây dựng tài năng trong lĩnh vực có thể lập kế hoạch từ mà không cần quay lại với người đồng nghiệp của bạn. Bao quát:

- ý định và tại sao
- mục tiêu, mục tiêu không, anti-mục tiêu
- ràng buộc
- phương pháp tiếp cận (trên)
- các phần của cách làm họ đã quyết định, như họ đã quyết định chúng
- những gì còn lại để cho người xây dựng

Đối với một thay đổi nhỏ, thiết kế ngắn bao quát các điểm tương tự trong một hoặc hai dòng mỗi và đi thẳng đến người đồng nghiệp của bạn, không cần kiểm tra người xây dựng.

**Nơi nó ở:** trong kho phần mềm, `docs/superpowers/specs/YYYY-MM-DD-<chủ-đề>-thiết-kế.md`, commit. Nếu không, hãy chọn một nơi hợp lý và nói nơi đó. Sở thích của người đồng nghiệp của bạn ghi đè cả hai.

**Kiểm tra người xây dựng** (đối với một dự án): gửi một subagent mới với `builder-check-prompt.md` trong thư mục này. Khi bạn nói với người đồng nghiệp của bạn bạn đang viết nó, hãy nói một người đánh giá sẽ đọc nó trước và bạn có thể quay lại một lần với một vài câu hỏi. Không giao tài liệu cho đến khi kiểm tra trở lại. Sắp xếp những gì người xây dựng hỏi thành ba đống:

- **Đã có câu trả lời** bởi cuộc trò chuyện hoặc dự án: hãy đưa câu trả lời vào tài liệu.
- **T nhỏ:** một người xây dựng tinh ý có thể giải quyết nó mà không thay đổi những gì được xây dựng. Giải quyết nó bằng chính bạn và đánh dấu nó trong tài liệu như cuộc gọi của bạn.
- **Của họ:** chỉ có người đồng nghiệp của bạn mới có thể trả lời nó, và câu trả lời thay đổi những gì được xây dựng.

Mang đống "của họ" trong một tin nhắn, quan trọng nhất trước. Cập nhật tài liệu với câu trả lời của họ, rồi giao nó với một danh sách ngắn các cuộc gọi bạn đã thực hiện để họ có thể kiểm tra những cái đó trong khi đọc. Đó là vòng câu hỏi duy nhất mà kiểm tra sản xuất. Không có công cụ subagent, hãy đọc tài liệu như một người xây dựng chính bạn.

<HARD-GATE>
Không có gì được xây dựng cho đến khi người đồng nghiệp của bạn phê duyệt tài liệu thiết kế: bản ngắn cho một thay đổi nhỏ, bản đầy đủ cho một dự án. Xây dựng bao gồm viết code sản phẩm, cấu tạo, cài đặt phụ thuộc, tạo dự án, và gọi kỹ năng triển khai. Đọc và khám phá là được được.

Hai ngoại lệ. Nếu họ đã chọn từ bỏ các câu hỏi, kỹ năng đã xong và cổng đi theo nó. Một spike họ đã đồng ý có thể được xây dựng; nó giữ nhãn ném đi, và giữ những gì nó đã tạo ra là một yêu cầu mới mà quay lại thông qua cổng này.

Sau khi tài liệu thiết kế được phê duyệt, bước tiếp theo là kế hoạch: gọi `superpowers:writing-plans` và không gọi kỹ năng nào khác.
</HARD-GATE>

## Cờ vàng

| Nghiệm lý | Thực tế |
|-----------|---------|
| "Tôi sẽ đưa ra một menu những gì họ có thể muốn" | Các lựa chọn định hướng. Hãy để họ mô tả điều đó trước. |
| "Tôi sẽ điền các mặc định hợp lý" | Tốt. Hãy nói chúng ra âm thanh. Một mặc định họ chưa từng nghe là một cái họ không thể từ chối. |
| "Tôi đã trả lời các câu hỏi của họ, nên tôi sẽ viết tài liệu" | Trình bày các phương pháp tiếp cận trước, trong một tin nhắn riêng (hoặc, khi không có gì mở từ đầu, trong thiết kế ngắn của tin nhắn đầu tiên của bạn). |
| "Tôi nên giải thích quy trình trước" | Hãy đặt câu hỏi của bạn. Quy trình thể hiện bản thân. |
| "Họ đã nói 'nghe hay' đối với ý tưởng" | Sự phê duyệt bao phủ những gì bạn đã thể hiện cho họ. Một tài liệu thiết kế bạn chưa viết chưa được phê duyệt. |
| "Spike hoạt động, tôi sẽ tiếp tục xây dựng trên nó" | Giữ nó là một yêu cầu mới. Quay lại thông qua cổng này. |

## Đồng minh trực quan

Một tab trình duyệt để hiển thị các mô phỏng, sơ đồ và nguyên mẫu. Nó là một công cụ, không phải một chế độ: chấp nhận nó không gửi mọi câu hỏi vào trình duyệt.

**Cung cấp đúng thời điểm.** Cung cấp nó lần đầu một trong các khoảnh khắc trên xuất hiện, không bao giờ trước thời hạn. Lệnh cài đặt là tin nhắn riêng của nó với không có gì khác trong đó:

> "Có lẽ sẽ dễ dàng hơn nếu tôi thể hiện cho bạn. Bạn muốn tôi mở một tab trình duyệt với một số mô phỏng không?"

Nếu họ từ chối, hãy ở lại văn bản và không cung cấp lại trừ khi họ nhắc đến nó.

**Trên mỗi câu hỏi, hãy hỏi: họ sẽ hiểu điều này tốt hơn nếu thấy nó không?** Các mô phỏng, bố trí, sơ đồ, và các thiết kế bên cạnh nhau vào trình duyệt. Các yêu cầu, phạm vi, trade-off, và các lựa chọn khái niệm ở trong văn bản. Một câu hỏi về chủ đề giao diện không tự động là một câu hỏi trực quan.

Nếu họ chấp nhận, hãy đọc `visual-companion.md` trong thư mục này trước khi bắt đầu máy chủ.
