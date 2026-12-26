<kbd>[English](CONTRIBUTING.md)</kbd> <kbd>**Tiếng Việt**</kbd>

# Đóng góp

Cảm ơn bạn đã quan tâm. Bạn có thể viết issue và pull request bằng tiếng Việt hoặc tiếng Anh.

## Trước khi bắt đầu

- Đọc [quy tắc của dự án](CLAUDE.md) và [thiết kế](docs/DESIGN-vi.md).
- Thay đổi lớn thì mở issue để bàn trước.
- Lỗ hổng bảo mật thì làm theo [SECURITY-vi.md](SECURITY-vi.md), không mở issue.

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
2. Chạy `bash scripts/check.sh` trong Git Bash. Lệnh này kiểm tra tài liệu, định dạng, lỗi thường gặp và test, giống CI. `src/guard.rs` báo lỗi nghĩa là thay đổi của bạn chạm vào một ranh giới an toàn: hãy giải thích trong pull request vì sao cần vậy. Đừng chạy các test được đánh dấu `#[ignore]` trên máy đang dùng, vì chúng sửa cài đặt thật của Windows.
3. Ghi rõ phần nào đã thử trên Windows thật và phần nào chưa.
4. Viết mô tả bằng một thứ tiếng, Việt hoặc Anh. Muốn dùng mẫu tiếng Việt, thêm `?expand=1&template=vi.md` vào cuối địa chỉ trang tạo pull request.
5. Chờ CI xanh.

## Luật nhận diện mới

Pull request thêm luật phải có:

- Test cho trường hợp phải bắt và trường hợp dễ báo nhầm.
- Tiêu đề và chi tiết để người dùng tự kiểm chứng.
- Điểm trong bảng của README, cả bản tiếng Việt và tiếng Anh.

Không đưa file mã độc vào kho, kể cả khi đã nén có mật khẩu.

## Tài liệu

Mỗi ngôn ngữ một file riêng: `TEN.md` là tiếng Anh, `TEN-vi.md` là tiếng Việt. Không trộn hai thứ tiếng trong một file. Bản tiếng Việt là bản gốc, sửa bản này thì sửa cả bản kia. Kiểm tra bằng:

```
bash scripts/check-docs.sh
```
