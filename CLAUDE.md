# S-ware

Ứng dụng Windows theo dõi tiến trình, mục khởi động và phần cứng, xác minh nguồn gốc từng chương trình và cảnh báo hành vi lạ (đào coin, AI chạy ngầm, quét dữ liệu, chèn mã). Rust thuần, gọi thẳng Win32 API, tự vẽ giao diện bằng Direct2D, không dùng thư viện ngoài.

Cách chấm điểm và các lớp xác minh nằm trong `README-vi.md`. Đọc trước khi sửa luật.

## Ưu tiên của dự án

1. Nhận diện đúng ứng dụng Windows. Báo nhầm file hệ thống là lỗi nặng.
2. Kẻ giả mạo phải qua được mọi lớp xác minh, không chỉ một lớp.
3. Nhẹ máy: vòng lấy mẫu không được chờ đĩa hoặc mạng. RAM khi mở cửa sổ phải thấp hơn hẳn Task Manager.
4. Giao diện dễ nhìn, câu chữ đời thường. Mặc định tiếng Việt, có bản tiếng Anh.

## Lệnh

```
cargo run --release                          # bản thật, chạy trên máy này
cargo run -- --demo                          # máy mô phỏng, có chương trình lạ; chỉ để thử giao diện
cargo run -- --demo --sach                   # máy mô phỏng, không có chương trình lạ
cargo test                                   # test an toàn, chạy sau mỗi thay đổi
bash scripts/check.sh                        # tài liệu, định dạng, clippy và test trong một lệnh; chạy trước khi đẩy lên
cargo fmt --check
cargo clippy --all-targets -- -D warnings
bash scripts/check-docs.sh                   # tài liệu hai thứ tiếng có khớp nhau không
bash scripts/package.sh                      # đóng gói vào dist: S-ware.exe, S-ware-Setup.exe và SHA256SUMS.txt
bash scripts/winget.sh                       # viết manifest của winget vào dist/winget, chạy sau package.sh
```

- Cần Rust bản ổn định mới cho `x86_64-pc-windows-msvc` (đã thử với 1.100). Chỉ build và chạy được trên Windows.
- Thoát S-ware ở khay hệ thống trước khi chạy bản mới (trừ `--demo`). Nếu không, bản mới chỉ gọi cửa sổ của bản cũ rồi thoát.
- Bộ cài là cùng một chương trình, build với biến `SWARE_SETUP=1`. Mở lên thì hỏi nơi cài, trừ khi nó đang chạy từ chỗ đã cài.

### Test chạm vào máy thật

`cargo test` chỉ phân tích dữ liệu và đọc vài file của Windows, chạy được thoải mái. Các test trong `src/win/live.rs` và `live_install` thì đổi Windows thật: sửa dịch vụ, tác vụ, mục khởi động, bộ nhớ của tiến trình con, xóa sạch Thùng rác, cài rồi gỡ S-ware. Chúng mang `#[ignore]` và tự dừng khi không ở trên máy ảo của GitHub. **Không chạy chúng, và không đặt biến `GITHUB_ACTIONS`, trên máy đang dùng.** Test mới có đổi gì trên máy thì gọi `on_ci()` ở dòng đầu.

Test giả chữ ký Microsoft (thêm một chứng chỉ gốc giả vào kho chứng chỉ) chưa có. Khi viết, chỉ cho chạy khi có biến `SWARE_SAMPLES`, và không bao giờ đặt biến này trên máy đang dùng. Các file mẫu không có trong kho mã.

## Cấu trúc

| Nơi | Việc |
|---|---|
| `build.rs` | Biểu tượng, thông tin phiên bản và manifest của `.exe`; số phiên bản lấy từ `Cargo.toml` |
| `src/main.rs` | Tham số dòng lệnh, một bản duy nhất, nối các phần với nhau |
| `src/model.rs` | Kiểu dữ liệu chung |
| `src/json.rs`, `src/codec.rs`, `src/sha.rs` | JSON, Base64, hex, SHA-256 viết tay, vì thư viện chuẩn không có |
| `src/guard.rs` | Test canh ranh giới an toàn: file nào được xóa, chạy chương trình, ghi registry; không nối mạng; không phụ thuộc |
| `src/engine` | Lịch sử và chấm điểm. Không gọi hệ điều hành |
| `src/engine/rules.rs` | Bảy nhóm phân loại |
| `src/engine/signs.rs` | Bảng điểm (`RULES`) và luật tĩnh: tên, đường dẫn, dòng lệnh, chữ ký, chỗ bám |
| `src/engine/behavior.rs` | Luật hành vi theo thời gian: bận kéo dài, né Task Manager |
| `src/engine/health.rs` | Ngưỡng cảnh báo và đánh giá phần cứng |
| `src/engine/family.rs` | Gom tiến trình thành nhóm theo chương trình đã mở chúng |
| `src/engine/checkup.rs` | Mức dùng trung bình, thứ đang làm máy nặng, thứ tắt được |
| `src/engine/autorun.rs`, `slow.rs`, `game.rs`, `wear.rs` | Mục tự chạy mới, đợt máy nặng, thứ tạm dừng được khi chơi game, tuổi thọ ổ SSD |
| `src/engine/places.rs` | Nhận ra thư mục quen để giải thích nó là gì; câu chữ nằm ở khóa `place.` |
| `src/app` | Phần giữa: nhớ, hỏi lại rồi mới làm |
| `src/app/source.rs` | Trait `Source`: máy thật hoặc máy mô phỏng |
| `src/app/act.rs` | Mọi việc làm thay đổi máy |
| `src/app/lists.rs` | Danh sách cho từng tab, đã xếp nhóm và chấm điểm |
| `src/app/store.rs`, `history.rs`, `logs.rs`, `trust.rs`, `autorun.rs` | Các file S-ware tự lưu |
| `src/app/game.rs`, `clean.rs`, `linux.rs` | Chế độ chơi game, quét và dọn, tắt máy ảo WSL |
| `src/ui/mod.rs` | Trạng thái giao diện, chuột, bàn phím, các nút dùng chung |
| `src/ui/window.rs` | Cửa sổ chính, hộp xác nhận, vòng nhận thông điệp |
| `src/ui/d2d.rs`, `theme.rs`, `fmt.rs` | Vẽ, màu, đổi số thành chữ |
| `src/ui/shell.rs` | Đầu cửa sổ, thanh bên, thanh lệnh |
| `src/ui/grid.rs`, `lines.rs`, `pane.rs` | Bảng, từng dòng của bảng, bảng chi tiết bên phải |
| `src/ui/svc.rs` | Mỗi dịch vụ làm gì và hình của nó; câu chữ nằm ở khóa `does.` |
| `src/ui/check.rs`, `perf.rs`, `sweep.rs` | Tab Kiểm tra máy, Hiệu năng, Quét và dọn |
| `src/ui/space.rs` | Tab Dung lượng |
| `src/ui/tray.rs` | Khay hệ thống và bảng xem nhanh |
| `src/ui/setup.rs` | Cửa sổ của bộ cài |
| `src/win/ffi.rs` | Khai báo hàm Windows, và test kích thước struct |
| `src/win/sys.rs` | Thư mục hệ thống, đường dẫn thiết bị (`Drives`), chạy công cụ của Windows (`run`) |
| `src/win/machine.rs` | Các luồng nền và việc chụp toàn máy (`Sampler`) |
| `src/win/procs.rs`, `detail.rs`, `window.rs` | Tiến trình, dòng lệnh, kết nối, cửa sổ và biểu tượng |
| `src/win/identity.rs`, `der.rs`, `package.rs` | Chữ ký, chứng chỉ gốc, gói Store |
| `src/win/startup.rs`, `services.rs`, `tasks.rs`, `paths.rs` | Mục khởi động, dịch vụ, tác vụ, tìm file thật trong dòng lệnh |
| `src/win/change.rs` | Bật, tắt, đổi kiểu khởi động, xin quyền quản trị cho từng việc |
| `src/win/posture.rs`, `deep.rs`, `blocklist.rs` | Chỗ mã độc hay bám, soi tiến trình, driver bị Microsoft chặn |
| `src/win/perf.rs`, `hw.rs` | Số liệu hiệu năng, tình trạng phần cứng |
| `src/win/watch.rs`, `clean.rs`, `linux.rs`, `install.rs` | Báo mục tự chạy mới, dọn và quét, WSL, cài và gỡ |
| `src/win/space.rs` | Đo thư mục và file chiếm bao nhiêu chỗ trên ổ |
| `src/win/share.rs` | Vùng nhớ chung để S-ware có quyền quản trị trả kết quả về |
| `src/win/traffic.rs` | Tách byte gửi và nhận bằng ETW, phần có quyền quản trị chạy tới khi người dùng tắt |
| `src/win/com.rs`, `xml.rs`, `reg.rs` | COM và WMI, XML, registry |
| `src/win/live.rs` | Test chạm vào Windows thật |
| `src/lang/vi.txt`, `src/lang/en.txt` | Mọi câu chữ |
| `src/demo.rs` | Máy mô phỏng |
| `scripts/package.sh`, `scripts/winget.sh`, `scripts/release-notes.sh` | Đóng gói, manifest của winget, ghi chú phát hành |

Luồng dữ liệu: `Source::sample()` → `Engine::feed()` → `App::state()` → `window::new_state()` báo cửa sổ vẽ lại. Lấy mẫu mỗi 2 giây khi giao diện mở, 5 giây khi chạy nền.

Thêm phương thức vào `Source` thì phải viết ở cả `src/win/machine.rs` và `src/demo.rs`.

Mọi thứ thuộc giao diện (cửa sổ, khay, bộ cài) chạy ở luồng chính. Việc chậm thì giao cho `ui.work` hoặc `ui.act`; kết quả quay về luồng chính. Mỗi lần vẽ là vẽ lại từ trạng thái, và nút nào được vẽ thì tự ghi vùng bấm của nó.

## Quy tắc bắt buộc

**Nhận diện**
- Chỉ coi là Microsoft khi `sig.microsoft` đúng. Không so tên nhà phát hành: ai cũng đặt được tên "Microsoft" trong chứng chỉ.
- Tên và công ty trong file (`FileInfo`: `title`, `company`) do file tự khai. Chỉ dùng làm tên hiển thị khi chữ ký hợp lệ.
- Lấy thư mục hệ thống từ `SYS_DIR` hoặc registry HKLM. Không dùng biến môi trường, vì người dùng thường sửa được.
- Kiểm tra file có nằm trong thư mục Windows bằng `in_system` với đường dẫn thiết bị (`\Device\...`). Không so `C:\Windows`, vì người dùng thường gán lại được ổ `C:` trong phiên của mình.
- Không kiểm tra được thì ghi `unknown`, không kết luận là xấu.
- Mục chạy qua `rundll32.exe`, `powershell.exe`... phải xét file được chạy hộ (`paths.rs`), vì trình chạy hộ luôn có chữ ký Microsoft.

**Chấm điểm**
- Mỗi dấu hiệu cần tiêu đề và chi tiết cụ thể để người dùng tự kiểm chứng.
- Một dấu hiệu yếu đứng riêng không được vượt ngưỡng "đáng ngờ" (35).
- Đặt `hard: true` cho bằng chứng mà việc bấm "tin cậy" không được xóa.
- Luật mới cần test cho cả trường hợp phải bắt và trường hợp dễ báo nhầm. Đổi điểm thì sửa bảng trong README cả hai thứ tiếng; có test so bảng đó với mã.

**An toàn của chính S-ware**
- Không đọc bộ nhớ của tiến trình `protected`, nhất là `lsass.exe`.
- S-ware không tự dừng, xóa hay sửa gì. Mọi hành động do người dùng bấm.
- Hàm Windows khai báo bằng `dll!`, và Windows chỉ được tìm các DLL đó trong System32 (cờ liên kết trong `build.rs`). Chạy công cụ Windows bằng `run()`, vì hàm này dùng đường dẫn tuyệt đối và môi trường sạch.
- Dừng tiến trình phải qua `open_exact`, để không dừng nhầm khi PID được cấp lại.
- Hành động có tác động phải nằm trong `src/app` và hỏi người dùng qua `ask` trước khi làm. Giao diện không gọi thẳng `src/win` để đổi máy.
- Không mở cổng mạng, không nhận lệnh từ chương trình khác, ngoài hai thông điệp của lớp cửa sổ `SwareTray`: hiện cửa sổ và thoát. Bộ cài của mọi phiên bản dùng chúng nên không được đổi.
- Không gửi gì ra Internet nếu người dùng chưa bấm.
- Không thêm driver nhân.
- `src/guard.rs` hỏng thì xem lại thay đổi trước. Chỉ thêm file vào danh sách ở đó khi nơi mới thật sự cần quyền đó và đã qua `ask`.
- Phần dọn dẹp thà bỏ sót còn hơn xóa nhầm: không chắc (chỉ đọc, đang mở, liên kết, không đủ quyền) thì giữ lại cả thư mục.

**Mã**
- Chỉ dùng thư viện chuẩn của Rust. Hỏi trước khi thêm phụ thuộc.
- Hàm Windows có thể không tồn tại thì tìm lúc chạy; khai báo thẳng sẽ làm S-ware không mở được.
- Struct truyền cho Win32 cần kiểm tra kích thước trong `struct_sizes`.
- Việc nặng (chữ ký, soi bộ nhớ) chạy ở luồng nền, không nằm trong `sample()`.
- Handle, khóa registry và đối tượng COM phải nằm trong kiểu tự đóng (`Handle`, `Key`, `Com`...).
- Chú thích trong mã bằng tiếng Việt, giải thích lý do thay vì kể lại đoạn mã.

**Giao diện**
- Tên tiến trình và dòng lệnh là dữ liệu không đáng tin. Chữ chỉ lên màn hình qua `Canvas`, nơi ký tự đảo chiều và ký tự điều khiển đã được thay.
- Màu lấy từ `theme.rs`. Kiểm tra cả nền sáng và nền tối.
- Không báo trạng thái chỉ bằng màu, luôn kèm chữ.
- Mọi câu chữ nằm trong `src/lang/vi.txt` và `src/lang/en.txt`. Thêm câu nào thì thêm ở cả hai; test báo ngay khi hai file lệch nhau hoặc mã gọi một câu không có. Khóa đuôi `.one` dùng khi số là 1.
- Bảng chỉ vẽ những dòng đang nhìn thấy.
- Lưu lựa chọn của người dùng bằng `Prefs`.
- Bảng xem nhanh ở khay vẽ bằng GDI, không nạp Direct2D, để lúc chạy nền tốn ít RAM.

## Tình trạng

**Đã xong phần mã tới v0.6.0**, bản viết lại từ Go và WebView2 sang Rust và Win32. Đã có: mười hai tab trên dữ liệu thật, chấm điểm, chữ ký số, gói Store, bảy nhóm, xem dịch vụ, tác vụ, mục khởi động và bộ kích hoạt WMI, DLL giả, driver có lỗ hổng, lưu lượng mạng, sức khỏe phần cứng, tiếng Anh, dừng và tạm dừng, bật tắt và hoàn tác, báo mục mới tự chạy, nhật ký máy nặng, chế độ chơi game, quét file lạ và dọn máy, xem thứ gì chiếm ổ đĩa, khay hệ thống, bộ cài, máy mô phỏng. Chưa có: hỗ trợ trình đọc màn hình, tìm tiến trình ẩn, kiểm tra hàm bị móc, nút "Lưu báo cáo chẩn đoán".

- Việc của từng bản nằm trong `docs/ROADMAP-vi.md`, quyết định và lý do nằm trong `docs/DESIGN-vi.md`.
- Số phiên bản chỉ nằm ở `Cargo.toml`.

## Kho mã

- Kho công khai: `MoanKi-studycode/s-ware`. `main` chỉ nhận thay đổi qua pull request, CI phải xanh. Mục CI tên `go` là do quy tắc bảo vệ `main` đặt từ thời bản Go; nó chạy toàn bộ kiểm tra Rust.
- Commit, issue và pull request viết bằng tiếng Anh. Tài liệu, chú thích trong mã và giao diện theo quy tắc riêng ở trên.
- Mỗi tài liệu có hai file: `TEN.md` (tiếng Anh, GitHub hiện mặc định) và `TEN-vi.md` (tiếng Việt, bản gốc). Sửa file này thì sửa cả file kia, rồi chạy `bash scripts/check-docs.sh`. Không viết hai thứ tiếng trong cùng một file, kể cả mẫu issue và mẫu pull request.
- Quy trình ra bản mới nằm trong `docs/RELEASING-vi.md`.

## Khi xong việc

Chạy `cargo test`, `cargo clippy` và build. Nếu sửa giao diện, xem lại bằng `--demo`, cả hai nền và hai thứ tiếng. Nói rõ phần nào đã thử trên Windows thật và phần nào chưa.
