<kbd>[English](ROADMAP.md)</kbd> <kbd>**Tiếng Việt**</kbd>

# Lộ trình

Mỗi bản là một [cột mốc trên GitHub](https://github.com/MoanKi-studycode/s-ware/milestones), việc cụ thể nằm trong các issue của cột mốc đó. Bản sau chỉ bắt đầu khi bản trước đạt điều kiện hoàn thành. Dự án chưa đặt ngày phát hành.

## v0.1.0: Nền móng

- Khung mã, kiểu dữ liệu chung và chế độ mô phỏng `--demo`.
- Tab Tiến trình, Hiệu năng và Chi tiết, bố trí giống Task Manager.
- Xem dịch vụ và mục khởi động, gồm cả DLL bên trong `svchost.exe`, có phân loại.
- Kiểm tra chữ ký, danh mục chữ ký và chứng chỉ gốc của từng file.
- Máy chủ nội bộ chỉ nghe `127.0.0.1`, có phiên và kiểm tra nguồn gọi.
- Giao diện tiếng Việt, nền sáng và nền tối.

**Hoàn thành khi:** chạy được trên Windows 11 thật, đã đo CPU và RAM so với [mục tiêu](DESIGN-vi.md#mục-tiêu-hiệu-năng).

## v0.2.0: Biết rõ nguồn gốc

- Đối chiếu ứng dụng Store với bản kê của gói.
- Xem tác vụ theo lịch.
- Phân loại đủ bảy nhóm trong [thiết kế](DESIGN-vi.md#phân-loại), kèm giải thích có nên tắt không. Bản này chỉ xem, chưa cho thay đổi.

**Hoàn thành khi:** không báo nhầm file hệ thống nào trên một máy Windows 10 và một máy Windows 11 mới cài.

## v0.3.0: Quản lý

- Bật, tắt mục khởi động và tác vụ.
- Dừng, chạy, đổi kiểu khởi động dịch vụ, có báo dịch vụ phụ thuộc.
- Xác nhận trước khi đổi và hoàn tác từng mục.

**Hoàn thành khi:** tắt rồi hoàn tác đưa máy về đúng trạng thái cũ, đã thử trên máy ảo.

## v0.4.0: Nhận diện hành vi lạ

- Chấm điểm và giải thích từng dấu hiệu.
- Bốn luật ưu tiên: dịch vụ và tác vụ ẩn, lừa dán lệnh, điểm bám trong registry, phá lớp bảo vệ.
- Nhận ra đào coin, gồm cả loại dừng khi mở Task Manager.

**Hoàn thành khi:** mỗi luật có test cho trường hợp phải bắt và trường hợp dễ báo nhầm.

## v0.5.0: Đi sâu hơn

- DLL giả cạnh ứng dụng thật, driver có lỗ hổng, soi bộ nhớ.
- Lưu lượng mạng theo ứng dụng, kết nối UDP, nhận ra ứng dụng bán băng thông.
- Tab phần cứng: ổ đĩa, pin, RAM, GPU.
- Giao diện tiếng Anh.
- Cửa sổ liền khối, tab Kiểm tra máy, gom tiến trình theo chương trình đã mở chúng, xem nhanh ở khay hệ thống.
- Báo khi có mục mới tự chạy, nhật ký máy nặng 7 ngày, chế độ chơi game, tắt nhiều mục một lần, đoán ngày ổ SSD hết tuổi thọ.
- Tab Quét và dọn.

## v0.6.0: Nhẹ hơn hẳn

- Viết lại toàn bộ bằng Rust và Win32, bỏ Go và WebView2.
- Không còn máy chủ nội bộ và không có kết nối mạng nào.
- Giữ nguyên mọi chức năng, câu chữ và dữ liệu đã lưu của bản cũ.

**Hoàn thành khi:** số liệu khớp với bản cũ trên cùng một máy, và dùng ít RAM hơn Task Manager.

## v1.0.0: Ổn định

- Ký số cho file `.exe`.
- Đạt mục tiêu hiệu năng, đã thử trên Windows 10 và Windows 11 thật.
- Đưa lên winget.
- Trình đọc màn hình đọc được nội dung cửa sổ.
