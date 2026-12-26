<kbd>[English](SECURITY.md)</kbd> <kbd>**Tiếng Việt**</kbd>

# Bảo mật

## Báo lỗ hổng

**Đừng mở issue công khai cho lỗ hổng.** Hãy gửi qua [báo cáo riêng tư của GitHub](https://github.com/MoanKi-studycode/s-ware/security/advisories/new). Chỉ người quản lý dự án đọc được.

Báo cáo nên có:

- Phiên bản S-ware và phiên bản Windows.
- Các bước tái hiện.
- Kẻ tấn công làm được gì, và cần có sẵn quyền gì.

Dự án còn nhỏ nên chưa hứa được thời hạn trả lời. Lỗ hổng được ưu tiên hơn chức năng mới. Khi có bản vá, tên bạn sẽ được ghi nhận nếu bạn muốn.

## Phiên bản được hỗ trợ

Chưa có bản nào được phát hành. Sau này chỉ bản mới nhất nhận bản vá bảo mật.

## Thế nào là lỗ hổng

Được tính:

- Chương trình khác khiến S-ware thay đổi máy mà người dùng không xác nhận.
- Lợi dụng S-ware để có quyền cao hơn.
- Tên tiến trình, dòng lệnh hoặc nội dung file làm S-ware sập, chạy mã lạ hoặc hiện sai.
- Chương trình giả mạo được S-ware ghi nhận là của Microsoft.
- S-ware gửi dữ liệu ra ngoài khi người dùng chưa bấm.

Không tính là lỗ hổng, hãy [mở issue](https://github.com/MoanKi-studycode/s-ware/issues/new/choose):

- Chương trình an toàn bị báo nhầm.
- Mã độc chưa bị phát hiện, nếu nó không lách qua một lớp xác minh. Xin đừng đính kèm file mã độc; chỉ gửi mã băm SHA-256.

## Phạm vi bảo vệ

S-ware chạy ở mức người dùng và không có driver nhân. Mã độc đã có quyền quản trị hoặc chạy trong nhân có thể che giấu với S-ware. Xem thêm [giới hạn](docs/DESIGN-vi.md#giới-hạn).
