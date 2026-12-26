<kbd>[English](RELEASING.md)</kbd> <kbd>**Tiếng Việt**</kbd>

# Phát hành

Chưa có bản nào được phát hành. Việc build và tạo bản nháp do `.github/workflows/release.yml` tự làm, còn bấm phát hành luôn là việc của người.

## Đánh số

Theo [Semantic Versioning](https://semver.org/lang/vi/): `vCHÍNH.PHỤ.VÁ`.

| Thay đổi | Ví dụ |
|---|---|
| Bản thử trước khi ra chính thức | `v0.1.0-rc.1` |
| Thêm chức năng | `v0.1.0` lên `v0.2.0` |
| Chỉ sửa lỗi hoặc giảm báo nhầm | `v0.2.0` lên `v0.2.1` |
| Đủ ổn định để khuyên dùng hằng ngày | `v1.0.0` |

Số phiên bản chỉ nằm ở `internal/server/server.go`, và phải khớp với tag, trừ phần `-rc.1` của bản thử. Tag không khớp sẽ bị từ chối. Lệnh đóng gói tự chép số này vào phần thông tin của file `.exe`.

## Mỗi bản gồm gì

| File | Để làm gì |
|---|---|
| `S-ware-Setup.exe` | Cài S-ware vào thư mục bạn chọn, có lối tắt trong menu Start và gỡ cài đặt được |
| `S-ware.exe` | Bản chạy ngay, không cần cài đặt |
| `SHA256SUMS.txt` | Mã băm để kiểm tra file tải về |
| Chứng nhận nguồn gốc của GitHub | Chứng minh file được build từ đúng mã trong kho này |
| Ghi chú phát hành | Viết bằng tiếng Anh, dòng đầu có liên kết tới nhật ký thay đổi tiếng Việt |

File `.exe` chỉ được build trên GitHub Actions từ tag, không tải lên từ máy cá nhân. Để thử trước trên máy mình, chạy `go run ./scripts/dong-goi`; kết quả nằm trong thư mục `dist`.

## Các bước

1. Đóng hết issue trong cột mốc, hoặc chuyển sang bản sau.
2. Tạo nhánh `phat-hanh/vX.Y.Z`, sửa số phiên bản và [CHANGELOG](../CHANGELOG-vi.md), rồi gộp vào `main` qua pull request.
3. Tạo tag bản thử `vX.Y.Z-rc.1`. GitHub Actions kiểm tra tag nằm trên `main`, chạy đủ test, build rồi tạo bản nháp.
4. Tải bản thử về, làm hết danh sách kiểm tra bên dưới trên Windows thật.
5. Có lỗi thì sửa và ra `rc.2`. Không có lỗi thì tạo tag `vX.Y.Z`.
6. Đọc lại bản nháp, rồi bấm phát hành.

## Danh sách kiểm tra

- [ ] CI xanh trên `main`.
- [ ] Mã băm của file tải về khớp `SHA256SUMS.txt`.
- [ ] Mở được trên Windows 10 và Windows 11, bằng tài khoản thường và tài khoản quản trị.
- [ ] Không có file hệ thống nào bị báo đáng ngờ.
- [ ] Tắt rồi hoàn tác một mục khởi động và một dịch vụ (từ v0.3.0).
- [ ] Cài, cài đè lên, rồi gỡ trong Cài đặt của Windows.
- [ ] CPU và RAM trong [mục tiêu](DESIGN-vi.md#mục-tiêu-hiệu-năng).
- [ ] Đã quét bằng Microsoft Defender. Nếu bị báo nhầm thì gửi file cho Microsoft xem xét trước khi phát hành.

## Ký số

Trước khi được ký, Windows SmartScreen có thể cảnh báo khi mở file. Ghi chú phát hành phải nói rõ điều này và hướng dẫn kiểm tra mã băm.

Hướng đi dự kiến là nộp đơn cho [SignPath Foundation](https://signpath.org/), nơi ký miễn phí cho dự án mã nguồn mở được duyệt. Việc ký là điều kiện của v1.0.0.

## Khi bản đã phát hành có lỗi

- Không sửa hay dời tag đã phát hành. Ra bản vá mới, ví dụ `v0.2.1`.
- Lỗi làm hỏng máy hoặc là lỗ hổng: ghi cảnh báo lên đầu bản cũ và gỡ file `.exe` của bản đó.
- Ghi rõ nguyên nhân trong [CHANGELOG](../CHANGELOG-vi.md).
