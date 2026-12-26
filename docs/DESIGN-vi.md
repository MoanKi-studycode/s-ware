<kbd>[English](DESIGN.md)</kbd> <kbd>**Tiếng Việt**</kbd>

# Thiết kế

Tài liệu này ghi các quyết định và lý do. Quy tắc viết mã nằm trong [CLAUDE.md](../CLAUDE.md), cách chấm điểm nằm trong [README](../README-vi.md#cách-chấm-điểm).

## Vì sao chọn Rust và Win32

Các bản tới v0.5.0 viết bằng Go, giao diện là trang web trong WebView2. Từ v0.6.0, cả chương trình được viết lại bằng Rust và tự vẽ giao diện.

| | Go và WebView2 | Rust và Win32 |
|---|---|---|
| RAM khi mở cửa sổ | Khoảng 97 MB, phần lớn là WebView2 | Khoảng 26 MB |
| Mạng | WebView2 tự gửi dữ liệu chẩn đoán cho Microsoft, không tắt được | Không có kết nối nào |
| Chỗ có thể bị tấn công | Máy chủ nội bộ và trang web | Không mở cổng mạng, không chạy mã JavaScript |
| File `.exe` | Khoảng 9 MB, cần có WebView2 trên máy | Chưa tới 2 MB, không cần gì thêm |
| Phụ thuộc | Chỉ thư viện chuẩn | Chỉ thư viện chuẩn |
| Trình đọc màn hình | Có sẵn nhờ trang web | Chưa có, phải tự làm |

Lý do chính là RAM: khi mở cửa sổ, bản cũ dùng nhiều hơn cả Task Manager, và đã hết cách giảm chừng nào còn WebView2. Đổi lại, S-ware phải tự lo mọi thứ mà trình duyệt vốn làm hộ: chữ, bảng, cuộn, bàn phím.

Các hàm Win32 được khai báo bằng tay thay vì dùng thư viện `windows`, vì một công cụ bảo mật càng ít phụ thuộc càng dễ kiểm tra. JSON, XML và Base64 cũng tự viết, chỉ vừa đủ dùng.

## Mục tiêu hiệu năng

| Chỉ số | Chạy nền | Đang mở giao diện |
|---|---|---|
| Mục tiêu CPU, trung bình trên toàn máy | dưới 0,5% | dưới 1% |
| Đo được | 0,006% | 0,07% |
| Mục tiêu RAM riêng | dưới 20 MB | dưới 40 MB |
| Đo được | 13 MB | 26 MB, vừa xem hết các tab thì khoảng 31 MB |
| Chu kỳ lấy mẫu | 5 giây | 2 giây |

Đo ngày 26/12/2026 trên một máy Windows 11 (bản dựng 26300, 12 luồng CPU, khoảng 260 tiến trình) với mã của v0.6.0, từ 15 đến 20 giây mỗi trường hợp, sau khi lượt kiểm tra chữ ký lúc mới mở đã xong. Lượt này tốn khoảng 4 giây CPU trên một luồng, trong chưa đầy một phút, vì phải xét cả dịch vụ, tác vụ và mục khởi động. Phải đo lại ở mỗi bản.

RAM riêng ở đây là phần thật sự nằm trong RAM (Private Working Set), cũng là con số Task Manager hiển thị. Trên cùng máy, Task Manager dùng khoảng 80 MB.

Cách giữ mục tiêu:

- Kiểm tra chữ ký một lần cho mỗi file, nhớ kết quả theo đường dẫn, kích thước và thời gian sửa.
- Dùng lại vùng nhớ giữa các lần lấy mẫu thay vì cấp phát mới.
- Vẽ bằng CPU thay cho card đồ họa, vì chỉ riêng việc nạp driver đã tốn thêm hàng chục MB. Mỗi lần vẽ mất khoảng 6 ms, và chỉ vẽ khi có số liệu mới hoặc khi bạn thao tác.
- Bảng chỉ vẽ những dòng đang nhìn thấy.
- Đóng cửa sổ thì bỏ luôn phần vẽ. Mỗi 30 đến 75 giây, S-ware trả lại cho Windows phần bộ nhớ đã dùng xong.
- Soi bộ nhớ và kiểm tra chữ ký chạy ở luồng nền, có giới hạn số việc cùng lúc.
- Không ai mở giao diện thì kiểm tra chữ ký ở chế độ nền của Windows, để ứng dụng khác luôn được dùng CPU và ổ đĩa trước. Danh sách dịch vụ cũng được đọc thưa hơn, và phần dành cho giao diện không được tính.

## Cài đặt

Người dùng tự chọn nơi cài, mặc định là Program Files. Dù ở đâu, S-ware cũng nằm trong một thư mục riêng tên `S-ware`. Chỉ Windows và quản trị viên ghi được vào đó, nên bộ cài phải xin quyền quản trị một lần. Nếu không khóa như vậy, mã độc chạy bằng quyền thường sẽ thay được `S-ware.exe`, rồi chờ người dùng cấp quyền quản trị cho bản giả. Bản chạy ngay không có lớp bảo vệ này.

Ngoài Program Files vẫn còn một điểm yếu: thư mục bên ngoài thư mục `S-ware` thường cho mọi chương trình sửa, nên nó có thể bị đổi tên và thay bằng thư mục giả. Bộ cài nói rõ điều này khi người dùng chọn nơi khác. Nó từ chối ổ mạng, ổ USB, ổ không hỗ trợ phân quyền và thư mục đang chứa file khác, vì Windows nạp cả DLL nằm cạnh chương trình.

Bộ cài là cùng một chương trình với `S-ware.exe`, chỉ khác là mở lên thì tự cài. Nhờ vậy không cần thêm công cụ đóng gói nào.

Gỡ cài đặt giữ lại `%LOCALAPPDATA%\S-ware`, vì nhật ký ở đó ghi những gì đã đổi trên máy. File `.exe` đang chạy không tự xóa được, nên một bản sao tạm trong thư mục Temp của Windows làm việc đó. Windows xóa bản sao này ở lần khởi động sau.

## Cửa sổ và khay hệ thống

S-ware tự vẽ toàn bộ cửa sổ bằng Direct2D và DirectWrite, hai thư viện có sẵn trong Windows. Không có thanh tiêu đề riêng, nhưng việc kéo, đổi cỡ, đổ bóng và menu xếp cửa sổ của Windows 11 vẫn do chính Windows lo.

Ô tìm kiếm là ô nhập chữ chuẩn của Windows, nên bộ gõ tiếng Việt dùng được như ở mọi ứng dụng khác.

Bảng xem nhanh ở khay hệ thống vẽ bằng GDI, không nạp Direct2D, để hiện ngay và không tốn thêm RAM khi chạy nền. Nhiệt độ card đồ họa chỉ được hỏi khi bảng đang mở, vì hỏi liên tục có thể đánh thức card rời của máy tính xách tay.

S-ware không mở cổng mạng và không có kết nối nào ra ngoài. Nó chỉ nhận hai thông điệp từ chương trình khác cùng tài khoản: hiện cửa sổ và thoát. Bộ cài cần chúng để thay bản đang chạy.

Chữ lấy từ chương trình khác, như tên tiến trình và dòng lệnh, luôn được làm sạch trước khi vẽ. Ký tự đảo chiều chữ bị thay bằng ký hiệu `�`, để tên file không giả được đuôi.

## Gom tiến trình và kiểm tra máy

Mỗi nhóm bắt đầu từ chương trình mà người dùng hoặc Windows đã mở, gồm mọi tiến trình nó kéo theo. Nhóm được nhớ từ lần đầu nhìn thấy, vì nhiều trình khởi chạy mở ứng dụng rồi thoát ngay. Nhóm mang tên ứng dụng có cửa sổ, nhưng chỉ khi ứng dụng đó cùng người ký với chương trình đứng đầu, để file lạ không mượn được tên của ứng dụng khác.

Mục Kiểm tra máy là các luật chạy ngay trên máy, không phải mô hình ngôn ngữ:

- **Đang làm máy nặng** xét trung bình 5 phút của cả nhóm: CPU từ 5% cả máy, GPU từ 30%, RAM từ 8%, đọc ghi từ 10 MB/s, mạng từ khoảng 5 Mbps. Đo chưa đủ 20 giây thì chưa kết luận.
- **Có thể tắt** chỉ gồm phần mềm đã cài và một danh sách ngắn dịch vụ của Windows mà máy gia đình ít cần. Không bao giờ gợi ý phần lõi, phần mềm bảo vệ, mục đáng ngờ, hay dịch vụ của ứng dụng đang mở.
- **Máy ảo WSL** do dịch vụ của Windows mở, nên tiến trình cha không cho biết ai đang dùng nó. S-ware gọi tên những nhóm đang giữ một `wsl.exe` do Microsoft ký. Bộ nhớ của máy ảo (`vmmemWSL`) không có file để kiểm tra chữ ký, nên chỉ được nhận khi chính `vmwp.exe` của Windows đã mở ra nó. Không thấy ai dùng thì nói là chưa thấy, không đoán. Khi `vmwp.exe` đã thoát thì S-ware ghi là không rõ, và nói cách tắt máy ảo.

## Chăm máy

### Báo khi có mục mới tự chạy

S-ware nhờ Windows báo khi khóa registry, thư mục Startup, danh sách dịch vụ hoặc cây tác vụ thay đổi, nên không phải đọc lại liên tục. Khóa nào chưa có, như khóa `Run` của tài khoản Windows mới, thì S-ware canh khóa mẹ cho tới khi nó xuất hiện. Danh sách đã biết nằm trong `tu-chay.json`, vì vậy mục được thêm lúc S-ware đang tắt vẫn được báo ở lần mở sau. Lần chạy đầu tiên chỉ ghi nhớ, không báo.

Không báo: phần của Windows và phần mềm bảo vệ, mục do chính người dùng vừa bật bằng S-ware, và bản mới của một chương trình đã biết có cùng người ký.

### Nhật ký máy nặng

Một đợt được ghi khi CPU, RAM hoặc ổ đĩa gần đầy hơn 30 giây. Ba chương trình được nêu tên là trung bình của cả đợt, không phải lúc cao nhất. File `may-nang.json` chỉ được ghi khi một đợt bắt đầu và kết thúc, không ghi theo nhịp lấy mẫu.

### Chế độ chơi game

Danh sách chỉ có chương trình của người dùng, không có cửa sổ, và tạm dừng được mà không cần quyền quản trị. Bộ gõ, phần mềm chuột và bàn phím, trình mở game, chống gian lận và WebView2 bị loại ra: tạm dừng chúng làm trễ phím, văng game hoặc đơ cửa sổ của ứng dụng khác. Danh sách đang tạm dừng được ghi vào ổ đĩa trước khi làm, nên S-ware có bị tắt ngang thì lần mở sau vẫn cho chúng chạy lại.

Tạm dừng giải phóng CPU, ổ đĩa và mạng, không trả lại RAM. Giao diện nói rõ điều này.

### Quét file lạ

Quét những thư mục mà chương trình không cần quyền quản trị vẫn ghi được. S-ware xem file chạy được, file có hai đuôi, và file là chương trình nhưng mang đuôi ảnh hoặc tài liệu. Điểm tính bằng cùng bảng luật với các tab khác, nên bộ cài không ký vừa tải về chưa đủ để bị nghi. File `.tmp` không bị xét là giả dạng, vì nhiều bộ cài thật chạy từ file như vậy.

S-ware không mở file chỉ có trên OneDrive, vì làm vậy là bắt máy tải nó về. File bị chọn được đưa vào Thùng rác, không xóa hẳn, và chỉ khi nó chưa đổi từ lúc quét.

### Dọn file thừa

Có năm loại. Ba loại đầu được chọn sẵn, hai loại cuối phải tự chọn vì có cái giá riêng:

| Loại | Nơi | Điều kiện |
|---|---|---|
| File tạm cũ | `Temp` của tài khoản | Hơn 7 ngày |
| Báo cáo lỗi cũ | `CrashDumps`, báo cáo WER đã lưu và đang chờ gửi | Hơn 7 ngày |
| Bộ nhớ đệm đồ họa | DirectX, NVIDIA, AMD, Intel | Hơn 30 ngày |
| Bộ nhớ đệm trình duyệt | Chrome, Edge, Brave, Cốc Cốc, Firefox | Trình duyệt đang đóng |
| Thùng rác | Mọi ổ | Chưa đổi từ lúc quét |

Xóa nhầm thì không lấy lại được, nên phần này thà bỏ sót:

- Chỉ dọn vài thư mục cố định, lấy đường dẫn từ Windows. Giao diện chỉ chọn được tên loại, không đưa được đường dẫn.
- Mỗi mục trong thư mục tạm được xóa trọn vẹn hoặc giữ trọn vẹn. Nó chỉ bị xóa khi mọi thứ bên trong đã cũ hơn 7 ngày, tính cả ngày tạo lẫn ngày sửa, và không file nào đang mở. Có file chỉ đọc, hoặc có chương trình đang đứng trong thư mục đó, thì cũng giữ lại.
- Không đi theo liên kết. Thư mục có liên kết trỏ ra ngoài thì để nguyên. Chính nơi cần dọn, hoặc thư mục chứa nó, bị trỏ sang chỗ khác thì bỏ qua cả nơi đó.
- Thùng rác chỉ được làm trống khi vẫn đúng số file và dung lượng bạn đã xem. Bỏ thêm gì vào sau lúc quét thì phải quét lại.
- Trình duyệt chỉ mất bộ nhớ đệm, và chỉ khi nó đang đóng.
- Không dọn registry và Prefetch, vì việc đó không làm máy nhanh hơn mà có thể gây lỗi.

### Thứ gì chiếm ổ đĩa

S-ware chỉ đọc danh sách thư mục bằng quyền của người dùng. Nó không mở file nào và không có nút xóa: việc biết thứ gì còn cần là của bạn, còn phần dọn an toàn đã có ở tab Quét và dọn.

- **Con số là phần thật sự nằm trên ổ.** File nén và file chỉ có trên OneDrive tính theo chỗ chúng đang chiếm. Một file mang nhiều tên chỉ tính một lần; nếu không, thư mục Windows sẽ trông lớn hơn thật nhiều GB. Ngoài thư mục Windows, chỉ file từ 1 MB mới được dò tên thứ hai.
- **Không đi theo liên kết**, và không liệt kê thư mục chỉ có trên mạng, vì làm vậy là bắt chương trình đồng bộ gọi máy chủ. Ổ mạng không được đo.
- **Ít tốn RAM.** Chỉ thư mục và file từ 10 MB được giữ lại, phần nhỏ hơn gộp thành một con số. Đo ngày 27/12/2026 trên ổ C: có 825.000 file, S-ware lên tới 73 MB trong lúc đo rồi về lại khoảng 35 MB. Lần đầu mất 28 giây, lần sau khoảng 5 giây vì Windows đã nhớ sẵn danh sách.
- **Phần không xem được** là hiệu giữa số Windows báo đã dùng và tổng đo được, gồm điểm khôi phục, dữ liệu của hệ thống file và thư mục cần quyền quản trị. Con số này luôn được hiện để tổng khớp với ổ đĩa.
- **Lời giải thích dựa vào tên và chỗ nằm**, không phải căn cứ để xóa. Thư mục hệ thống chỉ được nhận ra trên ổ chứa Windows, và thư mục `target` chỉ được coi là bản build khi bên trong có `debug` hoặc `release`.

### Tuổi thọ ổ SSD

Mỗi ngày S-ware ghi lại một lần lượng đã ghi và phần trăm hao mòn mà ổ tự báo. Đủ 7 ngày thì tính lượng ghi trung bình của tối đa 30 ngày gần nhất, rồi suy ra ngày hết tuổi thọ. Chưa đủ thì chỉ nói số giờ bật máy còn lại, tính theo cả đời ổ. Đây là ước tính, không phải ngày ổ hỏng: ổ có thể chạy lâu hơn nhiều hoặc hỏng sớm hơn.

### Tắt máy ảo WSL

Tiến trình `vmmemWSL` thuộc về Windows nên không dừng thẳng được, kể cả bằng quyền quản trị. Cách đúng là `wsl --shutdown`, và lệnh này không cần quyền gì. S-ware nêu tên các bản Linux sẽ bị dừng rồi mới chạy lệnh.

Có trường hợp mọi bản Linux đã tắt, `vmwp.exe` cũng đã thoát, mà Windows vẫn giữ RAM của máy ảo. S-ware chờ 15 giây để xem RAM có được trả lại không. Nếu không, nó hỏi thêm một lần rồi khởi động lại dịch vụ WSL bằng quyền quản trị. Vẫn không được thì nói là phải khởi động lại máy, không báo là đã xong.

## Quản lý ứng dụng và dịch vụ

### Phân loại

Mỗi mục thuộc đúng một nhóm. Xét từ trên xuống, dừng ở nhóm đầu tiên khớp.

| Nhóm | Điều kiện | Cho phép |
|---|---|---|
| Chưa rõ nguồn gốc | Không ký, chữ ký hỏng, không kiểm tra được, hoặc là lệnh viết thẳng cho PowerShell, `cmd`, `mshta`... | Dừng, tắt khởi động. Không kết luận là xấu |
| Lõi Windows | Chữ ký Microsoft thật và nằm trong danh sách thiết yếu | Chỉ xem |
| Bảo mật và driver | Phần mềm diệt virus đã đăng ký với Windows, dịch vụ driver | Tắt, sau cảnh báo mạnh |
| Điều khiển từ xa | Chữ ký hợp lệ và thuộc danh sách AnyDesk, TeamViewer, ScreenConnect, Quick Assist... | Dừng, tắt. Luôn hiện nổi bật khi đang chạy |
| Windows, tắt được | Chữ ký Microsoft thật, không thiết yếu | Dừng, tắt, kèm hậu quả |
| Chạy ngầm, ít cần | Chữ ký hợp lệ; trình cập nhật, trình khởi chạy | Dừng, tắt. Có gợi ý tắt |
| Ứng dụng của bạn | Chữ ký hợp lệ, còn lại | Dừng, tắt |

Phần mềm điều khiển từ xa có nhóm riêng vì kẻ lừa đảo hay dùng chính các công cụ hợp pháp này. Chữ ký của chúng luôn hợp lệ, nên câu hỏi đúng là "bạn có tự cài nó không". Nhóm này xét trước nhóm "Windows, tắt được" vì Quick Assist có sẵn trong Windows cũng hay bị lợi dụng.

Một tác vụ có thể chạy nhiều lệnh. S-ware xét từng lệnh và xếp tác vụ theo lệnh đáng chú ý nhất. Nếu chỉ xét lệnh đầu, mã độc chèn thêm lệnh vào tác vụ của Windows sẽ không bị phát hiện.

### Chương trình chạy hộ

`rundll32.exe`, `powershell.exe`, `cmd.exe` và các chương trình tương tự luôn có chữ ký của Microsoft nhưng chạy bất cứ thứ gì được giao. S-ware tìm file được chạy hộ rồi kiểm tra chữ ký của file đó. Nếu không chỉ ra được đúng một file, mục đó thuộc nhóm "Chưa rõ nguồn gốc".

### Ứng dụng Store

Nhiều ứng dụng Store không ký từng file `.exe`. Chữ ký nằm ở `AppxSignature.p7x`, ký cho mã băm của `AppxBlockMap.xml`, và file này ghi mã băm từng khúc 64 KB của mọi file trong gói. S-ware kiểm tra đủ ba bước, nên một file bị thay trong thư mục của gói sẽ không khớp.

Mục khởi động của ứng dụng Store chỉ ghi tên gói. S-ware đọc `AppxManifest.xml` để biết file nào sẽ chạy, rồi kiểm tra file đó như mọi file khác. Bản kê trỏ ra ngoài thư mục của gói thì bỏ qua. Thư mục của gói đổi theo từng phiên bản, nên việc báo mục mới dựa vào tên gói để không báo nhầm sau mỗi lần cập nhật.

### Thao tác

| Đối tượng | Bật và tắt bằng cách nào |
|---|---|
| Mục khởi động | Đổi trạng thái trong `StartupApproved`, giống Task Manager. Không xóa mục |
| Dịch vụ | Gọi trình quản lý dịch vụ của Windows để dừng, chạy, đổi kiểu khởi động |
| Tác vụ theo lịch | Bật hoặc tắt tác vụ. Không xóa |
| Tiến trình | Dừng hoặc tạm dừng, sau khi xác nhận PID vẫn là đúng tiến trình đó |

Quy tắc chung:

- Mọi thao tác phải qua bước xác nhận.
- Công tắc trên từng dòng chỉ đổi sau khi đọc lại trạng thái từ Windows, không đổi ngay lúc bấm. Mục không đổi được có viền chấm và cho biết lý do.
- Trước khi dừng dịch vụ, liệt kê các dịch vụ khác phụ thuộc vào nó.
- Lưu trạng thái cũ trước khi đổi, để hoàn tác được từng mục.
- Chỉ xin quyền quản trị cho thao tác cần tới, không chạy cả ứng dụng bằng quyền quản trị. S-ware mở lại chính nó với đúng các bước cần làm, làm xong thì thoát. Riêng việc [tách gửi và nhận](#lưu-lượng-của-từng-ứng-dụng) thì phần đó chạy tới khi người dùng tắt.
- Trạng thái hiện tại khác với lúc bạn đồng ý thì dừng lại, để không ghi đè thay đổi của chương trình khác.
- Nhật ký hoàn tác nằm trong thư mục của người dùng nên chương trình khác sửa được. Vì vậy hộp xác nhận nêu đúng mục sẽ bị đổi, và hoàn tác cũng không tắt được phần lõi của Windows.
- Chỉ xóa được mục khởi động khi chương trình của nó chắc chắn không còn: đường dẫn ghi đủ, nằm trên ổ gắn trong máy, và không nhờ chương trình khác chạy hộ. Lối tắt trong thư mục Startup thì chưa xóa được, vì đó là xóa file.
- Mục đã xóa khỏi phần chung của máy được chép vào `HKLM\SOFTWARE\S-ware`, nơi chỉ quản trị viên ghi được. Hoàn tác phải khớp với bản chép đó. Nếu chỉ tin vào nhật ký, chương trình khác có thể sửa nhật ký rồi mượn nút Hoàn tác để tự thêm mục khởi động cho mọi tài khoản.
- Phần có quyền quản trị tự xét lại phần lõi trước khi làm. Chương trình khác có mượn S-ware để xin quyền thì cũng không tắt được phần đó.
- Dịch vụ được Windows bảo vệ sẽ từ chối thay đổi. S-ware báo rõ lý do và không tìm cách lách.

### Dịch vụ dùng `svchost.exe`

Nhiều dịch vụ chạy chung trong `svchost.exe`, file này luôn là của Microsoft. S-ware phải đọc `ServiceDll` trong registry rồi kiểm tra chữ ký của DLL đó. Nếu không, một dịch vụ độc hại sẽ trông như của Windows.

Tên và mô tả của dịch vụ do chính nó khai, nên ai cũng đặt được tên giống Windows. Câu giải thích và hình của S-ware chỉ dùng khi file có chữ ký đã đối chiếu với chứng chỉ gốc của Microsoft. Dịch vụ khác thì hiện lời của nó; nếu chữ ký không hợp lệ, câu đó có thêm "Tự giới thiệu".

## Nhận diện mã độc

| Kỹ thuật | Cách nhận ra | Dễ báo nhầm khi |
|---|---|---|
| Dịch vụ, tác vụ ẩn | So danh sách trong registry với danh sách Windows trả về | Dịch vụ vừa bị gỡ, đang chờ khởi động lại |
| Lừa dán lệnh (ClickFix) | Hộp Run mở PowerShell hoặc `mshta` kèm địa chỉ mạng | Người dùng kỹ thuật tự chạy lệnh cài đặt |
| Điểm bám trong registry | IFEO Debugger, Winlogon, AppInit_DLLs, COM của người dùng | Process Explorer thay Task Manager, công cụ gỡ lỗi |
| Phá lớp bảo vệ | Vùng loại trừ của Defender, file hosts | Lập trình viên loại trừ thư mục mã nguồn |
| Đào coin né tránh | CPU, GPU tụt đúng lúc mở Task Manager, lặp lại nhiều lần | Trò chơi tự giảm tải khi mất tiêu điểm |
| DLL giả cạnh ứng dụng thật | Chương trình có ký nạp DLL không ký ở thư mục người dùng | Ứng dụng nhỏ không ký DLL của mình |
| Driver có lỗ hổng | Đối chiếu mã băm, tên gốc, phiên bản và chứng chỉ với danh sách chặn của Microsoft | Công cụ chỉnh quạt, ép xung đời cũ |
| Thay ruột tiến trình | Phần đầu của chương trình trong bộ nhớ khác với file trên đĩa | Ứng dụng vừa tự cập nhật, phần mềm chống sao chép xóa phần đầu |
| Bán băng thông (proxyware) | Tên file của phần mềm đã biết, lưu lượng đều đặn từ chương trình không ký và không mở cửa sổ, hoặc gửi ra gần bằng nhận vào khi người dùng bật tách hai chiều | Ứng dụng đồng bộ, chia sẻ file, VPN |

Vài chi tiết rút ra khi thử trên máy thật:

- Windows cũng giấu vài dịch vụ của chính nó khỏi tài khoản thường, ví dụ `ZTHELPER`. Vì vậy chỉ báo khi file của dịch vụ không phải của Microsoft.
- Khóa registry do phần mềm đã gỡ để lại không phải dịch vụ ẩn. Windows trả lời "không có dịch vụ này" thay vì "không cho xem".
- Vùng loại trừ của Defender và một phần danh sách tác vụ chỉ quản trị viên đọc được. Tab An toàn nói rõ là chưa kiểm tra được, không coi là sạch, và có nút xem nốt hai chỗ này. Khi bấm, một S-ware khác chạy bằng quyền quản trị, chỉ đọc registry, trả kết quả qua [vùng nhớ không tên](#lưu-lượng-của-từng-ứng-dụng) rồi thoát. Kết quả chỉ nằm trong RAM: Windows giấu vùng loại trừ để mã độc không biết chỗ mà núp, nên S-ware không ghi nó ra file.
- Trò chơi giảm tải khi mất tiêu điểm, nên chương trình đang có cửa sổ không bị xét là né Task Manager.

### Driver có lỗ hổng

Danh sách chặn của Microsoft có sẵn trong `System32\CodeIntegrity\driversipolicy.p7b` và được Windows Update cập nhật, nên S-ware không phải tải gì. Luật nào dùng điều kiện mà S-ware chưa kiểm tra được thì bỏ qua, thà thiếu còn hơn báo nhầm. Không đọc được file thì tab An toàn nói rõ là chưa kiểm tra.

### Đọc bộ nhớ của tiến trình khác

- Hỏi mức bảo vệ trước, bằng quyền thấp nhất. Tiến trình được Windows bảo vệ, `lsass.exe` và phần lõi của Windows thì không bao giờ mở để đọc.
- Chỉ đọc địa chỉ và phần đầu (4 KB) của chương trình chính, không đọc dữ liệu của ứng dụng.
- Danh sách DLL lấy từ bản đồ bộ nhớ của nhân, không lấy từ danh sách nằm trong tiến trình, vì mã độc sửa được danh sách đó.
- File đổi sau khi chương trình đã chạy thì không kết luận gì, vì đó thường là bản cập nhật.

### Lưu lượng của từng ứng dụng

Windows đếm sẵn số byte mỗi tiến trình truyền qua mạng để tính pin. Đây là cách duy nhất không cần quyền quản trị, nhưng chỉ có một tổng, không tách gửi với nhận. Đo trên máy thật trong 20 giây, tổng của các tiến trình khớp với card mạng, lệch dưới 1%. Tiến trình của tài khoản khác thì để trống, vì Windows không cho xem.

Người dùng tách được gửi và nhận từ bảng chi tiết. Muốn vậy phải nghe sự kiện mạng của nhân (ETW), và Windows chỉ cho quản trị viên nghe:

- Hỏi quyền quản trị đúng lúc người dùng bật, không hỏi lúc mở S-ware và không nhớ lựa chọn này cho lần sau.
- Một S-ware thứ hai chạy bằng quyền quản trị và chỉ cộng số byte. Nó không đọc nội dung gói tin, và thoát khi người dùng tắt hoặc khi S-ware chính đóng.
- Số đếm đi qua một vùng nhớ không tên do bên quyền thường tạo. Bên quyền quản trị chỉ nhân bản đúng handle đó, nên không ai mượn nó để ghi vào chỗ vốn không ghi được. Nó cũng từ chối nếu bên gọi không phải là cùng file `S-ware.exe`.
- Dữ liệu chạy vòng trong máy không được tính.

Phần mềm bán đường mạng nhận bao nhiêu thì gửi ra gần bấy nhiêu. Tải về, tải lên và đồng bộ đều lệch hẳn về một chiều. Khi chiều nhỏ bằng ít nhất 70% chiều lớn trong hơn 10 phút, và chương trình không có cửa sổ, S-ware ghi một dấu hiệu. VPN cũng có thể như vậy, nên riêng dấu hiệu này chưa đủ để thành đáng ngờ.

### Ổ đĩa của từng ứng dụng

Số byte đọc và ghi mà Windows đếm cho mỗi tiến trình gồm cả đường ống, thiết bị và dữ liệu lấy từ bộ nhớ đệm. Trên một máy thật, phần mềm quay màn hình hiện 950 MB/s trong khi ổ đĩa chỉ bận 3,4%. Số byte thật sự qua ổ đĩa thì Windows chỉ cho quản trị viên xem.

Vì vậy cột Ổ đĩa hiện phần trăm thời gian ổ làm việc cho từng chương trình, suy ra từ số liệu Windows giữ để tính pin. Số liệu này không có trong tài liệu của Microsoft, nên S-ware chỉ dùng nó như một ước tính:

- Đo trên hai ổ NVMe với khối từ 4 KB tới 1 MB, nó tăng từ 1,2 tới 2 đơn vị cho mỗi micro giây ổ làm việc. S-ware lấy mức 2, để thà báo thấp hơn thật. So với số byte thì nó lệch tới 35 lần, nên không đổi ra MB/s. Chưa đo trên ổ cơ.
- Số của một tiến trình không bao giờ cao hơn mức bận thật của ổ đang bận nhất.
- Tiến trình của tài khoản khác hiện dấu "–", vì Windows không cho xem. Nhật ký máy nặng vẫn nêu tên chúng, với phần còn lại của mức bận sau khi trừ các chương trình xem được.

### Phần cứng

Chỉ đọc, và chỉ dùng những gì tài khoản thường được xem. Không có số liệu thì ghi "Không rõ", không coi là tốt.

| Phần | Nguồn | Cảnh báo khi |
|---|---|---|
| Ổ NVMe | Nhật ký sức khỏe do ổ tự ghi | Ổ tự báo hỏng, hết vùng dự phòng, có lỗi dữ liệu, dùng từ 90% tuổi thọ, từ 75 °C. Dùng từ 60%, hoặc dự kiến hết trong một năm, thì ghi "Nên để ý" |
| Ổ SATA, USB | Đánh giá của Windows. Số liệu chi tiết cần quyền quản trị | Windows báo có vấn đề; ổ cơ từ 60 °C |
| Pin | Driver pin | Dung lượng còn dưới 70% so với lúc mới, dưới 40% là hỏng |
| RAM | Bảng của nhà sản xuất mainboard và nhật ký lỗi của Windows | Windows ghi lại lỗi RAM trong 30 ngày |
| Card đồ họa | Driver màn hình | Từ 95 °C, hoặc bị treo từ 3 lần trong 30 ngày |

RAM thường không tự báo lỗi, nên "Tốt" chỉ có nghĩa là Windows chưa ghi lại lỗi nào.

### Kiểm thử

Mỗi luật phải có test cho cả cột "Cách nhận ra" lẫn cột "Dễ báo nhầm khi".

`src/guard.rs` canh các ranh giới an toàn mỗi lần chạy `cargo test`: chỉ vài file được phép xóa, chạy chương trình, ghi registry hoặc dừng tiến trình, không nơi nào được nối mạng, và giao diện không gọi thẳng các việc đó. Nhờ vậy người sửa mã biết ngay trên máy mình, trước cả khi có người đọc lại.

## Giới hạn

- Trình đọc màn hình chưa đọc được nội dung cửa sổ, vì S-ware tự vẽ và chưa cung cấp thông tin cho UI Automation. Hộp xác nhận và ô tìm kiếm là của Windows nên vẫn đọc được.
- S-ware không dùng driver nhân, nên không biết chắc tiến trình nào đang đọc một file cụ thể, ví dụ kho mật khẩu của trình duyệt. Trường hợp này chỉ báo là nghi vấn.
- Mã độc chạy trong nhân có thể che giấu với mọi công cụ chạy ở mức người dùng, gồm cả S-ware.
- Không có quyền quản trị thì một số tiến trình và dịch vụ chỉ hiện một phần thông tin.
