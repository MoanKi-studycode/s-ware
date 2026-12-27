<kbd>[English](README.md)</kbd> <kbd>**Tiếng Việt**</kbd>

# S-ware

S-ware là ứng dụng Windows giúp bạn biết máy mình đang chạy những gì, chương trình đó có thật là của hãng nó tự nhận hay không, và tắt bớt những thứ không cần. Ứng dụng cũng cảnh báo hành vi lạ như đào coin, dịch vụ ẩn hay tắt lén lớp bảo vệ của Windows.

S-ware viết bằng Rust và gọi thẳng Win32, không nhúng trình duyệt và không dùng thư viện ngoài. Cả chương trình là một file `.exe` chưa tới 2 MB, và dùng khoảng 26 MB RAM khi mở cửa sổ. Task Manager trên cùng máy dùng khoảng 80 MB.

> [!IMPORTANT]
> v0.6.0 là bản công khai đầu tiên. S-ware mới được thử trên Windows 11, chưa thử trên Windows 10. Tiến độ nằm ở [lộ trình](docs/ROADMAP-vi.md).

## Tải về

Tải từ [trang phát hành](https://github.com/MoanKi-studycode/s-ware/releases/latest):

- `S-ware-Setup.exe` cài S-ware vào thư mục bạn chọn, và gỡ được trong Cài đặt của Windows.
- `S-ware.exe` chạy ngay, không cần cài.

Hai file này chưa có chữ ký số, nên Windows SmartScreen có thể cảnh báo khi bạn mở. Ghi chú phát hành có cách kiểm tra file tải về đúng là được build từ kho mã này.

## Hiện đã có

Giao diện bố trí giống Task Manager, lấy số liệu thật từ máy đang chạy. Mặc định là tiếng Việt, đổi sang tiếng Anh bằng nút **Ngôn ngữ** ở góc dưới bên trái.

| Tab | Cho biết |
|---|---|
| Kiểm tra máy | Chương trình đang làm máy nặng, những thứ tắt được và tắt thì mất gì, dấu hiệu mã độc, mục vừa tự thêm vào khởi động, những lúc máy nặng trong 7 ngày và chế độ chơi game |
| Quét và dọn | File lạ nằm ở những chỗ mã độc hay nấp, và file thừa dọn được. S-ware chỉ liệt kê, bạn chọn rồi mới dọn. Kết quả lần quét trước được nhớ lại |
| Dung lượng | Mỗi ổ đĩa còn bao nhiêu chỗ, thư mục và file nào chiếm nhiều nhất, và những thứ thường thu gọn được kèm cách làm an toàn. Tab này chỉ để xem, không xóa gì |
| Tiến trình | Ứng dụng, tiến trình nền và tiến trình Windows, gom theo chương trình đã mở chúng hoặc theo lúc mở, kèm nhà phát hành lấy từ chữ ký số, CPU, GPU, RAM, phần thời gian ổ đĩa làm việc cho từng chương trình và tốc độ mạng |
| Hiệu năng | Biểu đồ 60 giây của CPU, từng luồng CPU, RAM, từng ổ đĩa và card mạng |
| Ứng dụng khởi động | Mục tự chạy trong registry, thư mục Startup, gói ứng dụng và bộ kích hoạt WMI, có công tắc bật tắt và cho biết ứng dụng có đang chạy không. Mục mà chương trình không còn trên máy thì xóa được |
| Tác vụ theo lịch | Mọi tác vụ, kể cả tác vụ bị ẩn: chạy khi nào, bằng quyền gì, và file thật được chạy |
| Chi tiết | PID, tài khoản, thời gian CPU, luồng, handle, kiến trúc, quyền quản trị |
| Dịch vụ | Mỗi dịch vụ làm gì, trạng thái, kiểu khởi động, nhóm và file thật bên trong `svchost.exe` |
| An toàn | Những dấu hiệu lạ tìm thấy trên máy, kèm lý do, và những chỗ chưa kiểm tra được. Bấm một nút để xem nốt phần cần quyền quản trị |
| Phần cứng | Tình trạng và tuổi thọ còn lại của ổ đĩa, ngày ổ SSD có thể hết tuổi thọ, pin, RAM, card đồ họa, và lỗi phần cứng Windows ghi lại trong 30 ngày |
| Đã thay đổi | Những gì bạn đã bật, tắt hoặc đổi, và nút hoàn tác cho từng thay đổi |

Mỗi mục thuộc một trong [bảy nhóm](docs/DESIGN-vi.md#phân-loại), kèm giải thích tắt đi có sao không. Phần mềm điều khiển từ xa đang chạy luôn được nhắc ở đầu cửa sổ.

Bấm biểu tượng ở khay hệ thống để xem nhanh CPU, RAM, GPU, nhiệt độ, ổ đĩa và mạng. Bấm chuột phải để chọn bảng này hiện những số nào, và cho biểu tượng hiện phần trăm CPU, RAM hoặc GPU.

Khi có chương trình tự thêm mình vào mục khởi động, dịch vụ hoặc tác vụ, S-ware báo ngay cạnh đồng hồ. Tắt thông báo này trong tab Kiểm tra máy.

Chọn một dòng để xem dòng lệnh, chữ ký, phiên bản, kết nối mạng và chương trình đã mở nó. Mọi thao tác đều phải qua hộp xác nhận của Windows.

Bật, tắt mục khởi động dùng đúng cơ chế của Task Manager nên không xóa gì. Phần lõi của Windows chỉ xem. S-ware lưu trạng thái cũ vào `%LOCALAPPDATA%\S-ware\thay-doi.json` trước khi thay đổi, nên vẫn hoàn tác được sau khi khởi động lại máy.

## S-ware làm gì

- **Xem** mọi tiến trình, dịch vụ, tác vụ theo lịch và mục khởi động trong một chỗ, chia theo nhóm dễ hiểu.
- **Xác minh** nguồn gốc từng chương trình bằng chữ ký số, không dựa vào tên hay biểu tượng.
- **Cảnh báo** khi có dấu hiệu lạ, kèm lý do cụ thể để bạn tự kiểm chứng.
- **Quản lý**: dừng, chạy, bật, tắt dịch vụ và mục khởi động, có nút hoàn tác.

S-ware không thay thế phần mềm diệt virus. Hãy để Microsoft Defender hoặc phần mềm bạn đang dùng tiếp tục chạy.

## Nguyên tắc

1. Báo nhầm file hệ thống là lỗi nặng. Không kiểm tra được thì ghi "chưa rõ", không kết luận là xấu.
2. S-ware không tự dừng, xóa hay sửa gì. Mọi thay đổi đều do bạn bấm.
3. S-ware không gửi gì ra Internet nếu bạn chưa bấm, và không mở cổng mạng nào.
4. Nhẹ máy: việc nặng chạy ở luồng nền, vòng lấy mẫu không chờ đĩa hay mạng.

## Các lớp xác minh

Một chương trình giả mạo phải qua được tất cả các lớp, không chỉ một lớp.

| Lớp | Kiểm tra |
|---|---|
| Chữ ký số | File có được ký không, có bị sửa sau khi ký không, kể cả chữ ký nằm trong danh mục của Windows |
| Chứng chỉ gốc | Chuỗi chứng chỉ có dẫn về đúng gốc của Microsoft không. Tên "Microsoft" trong chứng chỉ không được tính |
| Vị trí | File hệ thống có nằm đúng thư mục hệ thống không. Đường dẫn lấy từ Windows, không lấy từ biến môi trường |
| Tiến trình cha và dòng lệnh | Ai đã mở chương trình này, với tham số gì |
| Gói Store | Nội dung ứng dụng Store có khớp với bản kê của gói không |
| Bộ nhớ | Phần đang chạy có khớp với file trên đĩa không |

## Cách chấm điểm

Mỗi dấu hiệu cộng một số điểm. Tổng điểm quyết định mức hiển thị:

| Tổng điểm | Mức |
|---|---|
| Dưới 35 | Bình thường |
| 35 đến 69 | Đáng ngờ |
| Từ 70 | Nguy hiểm |

Bảng dưới là điểm đang dùng trong mã. Điểm sẽ được chỉnh khi có thêm kết quả từ máy thật. Một dấu hiệu yếu đứng riêng luôn dưới 35. Cột "Cứng" là bằng chứng không mất đi khi bạn bấm "tin cậy".

| Dấu hiệu | Điểm | Cứng |
|---|---:|:---:|
| Không có chữ ký, hoặc chữ ký không được Windows tin | 10 | |
| Chạy từ thư mục tạm hoặc thư mục tải về | 15 | |
| Được chạy thay cho chương trình khác, nhưng có chữ ký hoặc không kiểm tra được | 20 | |
| Chương trình không ký truyền dữ liệu đều đặn hơn 10 phút mà không có cửa sổ | 20 | |
| Chương trình không ký dùng nhiều CPU hoặc GPU hơn 5 phút mà không có cửa sổ | 25 | |
| File chạy không ký nằm ngay trong thư mục dữ liệu như `AppData\Roaming` | 25 | |
| File chạy không ký bị đặt ẩn, nằm trong thư mục người dùng | 25 | |
| Chương trình không có cửa sổ gửi ra gần bằng nhận vào hơn 10 phút, chỉ xét khi bạn bật tách gửi và nhận | 25 | |
| CPU hoặc GPU tụt ngay khi mở Task Manager, hai lần liên tiếp | 30 | |
| Đăng ký COM của người dùng trỏ tới file không ký | 30 | |
| Ứng dụng có chữ ký nạp DLL không ký nằm cạnh nó, trong thư mục người dùng | 30 | |
| Phần mềm bán đường mạng của bạn (proxyware), nhận ra theo tên file | 40 | |
| Mục tự chạy tải mã từ mạng hoặc che nội dung lệnh | 45 | |
| Tắt Defender, loại trừ vùng quá rộng, hoặc chặn trang bảo mật trong file hosts | 50 | |
| Chương trình lạ gắn vào IFEO, Winlogon, AppInit_DLLs hoặc đè lên COM của Windows | 50 | |
| Tên file có ký tự đảo chiều chữ, hoặc hai đuôi như `.pdf.exe` | 50 | |
| Driver nằm trong danh sách chặn của Microsoft | 50 | Có |
| Hộp Run đã chạy lệnh tải mã từ mạng | 60 | |
| File là chương trình nhưng mang đuôi ảnh hoặc tài liệu | 60 | |
| Dịch vụ hoặc tác vụ có trong registry nhưng Windows không liệt kê | 60 | Có |
| Chữ ký hỏng: file đã bị sửa sau khi ký, hoặc chứng chỉ bị thu hồi | 70 | Có |
| Phần đang chạy không khớp với file trên đĩa | 70 | Có |
| Mang tên file hệ thống nhưng không phải của Microsoft | 80 | Có |

## Chạy từ mã nguồn

Cần Windows và [Rust](https://rustup.rs/) bản ổn định, kèm công cụ build C++ của Visual Studio mà rustup hướng dẫn cài. Lệnh đóng gói chạy trong Git Bash.

```
cargo run --release
bash scripts/package.sh
```

Lệnh đầu chạy S-ware ngay trên máy bạn. Lệnh sau tạo `dist/S-ware-Setup.exe` để cài S-ware, và `dist/S-ware.exe` để chạy ngay không cần cài, kèm mã băm. Khi đang chạy, S-ware nằm ở khay hệ thống cạnh đồng hồ.

Người phát triển có thể chạy `cargo run -- --demo` để thử giao diện với dữ liệu giả, không chạm vào máy thật.

## Tài liệu

| Tài liệu | Nội dung |
|---|---|
| [Thiết kế](docs/DESIGN-vi.md) | Lý do chọn Rust, mục tiêu hiệu năng, cách phân loại và quản lý ứng dụng |
| [Lộ trình](docs/ROADMAP-vi.md) | Các bản sẽ phát hành và việc của từng bản |
| [Phát hành](docs/RELEASING-vi.md) | Quy trình ra bản mới |
| [Đóng góp](CONTRIBUTING-vi.md) | Cách tạo nhánh, gửi thay đổi, viết luật mới |
| [Bảo mật](SECURITY-vi.md) | Cách báo lỗ hổng |
| [Nhật ký thay đổi](CHANGELOG-vi.md) | Thay đổi theo từng bản |

## Giới hạn đã biết

S-ware tự vẽ mọi thứ trong cửa sổ, nên trình đọc màn hình chưa đọc được nội dung. Bàn phím thì dùng được. Xem thêm [giới hạn](docs/DESIGN-vi.md#giới-hạn).

## Giấy phép

[MIT](LICENSE)
