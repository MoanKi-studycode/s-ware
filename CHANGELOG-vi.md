<kbd>[English](CHANGELOG.md)</kbd> <kbd>**Tiếng Việt**</kbd>

# Nhật ký thay đổi

Trình bày theo [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), đánh số theo [Semantic Versioning](https://semver.org/lang/vi/).

## Chưa phát hành

### Thêm

- Giao diện bố trí giống Task Manager với chín tab: Tiến trình, Hiệu năng, Ứng dụng khởi động, Tác vụ theo lịch, Chi tiết, Dịch vụ, An toàn, Phần cứng, Đã thay đổi.
- Tên, biểu tượng, nhà phát hành và phiên bản của từng chương trình. Nhà phát hành lấy từ chữ ký số đã kiểm tra.
- Biểu đồ CPU, từng luồng CPU, RAM, ổ đĩa và mạng trong 60 giây gần nhất.
- Bảng chi tiết: dòng lệnh, chữ ký, tài khoản, quyền quản trị, dịch vụ bên trong, kết nối mạng.
- Xem dịch vụ, tác vụ theo lịch, mục khởi động và bộ kích hoạt WMI.
- Bật, tắt mục khởi động và tác vụ mà không xóa chúng. Dừng, chạy và đổi kiểu khởi động dịch vụ, nêu rõ dịch vụ khác bị dừng theo.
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
- Giao diện tiếng Việt (mặc định) và tiếng Anh, nền sáng và nền tối. Lựa chọn của bạn được giữ lại sau khi thoát. Chạy qua máy chủ nội bộ chỉ nghe `127.0.0.1`.
- Biểu tượng ở khay hệ thống.
- Bộ cài có cửa sổ riêng. Bạn chọn được thư mục, bộ cài khóa thư mục đó để chương trình khác không sửa được S-ware, tạo lối tắt trong menu Start và gỡ cài đặt được. Vẫn có bản chạy ngay, không cần cài.
- Lệnh đóng gói `go run ./scripts/dong-goi`: tạo `S-ware.exe` có biểu tượng và thông tin phiên bản, kèm `SHA256SUMS.txt`.
- Máy mô phỏng: `--demo`, thêm `--sach` để bỏ các chương trình lạ.
- Tài liệu thiết kế, lộ trình và quy trình phát hành, bằng tiếng Việt và tiếng Anh.
