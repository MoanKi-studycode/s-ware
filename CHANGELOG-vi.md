<kbd>[English](CHANGELOG.md)</kbd> <kbd>**Tiếng Việt**</kbd>

# Nhật ký thay đổi

Trình bày theo [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), đánh số theo [Semantic Versioning](https://semver.org/lang/vi/).

## 0.6.1

### Đã sửa

- S-ware và bộ cài không mở được trên máy chưa có thư viện Visual C++ của Microsoft, và Windows báo thiếu `VCRUNTIME140.dll`. Thư viện này giờ nằm sẵn trong file `.exe`, nên không cần cài thêm gì.
- Khi cài bằng winget, winget xin quyền quản trị trước khi chạy bộ cài, nên bộ cài không phải hỏi riêng nữa.

### Chưa thử

- S-ware vẫn chưa được thử trên Windows 10. Nếu bạn dùng Windows 10 và gặp lỗi, hãy [báo cho dự án](https://github.com/MoanKi-studycode/s-ware/issues/new/choose).

## 0.6.0

### Chưa thử

- S-ware mới được thử trên Windows 11, **chưa thử trên Windows 10**. Nếu bạn dùng Windows 10 và gặp lỗi, hãy [báo cho dự án](https://github.com/MoanKi-studycode/s-ware/issues/new/choose).

### Thay đổi so với các bản thử tới v0.5.0-rc.1

- Viết lại toàn bộ bằng Rust và Win32, không còn nhúng trình duyệt. Mở cửa sổ chỉ tốn khoảng 26 MB RAM thay vì 97 MB, và file `.exe` chưa tới 2 MB. Lựa chọn, danh sách tin cậy và nhật ký hoàn tác của bản cũ vẫn dùng tiếp được.
- S-ware không còn kết nối mạng nào. Trước đây WebView2 tự gửi dữ liệu chẩn đoán cho Microsoft.
- Bỏ tham số `--in-url`, vì không còn trang web để mở bằng trình duyệt khác.
- Trình đọc màn hình chưa đọc được nội dung cửa sổ mới.

### Thêm

- Cài và gỡ im lặng bằng `--silent`, để dùng được với winget. Windows vẫn hỏi quyền quản trị.
- Tab Dung lượng cho biết thư mục và file nào chiếm nhiều chỗ nhất trên từng ổ, và những thứ thường thu gọn được kèm cách làm an toàn.
- Tab Dịch vụ cho biết từng dịch vụ làm gì bằng một câu dễ hiểu, kèm hình theo loại việc.
- Ứng dụng Store trong tab Ứng dụng khởi động có biểu tượng, nhà phát hành, và cho biết có đang chạy không.
- Tab An toàn liệt kê những gì đã kiểm tra. Tab Quét và dọn cho biết sẽ xem những chỗ nào và nhớ kết quả lần quét trước.
- Cột Ổ đĩa cho biết ổ phải làm việc bao nhiêu phần trăm thời gian cho từng chương trình. Tab Kiểm tra máy và nhật ký máy nặng cũng dùng số này để nêu tên.
- Ổ SSD còn không quá 40% tuổi thọ, hoặc dự kiến hết trong một năm, được ghi "Nên để ý".
- Xóa mục khởi động trong registry khi chương trình của nó không còn trên máy, và hoàn tác được.
- Nút "Kiểm tra bằng quyền quản trị" để xem nốt vùng loại trừ của Defender và các tác vụ bị giấu.
- Tách riêng tốc độ gửi và nhận của từng chương trình, bật trong bảng chi tiết. Windows hỏi quyền quản trị đúng lúc bật. Khi đang tách, S-ware nhận ra thêm chương trình bán đường mạng của bạn: nó gửi ra gần bằng nhận vào.
- Giao diện bố trí giống Task Manager với mười hai tab: Kiểm tra máy, Quét và dọn, Dung lượng, Tiến trình, Hiệu năng, Ứng dụng khởi động, Tác vụ theo lịch, Chi tiết, Dịch vụ, An toàn, Phần cứng, Đã thay đổi.
- Tab Kiểm tra máy: chương trình nào đang làm máy nặng tính theo trung bình vài phút, dịch vụ và mục khởi động nào tắt được và tắt thì mất gì, cùng kết quả tìm dấu hiệu mã độc. Máy ảo WSL được gọi theo tên ứng dụng đang dùng nó.
- Báo cạnh đồng hồ khi có chương trình tự thêm mình vào mục khởi động, dịch vụ hoặc tác vụ theo lịch, và tắt được ngay từ tab Kiểm tra máy.
- Nhật ký những lúc máy nặng trong 7 ngày: CPU, RAM hay ổ đĩa, lúc nào, và do chương trình nào.
- Chế độ chơi game: tạm dừng các chương trình chạy ngầm bạn chọn, rồi cho chạy lại bằng một nút. Bật tắt được từ khay hệ thống. Thoát S-ware thì mọi thứ cũng chạy lại.
- Tắt nhiều mục một lần trong tab Kiểm tra máy, với một hộp xác nhận và một nút hoàn tác cho cả loạt.
- Tab Quét và dọn: tìm file lạ trong thư mục tạm, tải về, màn hình nền, AppData và các thư mục dùng chung, rồi đưa vào Thùng rác nếu bạn muốn. Dọn file tạm cũ, báo cáo lỗi cũ, bộ nhớ đệm và Thùng rác, luôn giữ lại file còn mới hoặc đang được dùng.
- Đoán ngày ổ SSD hết tuổi thọ, dựa trên lượng ghi mỗi ngày.
- Tắt máy ảo WSL để lấy lại RAM, không cần quyền quản trị. S-ware cho biết bản Linux nào đang chạy trong đó và ứng dụng nào đang dùng. Nếu Linux đã tắt mà Windows vẫn giữ RAM, S-ware nói rõ và thử khởi động lại dịch vụ WSL.
- Tab Tiến trình gom mỗi chương trình với mọi thứ nó kéo theo, cho biết ai đã mở nó. Đổi sang "Theo lúc mở" để xem những gì đã bật lên cùng lúc.
- Tên, biểu tượng, nhà phát hành và phiên bản của từng chương trình. Nhà phát hành lấy từ chữ ký số đã kiểm tra.
- Biểu đồ CPU, từng luồng CPU, RAM, ổ đĩa và mạng trong 60 giây gần nhất.
- Bảng chi tiết: dòng lệnh, chữ ký, tài khoản, quyền quản trị, dịch vụ bên trong, kết nối mạng.
- Xem dịch vụ, tác vụ theo lịch, mục khởi động và bộ kích hoạt WMI.
- Bật, tắt mục khởi động và tác vụ mà không xóa chúng. Dừng, chạy và đổi kiểu khởi động dịch vụ, nêu rõ dịch vụ khác bị dừng theo.
- Công tắc bật tắt ngay trên từng dòng, thứ đang bật và đang tắt nằm ở hai phần riêng. Nhóm, kiểu khởi động và trạng thái có nhãn màu kèm chữ.
- Mục khởi động cho biết ứng dụng lúc này có đang chạy không.
- Tab Đã thay đổi: hoàn tác từng thay đổi về đúng trạng thái cũ, kể cả sau khi khởi động lại máy.
- Chỉ xin quyền quản trị cho đúng thao tác Windows đòi hỏi. Cửa sổ chính không chạy bằng quyền quản trị.
- Bảy nhóm cho mọi mục, kèm giải thích tắt đi có sao không. Phần mềm điều khiển từ xa đang chạy luôn được nhắc.
- Tìm ra file thật được chạy hộ bởi `rundll32.exe`, `powershell.exe`, `cmd.exe` và các chương trình tương tự.
- Đối chiếu file của ứng dụng Store với bản kê đã ký của gói.
- Chấm điểm từng dấu hiệu lạ, kèm lý do và bằng chứng. Bấm tin cậy được, trừ các bằng chứng nặng.
- Tab An toàn: dịch vụ và tác vụ bị giấu, lệnh bị lừa dán vào hộp Run, chương trình gắn vào IFEO, Winlogon, AppInit_DLLs và COM, lớp bảo vệ bị nới lỏng. Chỗ nào chưa kiểm tra được thì nói rõ.
- Nhận ra trình đào coin chạy lâu bằng CPU hoặc GPU, kể cả loại ngừng khi mở Task Manager.
- Nhận ra DLL không ký đặt cạnh ứng dụng có ký, tiến trình bị thay ruột, và driver nằm trong danh sách chặn của Microsoft.
- Tốc độ mạng của từng tiến trình, cổng UDP đang mở, và cảnh báo phần mềm bán đường mạng của bạn.
- Cột GPU theo từng tiến trình.
- Tab Phần cứng: tình trạng ổ đĩa, pin, RAM và card đồ họa, kèm lỗi phần cứng Windows đã ghi trong 30 ngày.
- Dừng, tạm dừng và chạy tiếp chương trình, có hộp xác nhận của Windows. Phần lõi của Windows chỉ xem.
- Giao diện tiếng Việt (mặc định) và tiếng Anh, nền sáng và nền tối. Nút đổi ngôn ngữ và nền ghi thứ đang dùng. Lựa chọn của bạn được giữ lại sau khi thoát.
- Biểu tượng ở khay hệ thống, hiện được phần trăm CPU, RAM hoặc GPU. Bấm vào để mở bảng xem nhanh; bạn chọn được bảng hiện những số nào.
- Cửa sổ liền khối không có thanh tiêu đề riêng, phần đầu luôn cho thấy CPU, RAM, ổ đĩa và mạng.
- Tuổi thọ còn lại của ổ SSD, tính bằng phần trăm.
- Bộ cài có cửa sổ riêng. Bạn chọn được thư mục, bộ cài khóa thư mục đó để chương trình khác không sửa được S-ware, tạo lối tắt trong menu Start và gỡ cài đặt được. Vẫn có bản chạy ngay, không cần cài.
- Lệnh đóng gói `bash scripts/package.sh`: tạo `S-ware.exe` có biểu tượng và thông tin phiên bản, kèm `SHA256SUMS.txt`.
- Máy mô phỏng: `--demo`, thêm `--sach` để bỏ các chương trình lạ.
- Tài liệu thiết kế, lộ trình và quy trình phát hành, bằng tiếng Việt và tiếng Anh.
