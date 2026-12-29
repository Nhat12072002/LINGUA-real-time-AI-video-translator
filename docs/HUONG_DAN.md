# Hướng dẫn sử dụng LINGUA

[English](../README.md) · **Tiếng Việt**

LINGUA dịch trực tiếp mọi thứ máy tính của bạn đang phát: YouTube, phim, cuộc gọi, VLC, trò chơi. Chương trình nghe âm thanh của máy tính, nhận dạng lời nói, dịch, rồi hiện phụ đề trong một cửa sổ nổi trên mọi chương trình khác. Nếu bạn muốn, LINGUA còn đọc bản dịch bằng giọng AI và tự giảm âm thanh gốc trong lúc đọc.

<img src="images/live-subtitles.webp" alt="Tiếng Anh thành phụ đề tiếng Việt ngay trong lúc người ta đang nói" width="860">

Bạn không phải tải video lên và không cần cài tiện ích cho trình duyệt. Mọi thứ có thể chạy hoàn toàn trên máy của bạn, miễn phí, không cần tài khoản.

> [!NOTE]
> Giao diện của LINGUA là tiếng Anh. Trang này giữ nguyên tên các nút để bạn dễ tìm.

## Mục lục

- [Cài đặt](#cài-đặt)
- [Lần chạy đầu tiên](#lần-chạy-đầu-tiên)
- [Dịch một video](#dịch-một-video)
- [Để có độ trễ thấp nhất](#để-có-độ-trễ-thấp-nhất)
- [Cửa sổ phụ đề](#cửa-sổ-phụ-đề)
- [Giọng đọc](#giọng-đọc)
- [Sửa và xuất phụ đề](#sửa-và-xuất-phụ-đề)
- [Thuật ngữ và tên riêng](#thuật-ngữ-và-tên-riêng)
- [Phím tắt](#phím-tắt)
- [Quyền riêng tư](#quyền-riêng-tư)
- [Sự cố thường gặp](#sự-cố-thường-gặp)

## Cài đặt

Máy cần Windows 10 (phiên bản 2004 trở lên) hoặc Windows 11, bản 64 bit. Để chạy các mô hình AI ngay trên máy, nên có 16 GB RAM và khoảng 4 GB dung lượng trống trên ổ đĩa. Không cần card đồ họa rời.

LINGUA được phát triển và thử nghiệm trên một chiếc laptop chạy Windows 11. Chưa có ai dùng thử trên Windows 10, với card âm thanh khác hoặc với bộ xử lý không có AVX2, nên có thể bạn sẽ là người đầu tiên. Từ phiên bản 2004, Windows 10 có đủ mọi chức năng mà LINGUA cần.

| Cách dùng | Tệp | Ghi chú |
| --- | --- | --- |
| **Bản cài đặt** | `LINGUA_0.2.0_x64-setup.exe` | Cài cho tài khoản Windows của bạn, có mục trong Start |
| **Bản chạy ngay** | `LINGUA_0.2.0_x64-portable.zip` | Không cần cài đặt. Giải nén thư mục rồi mở `LINGUA.exe` bên trong |

Tải một trong hai tệp ở **[trang phát hành](https://github.com/Nhat12072002/LINGUA-real-time-AI-video-translator/releases/latest)**. GitHub tạo chúng từ chính mã nguồn của bản đó. Bạn cũng có thể tự tạo bằng lệnh `npm run release`, xem [DEVELOPMENT.md](../DEVELOPMENT.md).

Chương trình chưa có chữ ký số trả phí, nên lần đầu Windows có thể báo "Windows protected your PC". Bấm **More info**, rồi **Run anyway**.

**Nâng cấp từ bản 0.1.0:** chạy bộ cài mới, hoặc dùng thư mục mới thay cho thư mục cũ. Cài đặt, lịch sử và các mô hình đã tải vẫn còn. Sau đó mở *Dashboard* và bấm **Download** ở thẻ *LINGUA can be faster*, vì LINGUA nhanh hơn chủ yếu là nhờ vài mô hình tải thêm. Nếu bạn dùng giọng tiếng Việt VAIS1000, hãy tải lại giọng này, vì tệp của nó đã đổi. Sau khi nâng cấp, bản 0.1.0 không chạy được nữa, vì nó không đọc được dữ liệu mới.

## Lần chạy đầu tiên

LINGUA dẫn bạn qua bốn bước ngắn. Bạn có thể bỏ qua bất kỳ bước nào.

1. **Languages.** Video nói tiếng gì, và bạn muốn đọc tiếng gì. *Auto detect* tự nhận ra tiếng đang nói nếu đó là một trong 14 ngôn ngữ, trong đó có tiếng Việt, Anh, Trung, Nhật và Hàn. Với các ngôn ngữ khác, chẳng hạn tiếng Thái, Nga, Hindi, Indonesia và Mã Lai, bạn hãy tự chọn, rồi tải thêm mô hình mà LINGUA đề nghị.
2. **Where it works.** *On this computer* là miễn phí và riêng tư, chỉ cần tải các mô hình một lần. *With your own account* dùng dịch vụ trực tuyến mà bạn tự trả tiền.
3. **Voice.** Bật nếu bạn muốn nghe bản dịch. Hãy nghe thử vài giọng trước khi chọn.
4. **Good to know.** Các phím tắt, và những gì được lưu lại. Khi tải xong, bấm **Start translating**.

## Dịch một video

1. Mở trang *Live Translator* và bấm **Start translating**, hoặc nhấn `Ctrl+Shift+S` ở bất cứ đâu.
2. Phát video trong trình duyệt hoặc trình phát bất kỳ.
3. Phụ đề hiện ở cuối màn hình. Nhấn `Ctrl+Shift+S` lần nữa để dừng.

Trong lúc xem, bạn có thể thu nhỏ cửa sổ LINGUA, nhưng đừng đóng nó. Theo mặc định, đóng cửa sổ là thoát LINGUA, và phụ đề cũng dừng. Muốn LINGUA chạy tiếp cạnh đồng hồ của Windows sau khi đóng cửa sổ, hãy bật *Keep running when the window is closed* trong *Settings › General*.

| Nút | Ý nghĩa |
| --- | --- |
| **Languages** | Ngôn ngữ đang nói và ngôn ngữ của bạn. Nút ở giữa đổi chỗ hai bên |
| **Listen to** | Ô bên phải hai ô ngôn ngữ, lúc đầu ghi *All applications*. LINGUA có thể nghe tất cả chương trình, chỉ một chương trình, một thiết bị phát, hoặc micro |
| **Mode** | *Subtitles* là phụ đề, *Voice* là lồng tiếng, *Both* là cả hai |
| **Original sound** | *Keep* giữ nguyên âm gốc, *Lower* giảm âm gốc khi giọng AI đang đọc, *Mute* tắt hẳn âm gốc. Mục này nằm trong phần *Voice* ở cột bên phải khi giọng đọc đang bật, và luôn có trong *Settings › Audio devices* |

LINGUA lấy âm thanh thẳng từ Windows, trừ khi bạn chọn micro. Vì vậy dùng loa hay tai nghe đều như nhau, và LINGUA không bao giờ dịch lại giọng của chính nó. Nếu bạn chọn micro và bật giọng đọc, hãy dùng tai nghe, vì micro cũng thu tiếng từ loa. Khi đó LINGUA tạm ngừng nghe trong lúc chính nó đang đọc.

## Để có độ trễ thấp nhất

1. *Settings › Performance › Speed or accuracy*: chọn **Fast**.
2. *Settings › Advanced*: tải **Nemotron 3.5 Streaming**. Chữ sẽ hiện ngay trong lúc người ta đang nói. Mô hình này chưa biết tiếng Thái, Indonesia và Mã Lai. Máy nên có 16 GB RAM trở lên.
3. Cũng ở đó, tải gói **Quick translation** cho ngôn ngữ của bạn. Nếu video không nói tiếng Anh, hãy tải thêm gói của ngôn ngữ trong video, vì mỗi gói chỉ dịch giữa một ngôn ngữ và tiếng Anh. Mỗi câu được dịch trong vài chục mili giây.
4. *Voice Library*: chọn một giọng có nhãn *Fast*, ví dụ giọng VAIS1000 cho tiếng Việt. Giọng loại này bắt đầu đọc sau khoảng một phần mười giây.
5. Đóng các chương trình đang chiếm hết bộ xử lý.

| Chế độ | Dùng khi |
| --- | --- |
| **Fast** | Xem trực tiếp, chơi trò chơi, gọi điện, hoặc máy yếu. LINGUA dịch từng đoạn ngắn, nên câu dài hay bị cắt. Lời nói đời thường bằng tiếng Việt, Trung, Nhật và Hàn dễ bị dịch sai hơn |
| **Balanced** | Hầu hết các video |
| **Accurate** | Bài giảng và phim cần dịch thật sát, nhất là phim có nhiều cách xưng hô. LINGUA chờ trọn câu, rồi dịch dựa trên cả các câu trước. Hai chế độ kia thường dịch từng câu riêng lẻ, trừ khi bạn tự chọn mô hình *Hy-MT3 1.8B* trong *Settings › Translation providers* |

Đo trên một laptop Ryzen 5 5600H, không dùng card đồ họa, video tiếng Anh dịch sang tiếng Việt, tính từ lúc người ta nói xong câu:

| Chế độ | Phụ đề hoàn chỉnh | Giọng đọc bắt đầu |
| --- | --- | --- |
| **Fast** | 0,2 đến 0,3 giây | 1,0 đến 1,1 giây |
| **Balanced** | 0,3 đến 0,7 giây | 1,6 đến 1,7 giây |

Một nửa số câu còn nhanh hơn thế. Bạn cũng không phải chờ hết câu: từng chữ cùng bản dịch đầu tiên hiện ra chưa đến nửa giây sau khi được nói. Các số đo khác nằm trong phần [Speed](../README.md#speed) của README.

## Cửa sổ phụ đề

| Bạn muốn | Cách làm |
| --- | --- |
| Di chuyển | Kéo bằng chuột |
| Đổi kích thước | Kéo cạnh hoặc góc |
| Đổi cỡ chữ | **Smaller text** và **Larger text** trên thanh hiện ra khi rê chuột vào |
| Giữ cố định | **Lock position** hoặc `Ctrl+Shift+K` |
| Bấm xuyên qua phụ đề | Khóa vị trí, rồi bật *Let clicks through* trong *Settings › Subtitle appearance* |
| Ẩn hoặc hiện | `Ctrl+Shift+H` |
| Tìm lại khi bị lạc | *Settings › Subtitle appearance › Position* |

Màu, phông chữ, viền, nền và cách sắp xếp các dòng phụ đề nằm trong *Subtitle Studio › Appearance*, có hình xem trước.

Trò chơi chạy ở chế độ *exclusive full screen* sẽ che mọi cửa sổ khác. Khi đó hãy chọn chế độ *borderless window* trong trò chơi.

## Giọng đọc

- Trang *Voice Library* cho bạn tìm, lọc và nghe thử mọi giọng. Mỗi ngôn ngữ có thể có một giọng riêng, và LINGUA nhớ lựa chọn đó.
- **A voice for every speaker** cho mỗi người trong video một giọng riêng. Bạn có thể đổi giọng của từng người. Nếu số người nói nhiều hơn số giọng đã tải, một vài người sẽ dùng chung giọng. Riêng tiếng Trung chỉ có một giọng để tải về, nên mọi người nói chung giọng đó.
- 15 trong số 48 ngôn ngữ chưa có giọng để tải về, chẳng hạn tiếng Thái và tiếng Mã Lai. Khi dịch sang các ngôn ngữ này, hãy dùng giọng của Windows hoặc của một dịch vụ trực tuyến. Danh sách nằm trong phần [Languages](../README.md#languages) của README.
- Giọng tiếng Việt miễn phí VAIS1000 là giọng miền Bắc. Giọng miền Nam và miền Trung có thể lấy từ tài khoản ElevenLabs.
- Nút **Open Windows settings** trong mục *More free voices* mở phần cài đặt của Windows để thêm giọng miễn phí cho nhiều ngôn ngữ.
- *Catch up* trong *Settings › Voice providers* cho phép giọng đọc nhanh hơn một chút khi lời thoại dồn dập, để tiếng không bị tụt lại sau hình. Câu nào đến quá trễ thì LINGUA bỏ qua, không đọc, nhưng phụ đề của câu đó vẫn hiện.

## Sửa và xuất phụ đề

Mở *Subtitle Studio › Edit and export* và chọn một phiên đã dịch. Tại đây bạn sửa câu gốc hoặc câu dịch, dịch lại, nghe lại, đặt tên cho người nói, rồi xuất tệp:

- **SRT** cho trình phát video và phần mềm dựng phim
- **WebVTT** cho trang web
- **Text** để đọc hoặc làm biên bản

Trang *Translation History* giữ các phiên cũ và cho tìm trong mọi câu đã nói. LINGUA chỉ lưu chữ, không lưu âm thanh.

## Thuật ngữ và tên riêng

Trang *Glossary* quyết định cách dịch tên và thuật ngữ, để chúng giống nhau trong mọi câu. Có ba loại: thuật ngữ có bản dịch cố định, tên nhân vật, và từ được giữ nguyên. Chỉ mô hình dịch lớn (*Hy-MT3 1.8B*) và các dịch vụ trực tuyến dùng được danh sách này. Khi dịch trên máy, LINGUA tự giao mọi câu có từ trong danh sách cho mô hình lớn, nên những câu đó đến chậm hơn.

## Phím tắt

Các phím này dùng được trong mọi chương trình. Bạn có thể đổi chúng trong *Settings › Keyboard shortcuts*.

| Phím | Tác dụng |
| --- | --- |
| `Ctrl+Shift+S` | Bắt đầu hoặc dừng |
| `Ctrl+Shift+D` | Bật hoặc tắt phụ đề gốc |
| `Ctrl+Shift+H` | Hiện hoặc ẩn cửa sổ phụ đề |
| `Ctrl+Shift+M` | Chuyển chế độ: phụ đề, giọng đọc, cả hai |
| `Ctrl+Shift+K` | Khóa hoặc mở khóa cửa sổ phụ đề |

## Quyền riêng tư

- Âm thanh không bao giờ được ghi ra ổ đĩa.
- Trong lúc nghe, cửa sổ luôn cho biết LINGUA đang nghe gì và dữ liệu đi đâu.
- LINGUA không dùng micro, trừ khi bạn tự chọn nó.
- Dịch vụ trực tuyến chỉ được dùng khi bạn chọn. Công tắc *Keep everything on this computer* trong *Settings › Privacy* chặn mọi kết nối gửi nội dung ra ngoài.
- Khóa API nằm trong Windows Credential Manager, không nằm trong tệp hay nhật ký.
- Bạn có thể xóa từng phiên, xóa tất cả, hoặc tắt hẳn lịch sử.

## Sự cố thường gặp

| Hiện tượng | Nguyên nhân và cách xử lý |
| --- | --- |
| Video đang phát mà không có phụ đề | Xem dải sóng âm ở phần trên của trang *Live Translator*. Nếu dải này đứng yên hoặc có dòng *No sound right now*, hãy xem trình phát có đang tắt tiếng không. Nếu không, chương trình phát video có thể đang chặn ghi âm. Hãy thử trình duyệt hoặc trình phát khác. LINGUA không vượt qua các biện pháp bảo vệ bản quyền |
| Lỡ ẩn phụ đề, hoặc phụ đề tự nhiên biến mất | Nhấn `Ctrl+Shift+H` để hiện lại. Cách khác: trong trang *Live Translator*, mở mục *Subtitle window* ở cột bên phải và bật *Show the subtitle window*, hoặc bấm chuột phải vào biểu tượng LINGUA cạnh đồng hồ của Windows và chọn *Show subtitles*. Các phiên bản sau 0.2.0 còn nhắc phím tắt trong vài giây khi bạn bấm **Hide subtitles**, kèm nút **Undo**, và trang *Live Translator* cũng gợi ý hiện lại cửa sổ |
| Có phụ đề nhưng không có bản dịch | Có lẽ video đang nói chính ngôn ngữ của bạn, nên không có gì để dịch. Khi đó trang *Live Translator* ghi "Already in Vietnamese". Nếu muốn đọc một ngôn ngữ khác, hãy chọn nó làm ngôn ngữ của bạn ở trang này |
| Phụ đề đến chậm | Làm theo [Để có độ trễ thấp nhất](#để-có-độ-trễ-thấp-nhất) |
| Giọng đọc tụt lại phía sau | Kiểm tra xem *Catch up* trong *Settings › Voice providers* có đang bật không (mặc định là bật), hoặc chọn một giọng có nhãn *Fast* trong *Voice Library* |
| Sai ngôn ngữ | Tự chọn ngôn ngữ đang nói thay vì *Auto detect* |
| Cửa sổ phụ đề nằm ở màn hình khác, hoặc ra ngoài tầm nhìn | *Settings › Subtitle appearance › Position* đưa nó về cuối màn hình đang có cửa sổ LINGUA |
| Không kéo được cửa sổ phụ đề | Cửa sổ đang khóa. Nhấn `Ctrl+Shift+K` |
| Nhạc bị nhận nhầm thành lời nói | Giảm *Voice sensitivity* trong *Settings › Advanced* |
| Phím tắt không có tác dụng | Chương trình khác đang dùng phím đó. Chọn phím khác trong *Settings › Keyboard shortcuts* |

Bảng đầy đủ nằm trong phần [Troubleshooting](../README.md#troubleshooting) của README.
