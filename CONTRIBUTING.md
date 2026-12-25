# Đóng góp

**Tiếng Việt** · [English](CONTRIBUTING.en.md)

Cảm ơn bạn đã quan tâm. Bạn có thể viết issue và pull request bằng tiếng Việt hoặc tiếng Anh.

## Trước khi bắt đầu

- Đọc [quy tắc của dự án](CLAUDE.md) và [thiết kế](docs/DESIGN.md).
- Thay đổi lớn thì mở issue để bàn trước.
- Lỗ hổng bảo mật thì làm theo [SECURITY.md](SECURITY.md), không mở issue.

## Nhánh

`main` luôn ở trạng thái build được và chỉ nhận thay đổi qua pull request. Tạo nhánh ngắn hạn từ `main`:

| Tiền tố | Dùng cho |
|---|---|
| `tinh-nang/` | Chức năng mới |
| `sua-loi/` | Sửa lỗi, giảm báo nhầm |
| `tai-lieu/` | Tài liệu |
| `phat-hanh/` | Chuẩn bị một bản phát hành |

Pull request được gộp thành một commit, nhánh tự xóa sau khi gộp.

## Gửi thay đổi

1. Mỗi pull request chỉ làm một việc.
2. Chạy các lệnh kiểm tra trong [CLAUDE.md](CLAUDE.md). Không chạy `go test ./...` trên máy đang dùng, vì một số test sửa cài đặt thật của Windows.
3. Ghi rõ phần nào đã thử trên Windows thật và phần nào chưa.
4. Chờ CI xanh.

## Luật nhận diện mới

Pull request thêm luật phải có:

- Test cho trường hợp phải bắt và trường hợp dễ báo nhầm.
- Tiêu đề và chi tiết để người dùng tự kiểm chứng.
- Điểm trong bảng của README, cả bản tiếng Việt và tiếng Anh.

Không đưa file mã độc vào kho, kể cả khi đã nén có mật khẩu.

## Tài liệu

Bản tiếng Việt là bản chính. Mỗi file `TEN.md` có bản tiếng Anh `TEN.en.md`, sửa bản này thì sửa cả bản kia. Kiểm tra bằng:

```
bash scripts/check-docs.sh
```
