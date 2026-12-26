# S-ware

Ứng dụng Windows theo dõi tiến trình, mục khởi động và phần cứng, xác minh nguồn gốc từng chương trình và cảnh báo hành vi lạ (đào coin, AI chạy ngầm, quét dữ liệu, chèn mã). Go thuần, gọi thẳng Win32 API, giao diện web nhúng trong một file .exe.

Cách chấm điểm và các lớp xác minh nằm trong `README-vi.md`. Đọc trước khi sửa luật.

## Ưu tiên của dự án

1. Nhận diện đúng ứng dụng Windows. Báo nhầm file hệ thống là lỗi nặng.
2. Kẻ giả mạo phải qua được mọi lớp xác minh, không chỉ một lớp.
3. Nhẹ máy: vòng lấy mẫu không được chờ đĩa hoặc mạng.
4. Giao diện dễ nhìn, câu chữ đời thường. Mặc định tiếng Việt, có bản tiếng Anh.

## Lệnh

```
go run .                                               # bản thật, chạy trên máy này
go run . --in-url                                      # bản thật, chỉ in URL, không mở cửa sổ
go run . --demo                                        # máy mô phỏng, có chương trình lạ; chỉ để thử giao diện
go run . --demo --sach                                 # máy mô phỏng, không có chương trình lạ
go run . --demo --in-url                               # chỉ in URL, không mở cửa sổ
go test ./internal/engine ./internal/server ./internal/demo ./internal/lang ./scripts/dong-goi   # test an toàn, chạy sau mỗi thay đổi
go vet . ./internal/engine ./internal/server ./internal/demo ./internal/lang ./scripts/dong-goi
for f in web/*.js; do node --check $f; done            # nếu có Node
node scripts/check-lang.mjs                            # hai bản ngôn ngữ của giao diện có khớp nhau không
go run ./scripts/dong-goi                              # đóng gói vào dist: S-ware.exe, S-ware-Setup.exe và SHA256SUMS.txt
```

- Thoát S-ware ở khay hệ thống trước khi chạy bản mới (trừ `--demo`). Nếu không, bản mới chỉ gọi cửa sổ của bản cũ rồi thoát.
- Lệnh đóng gói chạy được cả trên Linux/macOS. `go run .` ở đó luôn là chế độ mô phỏng và in URL ra màn hình; URL dùng được một lần, trong 1 phút.
- `go vet ./internal/win` báo nhiều dòng "possible misuse of unsafe.Pointer". Đó là do gọi Win32, bỏ qua được; các lỗi khác thì không.

### Cẩn thận với test trong `internal/win`

Các test này chạm vào máy thật. **Hỏi người dùng trước khi chạy `go test ./internal/win` hoặc `go test ./...` trên Windows.** CI chạy đủ, vì máy của GitHub dùng xong là xóa.

- `TestLive...` đọc danh sách tiến trình thật và dừng một tiến trình do chính test tạo ra.
- `TestLiveDeep` sửa bộ nhớ của một tiến trình do chính test tạo ra. Chỉ chạy trên máy ảo của GitHub.
- `TestLiveAudit` tạo rồi giấu một dịch vụ thật, cũng chỉ chạy trên máy ảo của GitHub.
- `TestLiveInstall` cài, chuyển chỗ rồi gỡ S-ware thật. Chỉ chạy trên máy ảo của GitHub.
- `TestLiveUndo...` đổi mục khởi động, tác vụ và dịch vụ thật rồi hoàn tác. Tự bỏ qua nếu không chạy trên máy ảo của GitHub.
- `TestLiveAutoruns` thêm mục khởi động, dịch vụ và tác vụ thật; `TestLiveTrash` xóa sạch Thùng rác thật. Cả hai tự bỏ qua ngoài máy ảo của GitHub.

Các test sau chưa có, sẽ viết cùng chức năng tương ứng:

- `TestToggleRoundTrip` ghi rồi xóa mục `S-ware` trong khóa Run của người dùng, nên làm mất cài đặt tự chạy thật.
- `TestFakeMicrosoftSignature` thêm một chứng chỉ gốc giả vào kho chứng chỉ. Chỉ chạy khi có biến `SWARE_SAMPLES`. Không bao giờ đặt biến này trên máy đang dùng; chỉ dùng máy ảo hoặc Wine. Các file mẫu không có trong kho mã.

Test chỉ phân tích dữ liệu, chạy được thoải mái:

```
go test ./internal/win -run "StructSizes|ParseProcs|NTPath|PickIcon|IconPNG|SigState|ParseNets|ParseTCP|CommandPath|PathToNT|StartupApproved|NVMe|ATA|SMBIOS|Battery|Tasks|Lnk|StoreBlockMap|Hosts|GPU|Shell|Driver|Glance|Sweep|HuntFiles"
```

## Cấu trúc

| Nơi | Việc |
|---|---|
| `app.go` | Tham số dòng lệnh, chế độ mô phỏng, nối nguồn dữ liệu với máy chủ |
| `main_windows.go` | Khởi động trên Windows, một bản duy nhất |
| `main_other.go` | Ngoài Windows, chỉ có chế độ mô phỏng |
| `internal/model` | Kiểu dữ liệu chung và interface `Source` |
| `internal/engine` | Lịch sử và chấm điểm. Không gọi hệ điều hành |
| `internal/engine/rules.go` | Bảy nhóm phân loại |
| `internal/engine/signs.go` | Bảng điểm (`Rules`) và luật tĩnh: tên, đường dẫn, dòng lệnh, chữ ký, chỗ bám |
| `internal/engine/behavior.go` | Luật hành vi theo thời gian: bận kéo dài, né Task Manager |
| `internal/engine/health.go` | Ngưỡng cảnh báo và đánh giá phần cứng (`HealthOf`) |
| `internal/engine/family.go` | Gom tiến trình thành nhóm theo chương trình đã mở chúng |
| `internal/engine/checkup.go` | Mức dùng trung bình, thứ đang làm máy nặng, thứ tắt được (`Check`) |
| `internal/engine/autorun.go` | Mục tự chạy nào là mới, đáng báo |
| `internal/engine/slow.go` | Nhận ra một đợt máy nặng và do ai (`strains`) |
| `internal/engine/game.go` | Chương trình nào tạm dừng được khi chơi game (`Sleepers`) |
| `internal/engine/wear.go` | Đoán ngày ổ SSD hết tuổi thọ (`Lifespan`) |
| `internal/engine/engine.go` | Tính số liệu và gộp điểm (`Feed`) |
| `internal/win/sys_windows.go` | `dll()`, thư mục hệ thống, đổi đường dẫn thiết bị thành tên ổ |
| `internal/win/proc_windows.go` | Danh sách tiến trình, kết nối, dừng và tạm dừng |
| `internal/win/window_shell_windows.go` | Cửa sổ của S-ware: nền, phần đầu liền khối, nhớ vị trí (`Frame`) |
| `internal/win/webview_windows.go` | Nhúng WebView2 vào cửa sổ |
| `internal/win/glance_windows.go` | Con số trên biểu tượng và bảng xem nhanh ở khay |
| `internal/win/tray_windows.go` | Khay hệ thống, hộp xác nhận, mở cửa sổ |
| `internal/win/identity_windows.go` | Chữ ký, chứng chỉ gốc, thông tin file |
| `internal/win/package_windows.go` | Chữ ký và bản kê của gói Store |
| `internal/win/com_windows.go` | Gọi COM và WMI không cần thư viện ngoài |
| `internal/win/tasks_windows.go` | Tác vụ theo lịch |
| `internal/win/change_windows.go` | Bật, tắt, đổi kiểu khởi động, xin quyền quản trị cho từng việc |
| `internal/win/wmi_windows.go` | Bộ kích hoạt WMI |
| `internal/win/guard_windows.go` | Thư mục của phần mềm diệt virus |
| `internal/win/window_windows.go` | Cửa sổ đang mở, biểu tượng của file |
| `internal/win/perf_windows.go` | Số liệu CPU, RAM, ổ đĩa, mạng cho tab Hiệu năng |
| `internal/win/detail_windows.go` | Dòng lệnh, tài khoản, kết nối TCP, mở vị trí file |
| `internal/win/deep_windows.go` | DLL đặt cạnh ứng dụng, so phần đang chạy với file trên đĩa |
| `internal/win/blocklist_windows.go` | Đọc danh sách driver bị Microsoft chặn |
| `internal/win/posture_windows.go` | Dữ liệu cho tab An toàn (`Audit`) |
| `internal/win/gpu_windows.go` | GPU theo từng tiến trình |
| `internal/win/startup_windows.go` | Mục khởi động, dịch vụ, tìm file thật trong dòng lệnh (`target`) |
| `internal/win/install_windows.go` | Cài vào thư mục người dùng chọn, khóa quyền ghi, gỡ cài đặt |
| `internal/win/watch_windows.go` | Nhờ Windows báo khi có mục tự chạy mới (`Autoruns`) |
| `internal/win/clean_windows.go` | Đo và dọn file thừa, quét file lạ, đưa vào Thùng rác |
| `internal/win/linux_windows.go` | Bản Linux đang chạy trong WSL, tắt máy ảo WSL |
| `internal/win/memory_windows.go` | Trả lại vùng đệm 32 MB mà S-ware không dùng |
| `internal/win/hw_windows.go` | Ổ đĩa, pin, RAM, GPU, lỗi phần cứng |
| `internal/server` | HTTP nội bộ, phiên, hành động, lưu trữ |
| `internal/server/checkup.go` | Tab Kiểm tra máy, và số liệu cho khay hệ thống |
| `internal/server/autorun.go` | Nhớ các mục tự chạy đã biết, báo mục mới |
| `internal/server/slow.go`, `internal/server/wear.go` | Nhật ký máy nặng 7 ngày, nhật ký lượng ghi của ổ đĩa |
| `internal/server/game.go` | Chế độ chơi game, và cho chạy lại sau khi bị tắt ngang |
| `internal/server/batch.go` | Tắt nhiều mục một lần |
| `internal/server/clean.go` | Tab Quét và dọn, gửi tiến độ từng dòng |
| `internal/server/linux.go` | Tắt máy ảo WSL, và nói thật khi Windows chưa trả RAM |
| `internal/server/safety.go` | Tab An toàn và danh sách tin cậy |
| `internal/server/prefs.go` | Lựa chọn của người dùng (ngôn ngữ, nền, cột đang xếp) |
| `internal/server/setup.go` | Máy chủ của cửa sổ cài đặt |
| `internal/server/history.go` | Nhật ký thay đổi trên đĩa, để hoàn tác |
| `internal/lang` | Câu chữ của hộp xác nhận và khay hệ thống, mỗi thứ tiếng một file |
| `internal/demo` | Máy mô phỏng |
| `scripts/release-notes.sh` | Ghi chú phát hành, lấy từ `CHANGELOG.md` |
| `scripts/dong-goi` | Đóng gói bản phát hành, tự tạo biểu tượng, thông tin phiên bản và manifest cho `.exe` |
| `web` | HTML, CSS, JS thuần, không có bước build |
| `web/base.js` | Phần dùng chung của `app.js` và `setup.js` |
| `web/care.js` | Mục mới tự chạy, tắt nhiều mục, chơi game, nhật ký máy nặng, tab Quét và dọn |
| `web/setup.html`, `web/setup.js` | Cửa sổ cài đặt |
| `web/vi.js`, `web/en.js` | Mọi câu chữ của giao diện |

Luồng dữ liệu: `Source.Sample()` → `Engine.Feed()` → SSE `/api/stream` → `onState()` trong `web/app.js`. Lấy mẫu mỗi 2 giây khi giao diện mở, 5 giây khi chạy nền.

Thêm phương thức vào `model.Source` thì phải viết ở cả `internal/win` và `internal/demo`.

## Quy tắc bắt buộc

**Nhận diện**
- Chỉ coi là Microsoft khi `Signature.Microsoft` đúng. Không so tên nhà phát hành: ai cũng đặt được tên "Microsoft" trong chứng chỉ.
- Tên và công ty trong file (`FileInfo.Title`, `Company`) do file tự khai. Chỉ dùng làm tên hiển thị khi chữ ký hợp lệ.
- Lấy thư mục hệ thống từ `sysDir` hoặc registry HKLM. Không dùng biến môi trường, vì người dùng thường sửa được.
- Kiểm tra file có nằm trong thư mục Windows bằng `inSystem` với đường dẫn thiết bị (`\Device\...`) và `windowsNT`. Không so `C:\Windows`, vì người dùng thường gán lại được ổ `C:` trong phiên của mình.
- Không kiểm tra được thì ghi `unknown`, không kết luận là xấu.
- Mục chạy qua `rundll32.exe`, `powershell.exe`... phải xét file được chạy hộ (`paths.target`), vì trình chạy hộ luôn có chữ ký Microsoft.

**Chấm điểm**
- Mỗi dấu hiệu cần tiêu đề và chi tiết cụ thể để người dùng tự kiểm chứng.
- Một dấu hiệu yếu đứng riêng không được vượt ngưỡng "đáng ngờ" (35).
- Đặt `Hard: true` cho bằng chứng mà việc bấm "tin cậy" không được xóa.
- Luật mới cần test cho cả trường hợp phải bắt và trường hợp dễ báo nhầm. Đổi điểm thì sửa bảng trong `README-vi.md`.

**An toàn của chính S-ware**
- Không đọc bộ nhớ của tiến trình `protected`, nhất là `lsass.exe`.
- S-ware không tự dừng, xóa hay sửa gì. Mọi hành động do người dùng bấm.
- Nạp DLL bằng `dll()` và chạy công cụ Windows bằng `run()`. Hai hàm này dùng đường dẫn tuyệt đối, và `run()` dùng môi trường sạch.
- Dừng tiến trình phải qua `openExact`, để không dừng nhầm khi PID được cấp lại.
- API nhận đường dẫn phải kiểm tra `knownPath`. Hành động có tác động phải qua `s.confirm`.
- Máy chủ chỉ nghe `127.0.0.1`. Giữ nguyên kiểm tra Host, Origin, phiên, header `X-S-Ware` và CSP.
- Không gửi gì ra Internet nếu người dùng chưa bấm.
- Không thêm driver nhân.

**Mã**
- Chỉ dùng thư viện chuẩn của Go. Hỏi trước khi thêm phụ thuộc.
- Gọi `.Find()` trước với hàm Windows có thể không tồn tại; gọi thẳng sẽ làm sập chương trình.
- Struct truyền cho Win32 cần kiểm tra kích thước trong `TestStructSizes`.
- Việc nặng (chữ ký, soi bộ nhớ) chạy ở luồng nền, không nằm trong `Sample()`.
- Chú thích trong mã bằng tiếng Việt, giải thích lý do thay vì kể lại đoạn mã.

**Giao diện**
- Tên tiến trình và dòng lệnh là dữ liệu không đáng tin. Dùng hàm `h()`, không dùng `innerHTML`.
- CSP chặn script và style viết thẳng trong HTML. Đặt chúng trong `app.js` và `style.css`.
- Màu lấy từ biến CSS ở `:root` và `[data-theme=dark]`. Kiểm tra cả nền sáng và nền tối.
- Không báo trạng thái chỉ bằng màu, luôn kèm chữ.
- Mọi câu chữ nằm trong `web/vi.js` và `web/en.js`, hoặc `internal/lang` nếu do Go hiện ra. Thêm câu nào thì thêm ở cả hai thứ tiếng. Tên dễ hiểu của tiến trình Windows nằm trong bảng `ABOUT`.
- Bảng (`Grid` trong `app.js`) chỉ dựng những dòng đang nhìn thấy. Tìm một dòng thì dùng `find()`, đừng dùng `shown`. Đổi chiều cao dòng trong `style.css` thì đổi cả `ROW` và `SECTION`.
- Lưu lựa chọn của người dùng bằng `store` trong `base.js`, không dùng `localStorage`: mỗi lần chạy S-ware dùng một cổng khác nên trình duyệt quên hết.

## Tình trạng

**Đã xong phần mã của v0.1.0 tới v0.5.0.** Đã có: mười một tab trên dữ liệu thật, chấm điểm, chữ ký số, gói Store, bảy nhóm, xem dịch vụ, tác vụ, mục khởi động và bộ kích hoạt WMI, DLL giả, driver có lỗ hổng, lưu lượng mạng, sức khỏe phần cứng, tiếng Anh, dừng và tạm dừng, bật tắt và hoàn tác, báo mục mới tự chạy, nhật ký máy nặng, chế độ chơi game, quét file lạ và dọn máy, khay hệ thống, máy mô phỏng. Chưa có: tìm tiến trình ẩn, kiểm tra hàm bị móc, nút "Lưu báo cáo chẩn đoán". File này vẫn là bản thiết kế cho các phần đó, nên kiểm tra file có thật trước khi nhắc tới nó.

- Việc của từng bản nằm trong `docs/ROADMAP-vi.md`, quyết định và lý do nằm trong `docs/DESIGN-vi.md`.
- Số phiên bản chỉ nằm ở `internal/server/server.go`; lệnh đóng gói chép vào file `.exe`.
- Khi có lỗi nhận diện, xin người dùng file từ nút "Lưu báo cáo chẩn đoán" ở tab An toàn; trường `Sig.code` là mã Windows trả về.

## Kho mã

- Kho công khai: `MoanKi-studycode/s-ware`. `main` chỉ nhận thay đổi qua pull request, CI phải xanh.
- Commit, issue và pull request viết bằng tiếng Anh. Tài liệu, chú thích trong mã và giao diện theo quy tắc riêng ở trên.
- Mỗi tài liệu có hai file: `TEN.md` (tiếng Anh, GitHub hiện mặc định) và `TEN-vi.md` (tiếng Việt, bản gốc). Sửa file này thì sửa cả file kia, rồi chạy `bash scripts/check-docs.sh`. Không viết hai thứ tiếng trong cùng một file, kể cả mẫu issue và mẫu pull request.
- Quy trình ra bản mới nằm trong `docs/RELEASING-vi.md`.

## Khi xong việc

Chạy test an toàn và build. Nếu sửa giao diện, xem lại bằng `--demo`. Nói rõ phần nào đã thử trên Windows thật và phần nào chưa.
