'use strict';

// Chạy trước khi trang vẽ, để người dùng nền tối không bị chớp trắng.
const store = {
  get(k) { try { return localStorage.getItem(k); } catch { return null; } },
  set(k, v) { try { localStorage.setItem(k, v); } catch { /* trình duyệt chặn thì thôi */ } },
};
document.documentElement.dataset.theme =
  store.get('theme') || (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light');

// Mọi câu chữ nằm ở đây, để thêm tiếng Anh mà không phải sửa chỗ khác.
const T = {
  tabs: { procs: 'Tiến trình', perf: 'Hiệu năng', startup: 'Ứng dụng khởi động', tasks: 'Tác vụ theo lịch', details: 'Chi tiết', services: 'Dịch vụ', safety: 'An toàn', hardware: 'Phần cứng', history: 'Đã thay đổi' },
  fold: 'Thu gọn thanh bên', demo: 'Máy mô phỏng', toDark: 'Nền tối', toLight: 'Nền sáng',
  search: 'Tìm tên, nhà phát hành, PID',
  stop: 'Dừng', suspend: 'Tạm dừng', resume: 'Chạy tiếp', reveal: 'Mở vị trí file', copy: 'Sao chép đường dẫn',
  enable: 'Bật', disable: 'Tắt', start: 'Chạy', halt: 'Dừng', mode: 'Kiểu khởi động', undo: 'Hoàn tác', trust: 'Tin cậy', untrust: 'Bỏ tin cậy', goItem: 'Đi tới mục này',
  goProc: 'Đi tới tiến trình', goDetails: 'Đi tới Chi tiết', expand: 'Mở rộng', show: 'Xem',
  sections: { app: 'Ứng dụng', bg: 'Tiến trình nền', windows: 'Tiến trình Windows' },
  sectionCount: (name, n) => `${name} (${n})`,
  col: {
    name: 'Tên', state: 'Trạng thái', pub: 'Nhà phát hành', pid: 'PID', cpu: 'CPU', gpu: 'GPU', mem: 'RAM', io: 'Đọc/ghi', net: 'Mạng',
    user: 'Tài khoản', arch: 'Kiến trúc', thr: 'Luồng', hnd: 'Handle', time: 'Thời gian CPU', admin: 'Quyền quản trị',
    about: 'Mô tả', from: 'Nơi khai báo', cat: 'Nhóm', start: 'Khởi động', path: 'File', when: 'Chạy khi', last: 'Lần chạy cuối', what: 'Đã làm', at: 'Lúc', undone: 'Hoàn tác', kind: 'Chỗ tìm thấy', level: 'Mức', score: 'Điểm', temp: 'Nhiệt độ', note: 'Chi tiết',
  },
  tip: {
    cpu: 'Phần trăm trên cả máy, trung bình vài giây gần nhất',
    gpu: 'Phần trăm card đồ họa trong vài giây gần nhất',
    score: 'Tổng điểm của các dấu hiệu. Từ 35 là đáng ngờ, từ 70 là nguy hiểm',
    mem: 'RAM riêng của chương trình, không tính phần dùng chung với chương trình khác',
    net: 'Tốc độ mạng, cả gửi lẫn nhận. Windows không tách riêng hai chiều cho từng chương trình. Ô trống là không dùng mạng, hoặc Windows không cho xem',
    io: 'Tốc độ đọc và ghi của chương trình, gồm cả đĩa lẫn mạng',
    hnd: 'Số file, khóa và đối tượng Windows mà chương trình đang giữ',
    pub: 'Tên trong chữ ký số của file',
  },
  filters: {
    procs: { all: 'Tất cả', risky: 'Có dấu hiệu lạ', active: 'Đang dùng CPU', other: 'Không phải của Windows', unsigned: 'Chưa ký hoặc không rõ', remote: 'Điều khiển từ xa' },
    details: { all: 'Tất cả', active: 'Đang dùng CPU', other: 'Không phải của Windows', unsigned: 'Chưa ký hoặc không rõ', remote: 'Điều khiển từ xa' },
    services: { all: 'Tất cả', running: 'Đang chạy', other: 'Không phải của Windows', unknown: 'Chưa rõ nguồn gốc', core: 'Lõi Windows', security: 'Bảo mật và driver', remote: 'Điều khiển từ xa', windows: 'Windows, tắt được', background: 'Chạy ngầm, ít cần', app: 'Ứng dụng của bạn' },
    startup: { all: 'Tất cả', on: 'Đang bật', off: 'Đang tắt', unknown: 'Chưa rõ nguồn gốc', background: 'Chạy ngầm, ít cần', app: 'Ứng dụng của bạn' },
    hardware: { all: 'Tất cả', issue: 'Cần chú ý' },
    safety: { all: 'Tất cả', danger: 'Nguy hiểm', warn: 'Đáng ngờ', trusted: 'Đã tin cậy' },
    history: { all: 'Tất cả', open: 'Còn hoàn tác được' },
    tasks: { all: 'Tất cả', other: 'Không phải của Windows', on: 'Đang bật', off: 'Đang tắt', hidden: 'Bị ẩn', unknown: 'Chưa rõ nguồn gốc', background: 'Chạy ngầm, ít cần' },
  },
  level: { danger: 'Nguy hiểm', warn: 'Đáng ngờ', '': 'Nhẹ' }, trusted: 'Đã tin cậy', signs: 'Dấu hiệu', points: (n) => `${n} điểm`, hard: 'bằng chứng nặng, bấm tin cậy không bỏ qua được',
  riskOn: (names) => `S-ware thấy dấu hiệu lạ ở: ${names}.`,
  kind: {
    proc: 'Đang chạy', svc: 'Dịch vụ', startup: 'Mục khởi động', tasks: 'Tác vụ', ifeo: 'Chương trình bị chạy thay', winlogon: 'Lúc đăng nhập', appinit: 'Nạp vào mọi ứng dụng',
    com: 'Đăng ký COM của bạn', path: 'Vùng loại trừ của Defender', extension: 'Vùng loại trừ của Defender', process: 'Vùng loại trừ của Defender', policy: 'Cài đặt của Defender',
    hosts: 'File hosts', run: 'Lệnh bạn từng chạy', service: 'Dịch vụ bị giấu', task: 'Tác vụ bị giấu', driver: 'Driver',
  },
  // Mỗi dấu hiệu: tên, rồi giải thích cho người không rành máy tính.
  sign: {
    unsigned: ['Không có chữ ký được tin', () => 'Không ai bảo đảm nguồn gốc file này. Nhiều phần mềm nhỏ cũng không ký nên riêng điều này chưa nói lên gì.'],
    temp: ['Chạy từ thư mục tạm hoặc thư mục tải về', () => 'Phần mềm đã cài thường không nằm ở đây.'],
    replaced: ['Một chương trình khác được chạy thay', (d) => `Mỗi lần mở chương trình này, Windows sẽ chạy: ${d}. Công cụ thay Task Manager cũng làm vậy, nên hãy nhớ lại xem bạn có tự cài không.`],
    relay: ['Truyền dữ liệu đều đặn mà không có cửa sổ', (d) => `Dùng mạng liên tục hơn ${d} phút. Ứng dụng đồng bộ file cũng làm vậy, nhưng phần mềm lén bán đường mạng của bạn cũng thế.`],
    busy: ['Dùng nhiều CPU hoặc GPU kéo dài', (d) => `Chạy nặng hơn ${d} phút mà không có cửa sổ nào. Trình đào coin thường như vậy.`],
    dodge: ['Ngừng chạy nặng mỗi khi mở Task Manager', (d) => `Đã thấy ${d} lần liên tiếp. Trình đào coin hay làm vậy để không bị phát hiện.`],
    com: ['Thư viện không có chữ ký được đăng ký cho riêng bạn', (d) => `Ứng dụng khác có thể nạp file này: ${d}`],
    sideload: ['Nạp một thư viện không có chữ ký', (d) => `Ứng dụng này có chữ ký nhưng đã nạp file không rõ nguồn gốc nằm cùng thư mục: ${d}. Nhiều ứng dụng nhỏ quên ký thư viện của mình, nhưng kẻ xấu cũng hay đặt thư viện giả cạnh ứng dụng thật.`],
    proxy: ['Phần mềm bán đường mạng của bạn', (d) => `${d} trả tiền để người lạ truy cập Internet qua mạng nhà bạn. Nếu họ làm việc xấu, địa chỉ mạng của bạn bị ghi lại. Kẻ xấu hay lén cài phần mềm này. Nếu bạn tự cài và hiểu rủi ro thì bấm tin cậy.`],
    fetch: ['Tự chạy lệnh tải mã từ mạng hoặc che nội dung lệnh', (d) => `Lệnh: ${d}`],
    weakened: ['Lớp bảo vệ của máy bị nới lỏng', (d) => `Thấy: ${d}. Nếu bạn không tự đặt, có thể mã độc đã làm để khỏi bị phát hiện.`],
    hijack: ['Chương trình lạ được gắn vào chỗ của Windows', (d) => `Windows sẽ tự chạy: ${d}`],
    trick: ['Tên file đánh lừa mắt', (d) => `Tên thật là ${d}. File này là chương trình, không phải tài liệu hay hình ảnh.`],
    driver: ['Driver có lỗ hổng, nằm trong danh sách chặn của Microsoft', (d) => `${d}\nMã độc hay lợi dụng driver này để chiếm quyền cao nhất và tắt phần mềm diệt virus. Nó có thể đi kèm phần mềm chỉnh quạt, đèn hoặc ép xung đời cũ. Hãy cập nhật phần mềm đó, hoặc gỡ nếu không dùng.`],
    pasted: ['Lệnh tải mã từ mạng đã được dán vào hộp Run', (d) => `Lệnh: ${d}\nTrang web giả hay bảo bạn bấm Windows + R rồi dán một dòng để "xác minh không phải robot" hoặc "sửa lỗi". Dòng đó tải mã độc về máy. Nếu bạn vừa làm theo: ngắt mạng, quét máy bằng Microsoft Defender, rồi đổi mật khẩu quan trọng từ một máy khác.`],
    concealed: ['Bị giấu khỏi các công cụ của Windows', (d) => `Có trong registry nhưng Windows không liệt kê: ${d}`],
    broken: ['Chữ ký hỏng', () => 'File bị sửa sau khi ký, hoặc chứng chỉ đã bị thu hồi.'],
    swapped: ['Phần đang chạy không khớp với file trên đĩa', (d) => `Chương trình được mở từ ${d}, nhưng mã trong bộ nhớ là của thứ khác. Mã độc làm vậy để núp dưới tên một chương trình tử tế.`],
    fake: ['Mang tên của Windows nhưng không phải của Microsoft', (d) => `File này đặt trùng tên một phần của Windows để trông vô hại: ${d}`],
  },
  blind: {
    exclusions: 'vùng loại trừ của Defender (Windows chỉ cho quản trị viên xem)', tasks: 'một số tác vụ bị giấu (cần quyền quản trị)', services: 'danh sách dịch vụ', ifeo: 'danh sách chương trình bị chạy thay',
    hosts: 'file hosts', startup: 'mục khởi động', events: 'nhật ký lỗi của Windows', drivers: 'danh sách driver bị Microsoft chặn (không đọc được trên máy này)', tasklist: 'tác vụ theo lịch',
  },
  hw: {
    kind: { disk: 'Ổ đĩa', battery: 'Pin', ram: 'RAM', gpu: 'Card đồ họa', faults: 'Lỗi đã ghi lại' },
    state: { good: 'Tốt', warn: 'Cần chú ý', bad: 'Có nguy cơ hỏng', unknown: 'Không rõ' },
    disk: (name) => `Ổ ${name}`,
    faults: { whea: 'Lỗi do CPU hoặc bo mạch báo', memory: 'Lỗi RAM', storage: 'Lỗi đọc ghi ổ đĩa', display: 'Card đồ họa bị treo' },
    why: {
      failing: 'Ổ này sắp hỏng hoặc không còn đáng tin. Hãy sao lưu dữ liệu quan trọng ngay, rồi thay ổ.', readonly: 'Ổ đã tự khóa, chỉ còn đọc được. Hãy sao lưu dữ liệu ngay, rồi thay ổ.',
      spare: 'Ổ gần hết vùng nhớ dự phòng. Hãy sao lưu dữ liệu ngay, rồi thay ổ.', windows: 'Windows báo ổ này có vấn đề. Hãy sao lưu dữ liệu quan trọng.', errors: 'Ổ từng không đọc lại được dữ liệu đã ghi. Hãy sao lưu dữ liệu quan trọng.',
      worn: 'Ổ đã dùng gần hết tuổi thọ mà nhà sản xuất tính. Nó có thể còn chạy lâu, nhưng nên có bản sao lưu.', hot: 'Đang quá nóng. Hãy kiểm tra quạt, bụi và chỗ thoát gió.',
      tired: 'Pin đã chai, thời gian dùng ngắn hơn hẳn lúc mới.', dead: 'Pin chai nặng, máy có thể tắt đột ngột. Nên thay pin. Nếu pin phồng, hãy ngừng dùng.',
      memory: 'Windows ghi lại lỗi RAM trong 30 ngày qua. Hãy chạy Windows Memory Diagnostic, và thử tháo lắp lại các thanh RAM.', whea: 'Phần cứng báo lỗi cho Windows trong 30 ngày qua. Nếu máy đang ép xung, hãy trả về mức gốc.',
      storage: 'Windows không đọc được một số chỗ trên ổ đĩa. Hãy sao lưu dữ liệu, rồi kiểm tra ổ và dây cắm.', resets: 'Card đồ họa bị treo nhiều lần trong 30 ngày qua. Hãy cập nhật driver và kiểm tra nhiệt độ.', display: 'Windows phải khởi động lại card đồ họa nhiều lần. Hãy cập nhật driver và kiểm tra nhiệt độ.',
    },
    fine: { disk: 'Chưa thấy dấu hiệu hỏng. Vẫn nên có bản sao lưu, vì ổ có thể hỏng mà không báo trước.', battery: 'Pin còn giữ được phần lớn dung lượng.', ram: 'Windows chưa ghi lại lỗi RAM nào trong 30 ngày qua. Đây không phải là bài kiểm tra RAM đầy đủ.', gpu: 'Không thấy dấu hiệu bất thường.', faults: 'Không có lỗi nào trong 30 ngày qua.' },
    unsure: 'Phần cứng này, hoặc Windows, không cho biết đủ số liệu để đánh giá.',
    media: { ssd: 'SSD', hdd: 'Ổ cơ (HDD)' }, power: { charging: 'Đang sạc', plugged: 'Cắm điện, không sạc', using: 'Đang dùng pin' },
    f: { kind: 'Loại', model: 'Mã sản phẩm', power: 'Nguồn điện', maker: 'Hãng', temp: 'Nhiệt độ', wear: 'Tuổi thọ đã dùng', spare: 'Vùng dự phòng còn', written: 'Đã ghi tổng cộng', read: 'Đã đọc tổng cộng', hours: 'Đã chạy', unsafe: 'Mất điện đột ngột', errors: 'Lỗi dữ liệu', full: 'Dung lượng khi đầy', design: 'Dung lượng lúc mới', cycles: 'Số lần sạc', charge: 'Đang còn',
      speed: 'Tốc độ', rated: 'Tốc độ tối đa của thanh', slot: 'Khe cắm', memory: 'Bộ nhớ', driver: 'Phiên bản driver', date: 'Ngày của driver', fan: 'Quạt', count: 'Số lần trong 30 ngày', last: 'Lần gần nhất' },
    hours: (h) => `${n0.format(h)} giờ`, times: (n) => `${n0.format(n)} lần`, rpm: (n) => `${n0.format(n)} vòng/phút`, mts: (n) => `${n0.format(n)} MT/s`, wh: (n) => `${n1.format(n / 1000)} Wh`, degrees: (n) => `${n0.format(n)} °C`, left: (n) => `còn ${pct(n)} so với lúc mới`, worn: (n) => `đã dùng ${pct(n)} tuổi thọ`,
  },
  blindNote: (list) => `Chưa kiểm tra được: ${list}.`,
  clean: 'Chưa thấy dấu hiệu lạ nào. S-ware không thay thế phần mềm diệt virus, hãy để phần mềm đó tiếp tục chạy.',
  safetyHint: { danger: 'Có nhiều hoặc có bằng chứng nặng. Nếu bạn không biết mục này, hãy dừng nó rồi quét máy bằng phần mềm diệt virus.', warn: 'Chưa chắc là xấu. Đọc các dấu hiệu bên dưới và nhớ lại xem bạn có tự cài hay tự đặt nó không.', '': 'Dấu hiệu nhẹ, chỉ để bạn biết.' },
  cat: { pending: 'Đang kiểm tra', unknown: 'Chưa rõ nguồn gốc', core: 'Lõi Windows', security: 'Bảo mật và driver', windows: 'Windows, tắt được', remote: 'Điều khiển từ xa', background: 'Chạy ngầm, ít cần', app: 'Ứng dụng của bạn' },
  // Trả lời câu hỏi "tắt có sao không" cho từng nhóm.
  hint: {
    pending: 'S-ware đang kiểm tra chữ ký của file này.',
    unknown: 'Không xác nhận được ai làm ra nó. Chưa chắc là xấu: nhiều phần mềm nhỏ không ký file. Nếu bạn không nhớ đã cài nó, hãy tìm hiểu trước khi để nó chạy tiếp.',
    core: 'Windows cần phần này để chạy. S-ware chỉ cho xem.',
    security: 'Phần này bảo vệ máy hoặc điều khiển phần cứng. Tắt đi có thể làm máy mất bảo vệ hoặc thiết bị ngừng hoạt động.',
    windows: 'Của Windows. Tắt đi thì máy vẫn chạy, nhưng mất tính năng tương ứng.',
    remote: 'Người khác có thể xem và điều khiển máy qua phần mềm này. Nếu bạn không tự cài, hoặc ai đó gọi điện nhờ bạn cài, hãy dừng rồi gỡ nó.',
    background: 'Thường là trình cập nhật hoặc trình khởi chạy. Tắt được, ứng dụng chính vẫn dùng bình thường nhưng có thể không tự cập nhật.',
    app: 'Ứng dụng có chữ ký hợp lệ. Tắt được, chỉ ảnh hưởng tới chính ứng dụng đó.',
  },
  via: (host) => `Chạy qua ${host}`,
  inline: 'Lệnh viết thẳng, không có file nào để kiểm tra',
  remoteOn: (names) => `Đang chạy phần mềm điều khiển từ xa: ${names}. Nếu bạn không tự cài, người khác có thể đang xem máy này.`,
  remoteTag: 'Từ xa', hide: 'Ẩn', never: 'Chưa chạy lần nào',
  taskState: { ready: 'Sẵn sàng', running: 'Đang chạy', queued: 'Đang chờ', disabled: 'Đang tắt' },
  when: { logon: 'Đăng nhập', boot: 'Bật máy', time: 'Theo giờ', idle: 'Máy rảnh', event: 'Có sự kiện', session: 'Khóa hoặc mở máy', other: 'Khác' },
  whenNone: 'Chương trình khác gọi',
  sig: { none: 'Chưa ký', broken: 'Chữ ký hỏng', untrusted: 'Chữ ký không được tin', unknown: 'Không kiểm tra được' },
  sigLong: {
    none: 'Không có. Chưa ai bảo đảm nguồn gốc file này',
    broken: 'Hỏng. File bị sửa sau khi ký, hoặc chứng chỉ đã bị thu hồi',
    untrusted: 'Có, nhưng Windows không tin chứng chỉ này',
    unknown: 'Không kiểm tra được',
  },
  sigMicrosoft: 'Hợp lệ, đã đối chiếu với chứng chỉ gốc của Microsoft',
  sigPackage: 'Hợp lệ. File khớp với bản kê đã ký của gói ứng dụng',
  sigValid: 'Hợp lệ', sigFake: 'Hợp lệ, nhưng chứng chỉ mang tên Microsoft này không dẫn về gốc của Microsoft',
  missing: 'File không còn', noFile: 'Không tìm được file', checking: 'Đang kiểm tra', kernel: 'Nhân Windows',
  suspended: 'Đang tạm dừng', hung: 'Không phản hồi', running: 'Đang chạy',
  svcHost: (s) => `Dịch vụ: ${s}`,
  svc: { running: 'Đang chạy', stopped: 'Đã dừng', paused: 'Tạm dừng', pending: 'Đang chuyển' },
  startType: { auto: 'Tự động', delayed: 'Tự động (trễ)', trigger: 'Khi cần', manual: 'Thủ công', disabled: 'Vô hiệu hóa' },
  on: 'Bật', off: 'Tắt', yes: 'Có', no: 'Không',
  from: { user: 'Registry của bạn', machine: 'Registry của máy', machine32: 'Registry của máy (32 bit)', folder: 'Thư mục Startup của bạn', folderAll: 'Thư mục Startup chung', store: 'Gói ứng dụng Windows', wmi: 'Bộ kích hoạt WMI' },
  prio: { idle: 'Rất thấp', below: 'Dưới bình thường', normal: 'Bình thường', above: 'Trên bình thường', high: 'Cao', realtime: 'Thời gian thực' },
  tcp: { listen: 'đang chờ kết nối tới', established: 'đang kết nối', syn: 'đang mở', closing: 'đang đóng', closed: 'đã đóng', udp: 'UDP, đang mở cổng' },
  d: {
    use: 'Đang dùng', file: 'File', proc: 'Tiến trình', net: 'Kết nối mạng', path: 'Đường dẫn', cmd: 'Dòng lệnh', signer: 'Người ký', via: 'Cách chạy', pkg: 'Gói ứng dụng', where: 'Thư mục tác vụ', next: 'Lần chạy tới', result: 'Kết quả lần cuối', author: 'Người tạo tự khai', hidden: 'Bị ẩn', good: 'Thành công', also: 'Chạy thêm',
   
    sig: 'Chữ ký số', version: 'Phiên bản', company: 'Công ty tự khai', size: 'Kích thước', modified: 'Sửa lần cuối', parent: 'Được mở bởi',
    parentGone: 'Chương trình đã đóng', started: 'Bắt đầu lúc', count: 'Số tiến trình', window: 'Cửa sổ', ws: 'RAM cả dùng chung',
    commit: 'Bộ nhớ đã xin', read: 'Đọc', write: 'Ghi', prio: 'Mức ưu tiên', services: 'Dịch vụ bên trong', name: 'Tên dịch vụ', close: 'Đóng',
    noPath: 'Windows không cho biết', noNet: 'Không có kết nối TCP hay cổng UDP nào.', more: (n) => `và ${n} kết nối khác`,
  },
  locked: 'Đây là phần lõi của Windows, dừng nó có thể làm máy tắt đột ngột. S-ware chỉ cho xem.',
  waiting: 'Hãy trả lời hộp xác nhận của S-ware.',
  empty: { none: 'Không có mục nào khớp. Thử xóa ô tìm kiếm hoặc chọn Tất cả.', loading: 'Đang đọc từ Windows' },
  perf: {
    cpu: 'CPU', mem: 'RAM', cpuUse: 'Phần trăm sử dụng', memUse: 'RAM đang dùng', busy: 'Thời gian hoạt động', speed: 'Tốc độ truyền', netSpeed: 'Lưu lượng',
    whole: 'Xem cả CPU', each: 'Xem từng luồng', core: (i) => `Luồng ${i}`, ago: (s) => `${s} giây trước`, now: 'Bây giờ', minute: '60 giây',
    use: 'Sử dụng', procs: 'Tiến trình', threads: 'Luồng', handles: 'Handle', uptime: 'Máy đã bật', base: 'Tốc độ gốc', cores: 'Số nhân', logical: 'Số luồng CPU',
    used: 'Đang dùng', free: 'Còn trống', commit: 'Đã cam kết', cached: 'Bộ nhớ đệm', paged: 'Vùng phân trang', nonPaged: 'Vùng cố định',
    read: 'Đọc', write: 'Ghi', recv: 'Nhận', sent: 'Gửi', size: 'Dung lượng', link: 'Tốc độ kết nối', kind: 'Loại kết nối', wire: 'Dây mạng', wifi: 'Wi-Fi',
  },
  undone: 'Đã hoàn tác', canUndo: 'Còn hoàn tác được', undoneOne: (n) => `Đã hoàn tác: ${n}`, changedTo: 'Các bước', lockedItem: 'Đây là phần lõi của Windows nên S-ware chỉ cho xem.',
  protectedItem: 'Windows bảo vệ dịch vụ này và từ chối mọi thay đổi, kể cả từ quản trị viên. S-ware chỉ cho xem.',
  stillRuns: 'Dịch vụ đang chạy sẽ còn chạy tới khi bạn dừng nó hoặc khởi động lại máy.',
  state: { on: 'Bật', off: 'Tắt', running: 'Đang chạy', stopped: 'Đã dừng', auto: 'Tự động', delayed: 'Tự động (trễ)', manual: 'Thủ công', disabled: 'Vô hiệu hóa' },
  copied: 'Đã sao chép đường dẫn',
  did: { trust: (n) => `Đã tin cậy ${n}`, untrust: (n) => `Đã bỏ tin cậy ${n}`, enable: (n) => `Đã bật ${n}`, disable: (n) => `Đã tắt ${n}`, start: (n) => `Đã chạy ${n}`, halt: (n) => `Đã dừng ${n}`, mode: (n) => `Đã đổi kiểu khởi động của ${n}`, stop: (n) => `Đã dừng ${n}`, suspend: (n) => `Đã tạm dừng ${n}`, resume: (n) => `${n} đã chạy tiếp` },
  errors: {
    gone: 'Mục này không còn nữa.',
    locked: 'Đây là phần lõi của Windows nên S-ware không dừng.',
    denied: 'Windows không cho phép. Chương trình này chạy bằng quyền cao hơn S-ware.',
    busy: 'Đang có một hộp xác nhận khác. Hãy trả lời hộp đó trước.',
    cancelled: 'Đã hủy, chưa có gì thay đổi.',
    core: 'Đây là phần lõi của Windows nên S-ware chỉ cho xem.',
    needed: 'Một phần lõi của Windows đang cần tới dịch vụ này nên S-ware không dừng nó.',
    protected: 'Windows bảo vệ dịch vụ này và từ chối mọi thay đổi, kể cả từ quản trị viên.',
    viewonly: 'Mục này do Windows hoặc người quản trị máy đặt, S-ware chỉ cho xem.',
    same: 'Mục này đã ở trạng thái đó rồi.',
    changed: 'Mục này đã bị đổi từ lúc đó nên S-ware dừng lại, chưa làm gì thêm. Hãy xem trạng thái hiện tại rồi thử lại.',
    refused: 'Dịch vụ không nhận lệnh. Có thể nó không cho phép dừng, hoặc tự thoát ngay sau khi chạy.',
    slow: 'Windows chưa làm xong. Hãy xem lại trạng thái sau vài giây.',
    off: 'Dịch vụ đang bị vô hiệu hóa. Hãy đổi kiểu khởi động trước.',
    nodelay: 'Windows không cho dịch vụ này khởi động trễ, vì nó phải chạy theo thứ tự với các dịch vụ khác. Chưa có gì thay đổi.',
    declined: 'Bạn chưa cấp quyền quản trị nên chưa có gì thay đổi.',
    partial: 'Chỉ làm được một phần. Phần đã làm nằm trong tab Đã thay đổi để bạn hoàn tác.',
    history: 'Không ghi được vào ổ đĩa nên S-ware không thay đổi gì. Hãy kiểm tra ổ đĩa còn trống không.',
    failed: 'Không làm được. Hãy thử lại sau vài giây.',
  },
  noSession: 'Cửa sổ này đã hết phiên. Hãy mở lại S-ware từ biểu tượng cạnh đồng hồ.',
  lost: 'Mất kết nối với S-ware, đang thử lại. Số liệu bên dưới có thể đã cũ.',
  ended: 'S-ware đã thoát. Hãy mở lại ứng dụng để xem tiếp.',
};

// Tên tiếng Việt của tiến trình Windows. Chỉ dùng khi file nằm trong thư mục được Windows bảo vệ,
// nếu không thì file giả tên svchost.exe cũng được giới thiệu như hàng thật.
const VN = {
  'svchost.exe': 'Nơi chạy các dịch vụ của Windows',
  'explorer.exe': 'Màn hình nền, thanh tác vụ và cửa sổ thư mục',
  'dwm.exe': 'Vẽ các cửa sổ lên màn hình',
  'csrss.exe': 'Phần lõi của phiên Windows',
  'smss.exe': 'Khởi tạo phiên làm việc',
  'wininit.exe': 'Khởi động các phần lõi của Windows',
  'winlogon.exe': 'Đăng nhập và khóa máy',
  'services.exe': 'Quản lý các dịch vụ',
  'lsass.exe': 'Kiểm tra mật khẩu và quyền đăng nhập',
  'lsaiso.exe': 'Giữ mật khẩu trong vùng cách ly',
  'fontdrvhost.exe': 'Xử lý phông chữ',
  'spoolsv.exe': 'Quản lý in ấn',
  'taskmgr.exe': 'Task Manager',
  'taskhostw.exe': 'Chạy các tác vụ nền của Windows',
  'runtimebroker.exe': 'Kiểm soát quyền của ứng dụng Store',
  'applicationframehost.exe': 'Khung cửa sổ của ứng dụng Store',
  'sihost.exe': 'Thanh tác vụ và thông báo',
  'ctfmon.exe': 'Bộ gõ và bàn phím',
  'conhost.exe': 'Cửa sổ dòng lệnh',
  'cmd.exe': 'Dòng lệnh Command Prompt',
  'powershell.exe': 'Dòng lệnh PowerShell',
  'searchhost.exe': 'Ô tìm kiếm của Windows',
  'searchindexer.exe': 'Lập chỉ mục để tìm file nhanh',
  'startmenuexperiencehost.exe': 'Menu Start',
  'shellexperiencehost.exe': 'Giao diện thanh tác vụ và thông báo',
  'textinputhost.exe': 'Bàn phím ảo và bảng biểu tượng cảm xúc',
  'lockapp.exe': 'Màn hình khóa',
  'systemsettings.exe': 'Cài đặt của Windows',
  'audiodg.exe': 'Xử lý âm thanh',
  'dllhost.exe': 'Chạy thành phần COM cho chương trình khác',
  'rundll32.exe': 'Chạy chức năng nằm trong một file DLL',
  'wmiprvse.exe': 'Cung cấp thông tin máy cho chương trình khác',
  'smartscreen.exe': 'Kiểm tra file và trang web trước khi mở',
  'tiworker.exe': 'Cài đặt bản cập nhật Windows',
  'trustedinstaller.exe': 'Cài đặt và gỡ thành phần Windows',
  'wudfhost.exe': 'Chạy driver ở mức người dùng',
  'dashost.exe': 'Kết nối thiết bị không dây và mạng',
  'shellhost.exe': 'Bảng cài đặt nhanh và thông báo',
  'backgroundtaskhost.exe': 'Chạy tác vụ nền của ứng dụng Store',
  'searchprotocolhost.exe': 'Đọc file để lập chỉ mục tìm kiếm',
  'searchfilterhost.exe': 'Đọc nội dung file để lập chỉ mục tìm kiếm',
  'securityhealthsystray.exe': 'Biểu tượng Bảo mật Windows',
  'securityhealthservice.exe': 'Dịch vụ của Bảo mật Windows',
  'useroobebroker.exe': 'Hỗ trợ thiết lập tài khoản Windows',
  'wmiapsrv.exe': 'Cung cấp số liệu hiệu năng cho chương trình khác',
  'vmcompute.exe': 'Quản lý máy ảo và vùng cách ly',
  'ngciso.exe': 'Giữ khóa Windows Hello trong vùng cách ly',
};

// Tắt dịch vụ thì mất gì. Chỉ hiện khi dịch vụ đúng là của Windows, vì tên dịch vụ ai cũng đặt được.
const LOSE = {
  spooler: 'Không in được và không tạo được PDF bằng máy in ảo.', audiosrv: 'Máy không phát ra tiếng.', bthserv: 'Tai nghe, chuột và bàn phím Bluetooth ngừng hoạt động.',
  wlansvc: 'Không dùng được Wi-Fi.', wuauserv: 'Windows ngừng nhận bản vá bảo mật.', bits: 'Bản cập nhật Windows và Store không tải được.',
  wsearch: 'Tìm file trong menu Start và trong thư mục sẽ chậm hơn.', sysmain: 'Ứng dụng hay dùng có thể mở chậm hơn một chút.', themes: 'Mất giao diện và màu sắc của Windows.',
  tabletinputservice: 'Không dùng được bàn phím ảo và bút viết.', stisvc: 'Không quét được tài liệu từ máy quét.', w32time: 'Đồng hồ có thể chạy lệch dần.',
  lanmanserver: 'Máy khác không mở được thư mục và máy in bạn chia sẻ.', diagtrack: 'Windows ngừng gửi dữ liệu chẩn đoán về Microsoft.', termservice: 'Không kết nối được tới máy này bằng Remote Desktop.',
  remoteregistry: 'Máy khác không sửa được registry của máy này. Đa số người dùng không cần nó.', wersvc: 'Windows ngừng gửi báo cáo khi chương trình bị lỗi.', mapsbroker: 'Bản đồ ngoại tuyến không tự cập nhật.',
  wbiosrvc: 'Không đăng nhập được bằng vân tay hoặc khuôn mặt.', lfsvc: 'Ứng dụng không biết vị trí của máy.', xblauthmanager: 'Không đăng nhập được Xbox trong trò chơi.', xblgamesave: 'Trò chơi Xbox không đồng bộ được tiến độ.',
  fax: 'Không gửi và nhận được fax.', iphlpsvc: 'Một số kết nối IPv6 và điểm phát sóng di động ngừng hoạt động.', icssvc: 'Không phát được Wi-Fi từ máy này.', vss: 'Không tạo được bản sao lưu và điểm khôi phục.',
  usosvc: 'Windows không tự tìm bản cập nhật.', dps: 'Trình khắc phục sự cố của Windows không chạy được.', installservice: 'Microsoft Store không cài và cập nhật được ứng dụng.', wslservice: 'Không chạy được Linux trên Windows.',
};

const $ = (id) => document.getElementById(id);

// h dựng phần tử. Tên và đường dẫn do chương trình lạ tự đặt, nên chữ luôn đi vào bằng
// nút văn bản, không bao giờ được hiểu là HTML.
function h(tag, props, ...kids) { return fill(document.createElement(tag), props, kids); }
function svg(tag, props, ...kids) { return fill(document.createElementNS('http://www.w3.org/2000/svg', tag), props, kids); }
function fill(el, props, kids) {
  for (const [k, v] of Object.entries(props || {})) {
    if (v === undefined || v === null || v === false) continue;
    if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else el.setAttribute(k, v === true ? '' : v);
  }
  el.append(...kids.filter((x) => x !== null && x !== undefined));
  return el;
}
function setText(el, s) { if (el.textContent !== s) el.textContent = s; }
function setAttr(el, k, v) { if (v === null) el.removeAttribute(k); else if (el.getAttribute(k) !== v) el.setAttribute(k, v); }

const GLYPH = {
  fold: 'M3 5h12M3 9h12M3 13h12',
  procs: 'M3 3h5v5H3zM11 3h4v5h-4zM3 11h5v4H3zM11 11h4v4h-4z',
  perf: 'M2 10h3l2-6 4 11 2-5h3',
  startup: 'M9 2v7M5 4.5a6 6 0 1 0 8 0',
  tasks: 'M9 2.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zM9 5v4l3 2',
  details: 'M3 4h1M7 4h8M3 9h1M7 9h8M3 14h1M7 14h8',
  services: 'M9 6.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5zM9 2v2M9 14v2M2 9h2M14 9h2M4 4l1.5 1.5M12.5 12.5 14 14M14 4l-1.5 1.5M5.5 12.5 4 14',
  hardware: 'M5 5h8v8H5zM7 2v3M11 2v3M7 13v3M11 13v3M2 7h3M2 11h3M13 7h3M13 11h3',
  theme: 'M9 2.5a6.5 6.5 0 1 0 0 13zM9 2.5a6.5 6.5 0 0 1 0 13',
  stop: 'M4 4l10 10M14 4 4 14', suspend: 'M6 4v10M12 4v10', resume: 'M6 4l8 5-8 5z', reveal: 'M2 14V4h5l2 2h7v8z', enable: 'M3 9.5l4 4 8-9', disable: 'M4 4l10 10M14 4 4 14', start: 'M6 4l8 5-8 5z', halt: 'M5 5h8v8H5z', mode: 'M9 2v7M5 4.5a6 6 0 1 0 8 0', undo: 'M6 4 3 7l3 3M3 7h7a4 4 0 0 1 0 8H7', safety: 'M9 2l6 2v5c0 3.5-2.5 5.800-6 7-3.500-1.200-6-3.500-6-7V4z', trust: 'M9 2l6 2v5c0 3.500-2.500 5.800-6 7-3.500-1.200-6-3.500-6-7V4zM6 9l2 2 4-4', untrust: 'M9 2l6 2v5c0 3.500-2.500 5.800-6 7-3.500-1.200-6-3.500-6-7V4zM7 7l4 4M11 7l-4 4', goItem: 'M3 9h11M10 5l4 4-4 4', history: 'M3 9a6 6 0 1 0 2-4.5M3 3v3h3M9 6v3.5l2.5 1.5', goProc: 'M3 9h11M10 5l4 4-4 4',
};
const glyph = (name) => svg('svg', { class: 'glyph', viewBox: '0 0 18 18', 'aria-hidden': 'true' }, svg('path', { d: GLYPH[name] }));

const n0 = new Intl.NumberFormat('vi-VN', { maximumFractionDigits: 0 });
const n1 = new Intl.NumberFormat('vi-VN', { minimumFractionDigits: 1, maximumFractionDigits: 1 });
const when = new Intl.DateTimeFormat('vi-VN', { dateStyle: 'short', timeStyle: 'medium' });
const pct = (v) => `${v >= 10 || v === 0 ? n0.format(v) : n1.format(v)}%`;
function bytes(v) {
  const units = ['KB', 'MB', 'GB', 'TB'];
  let x = v / 1024, i = 0;
  while (x >= 1000 && i < 3) { x /= 1024; i++; }
  return `${x >= 100 || i === 0 ? n0.format(x) : n1.format(x)} ${units[i]}`;
}
const speed = (v) => `${bytes(v)}/s`;
function bits(v) {
  const x = v * 8;
  if (x >= 1e9) return `${n1.format(x / 1e9)} Gbps`;
  if (x >= 1e6) return `${x >= 1e7 ? n0.format(x / 1e6) : n1.format(x / 1e6)} Mbps`;
  return `${n0.format(x / 1e3)} Kbps`;
}
const two = (v) => String(v).padStart(2, '0');
const clock = (s) => `${Math.floor(s / 3600)}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}`;
const days = (s) => (s >= 86400 ? `${Math.floor(s / 86400)} ngày ${clock(s % 86400)}` : clock(s));
const low = (s) => (s || '').toLowerCase();
const base = (path) => path.slice(path.lastIndexOf('\\') + 1);

// ---- Trạng thái ----

const rows = new Map();  // mã tiến trình -> dòng số liệu
let info = { ready: false, cpu: 0, machine: null, now: null };
let hist = [];           // điểm hiệu năng, cũ trước
const lists = { services: null, startup: null, tasks: null, history: null, safety: null, hardware: null };
const blind = { safety: [], hardware: [] };
let unchecked = false;
let tab = 'procs', query = '', asking = false;
const filter = { procs: 'all', details: 'all', services: 'all', startup: 'all', tasks: 'all', history: 'all', safety: 'all', hardware: 'all' };

const ofWindows = (cat) => cat === 'windows' || cat === 'core';
const pidOf = (id) => id.slice(0, id.indexOf('-'));
const titleOf = (r) => r.title || r.name;
const aboutOf = (r) => (r.sys && VN[low(r.name)]) || '';
function publisher(x, path) {
  if (!path) return [x.lock ? T.kernel : x.sig ? T.noFile : '', 'quiet'];
  if (!x.sig) return [T.checking, 'quiet'];
  if (x.sig !== 'valid') return [x.missing ? T.missing : T.sig[x.sig], 'warn'];
  return [x.signer || '', ''];
}
const stateOf = (list) => (list.some((r) => r.hung) ? T.hung : list.every((r) => r.susp) ? T.suspended : '');

// Phần phụ của chương trình khác thì xếp chung với chương trình đó. Chỉ nhận file do Microsoft
// ký, để chương trình lạ đặt tên conhost.exe không núp được vào nhóm của người khác.
const HELPERS = new Set(['msedgewebview2.exe', 'conhost.exe', 'openconsole.exe']);
const LONERS = new Set(['svchost.exe', 'explorer.exe', 'services.exe']);
function ownerOf(r) {
  let at = r;
  for (let i = 0; i < 16; i++) {
    const p = at.par && rows.get(at.par);
    if (!p || LONERS.has(low(p.name))) break;
    if (!(low(p.path) === low(at.path) && p.name === at.name) && !(at.ms && HELPERS.has(low(at.name)) && !p.lock)) break;
    at = p;
  }
  return at;
}

function programs(list) {
  const out = new Map();
  for (const r of list) {
    const own = ownerOf(r);
    // Mỗi svchost.exe chạy dịch vụ khác nhau nên để riêng, gộp lại thì không biết cái nào đang tốn máy.
    const key = low(own.name) === 'svchost.exe' ? own.id : `${own.name}|${own.path || ''}`.toLowerCase();
    let g = out.get(key);
    if (!g) out.set(key, g = { key, items: [], gpu: 0, cpu: 0, mem: 0, io: 0, net: 0, first: own });
    if (own === r && r.at < g.first.at) g.first = own;
    g.items.push(r);
    g.gpu = Math.min(g.gpu + (r.gpu || 0), 100); g.cpu += r.cpu; g.mem += r.mem; g.io += (r.rd || 0) + (r.wr || 0); g.net += r.net || 0;
  }
  for (const g of out.values()) {
    g.kind = g.items.some((r) => r.win) ? 'app' : ofWindows(g.first.cat) ? 'windows' : 'bg';
    g.name = g.first.svc && low(g.first.name) === 'svchost.exe' ? T.svcHost(g.first.svc) : titleOf(g.first);
  }
  return [...out.values()];
}
const single = (r, extra) => ({ key: r.id, items: [r], first: r, cpu: r.cpu, gpu: r.gpu || 0, mem: r.mem, io: (r.rd || 0) + (r.wr || 0), net: r.net || 0, name: titleOf(r), ...extra });

const KEEP = {
  all: () => true,
  active: (r) => r.cpu >= 0.5 || r.gpu >= 0.5,
  danger: (r) => r.risk?.lv === 'danger', warn: (r) => r.risk?.lv === 'warn', risky: (r) => !!r.risk?.lv, trusted: (r) => !!r.risk?.trust,
  other: (r) => !ofWindows(r.cat),
  unsigned: (r) => !!r.sig && r.sig !== 'valid',
  running: (r) => r.state === 'running',
  on: (r) => r.on, off: (r) => !r.on, hidden: (r) => r.hidden, open: (r) => !r.undone,
};
const keeps = (which) => KEEP[which] || ((r) => r.cat === which);
function matches(...texts) { return !query || texts.some((t) => low(t).includes(query)); }

// ---- Biểu tượng ----

// Vẽ bằng canvas thay cho thẻ img: img không gửi được mã trang, còn địa chỉ blob: thì phải nới CSP.
const icons = new Map();
let fetching = 0;
const waiting = [];
function iconOf(path) {
  if (!icons.has(path)) {
    icons.set(path, new Promise((done) => { waiting.push([path, done]); pump(); }));
  }
  return icons.get(path);
}
async function pump() {
  if (fetching >= 3 || !waiting.length) return;
  fetching++;
  const [path, done] = waiting.shift();
  let img = null;
  try {
    const res = await call(`/api/icon?path=${encodeURIComponent(path)}`);
    if (res.status === 200) img = await createImageBitmap(await res.blob());
  } catch { /* không có biểu tượng thì vẽ khung trống */ }
  done(img);
  fetching--;
  pump();
}
function makeIcon() { return h('canvas', { class: 'ico none', width: 32, height: 32, 'aria-hidden': 'true' }); }
function setIcon(el, path) {
  if (el.path === path) return;
  el.path = path;
  el.classList.add('none');
  el.getContext('2d').clearRect(0, 0, 32, 32);
  if (!path) return;
  iconOf(path).then((img) => {
    if (!img || el.path !== path) return;
    el.getContext('2d').drawImage(img, 0, 0, 32, 32);
    el.classList.remove('none');
  });
}

// ---- Bảng ----

// opt là thứ tự nhường chỗ khi bảng hẹp: số nhỏ ẩn trước, 0 không bao giờ ẩn.
const cls = (c) => (c.num ? 'num' : null);
const NAME_WIDTH = 230;

class Grid {
  constructor(name, cols, sort, down) {
    this.name = name; this.cols = cols;
    const saved = (store.get(`sort.${name}`) || '').split(' ');
    const known = cols.some((c) => c.k === saved[0]);
    this.sort = known ? saved[0] : sort;
    this.down = known ? saved[1] === 'down' : !!down;
    this.open = new Set(); this.shown = new Map(); this.sel = null; this.hover = false;
    this.head = h('tr'); this.body = h('tbody');
    this.none = h('p', { class: 'empty', hidden: true });
    this.el = h('div', { class: `list-${name}` }, h('table', null, h('thead', null, this.head), this.body), this.none);
    for (const c of cols) {
      c.total = h('b'); c.total.hidden = !c.sum;
      const th = h('th', { scope: 'col', class: cls(c) },
        h('button', { type: 'button', title: T.tip[c.k] || null, onclick: () => this.sortBy(c.k) }, c.total, h('span', null, T.col[c.k])));
      if (c.w) th.style.width = `${c.w}px`;
      c.th = th;
      this.head.append(th);
    }
    this.body.addEventListener('pointerenter', () => { this.hover = true; });
    this.body.addEventListener('pointerleave', () => { this.hover = false; });
    this.body.addEventListener('keydown', (e) => this.key(e));
    this.mark();
  }
  // fit ẩn bớt cột phụ để cột Tên luôn đọc được.
  fit(width) {
    if (width === this.width) return;
    this.width = width;
    let room = width - NAME_WIDTH;
    for (const c of this.cols) { c.hide = false; room -= c.w || 0; }
    const spare = this.cols.filter((c) => c.opt).sort((a, b) => a.opt - b.opt);
    while (room < 0 && spare.length) { const c = spare.shift(); c.hide = true; room += c.w; }
    this.cols.forEach((c, i) => {
      c.th.hidden = c.hide;
      for (const e of this.shown.values()) if (e.cells) e.cells[i].hidden = c.hide;
    });
    this.el.classList.toggle('nostate', !!this.cols.find((c) => c.k === 'state')?.hide);
  }
  mark() { for (const c of this.cols) setAttr(c.th, 'aria-sort', c.k === this.sort ? (this.down ? 'descending' : 'ascending') : null); }
  sortBy(k) {
    const c = this.cols.find((x) => x.k === k);
    if (this.sort === k) this.down = !this.down;
    else { this.sort = k; this.down = !!c.num && k !== 'pid'; }
    store.set(`sort.${this.name}`, `${k} ${this.down ? 'down' : 'up'}`);
    this.mark(); this.hover = false; render();
  }
  arrange(list) {
    const c = this.cols.find((x) => x.k === this.sort);
    const val = new Map(list.map((l) => [l, c.val(l)]));
    const by = (a, b) => {
      const x = val.get(a), y = val.get(b);
      const d = typeof x === 'number' ? x - y : String(x).localeCompare(String(y), 'vi');
      return (this.down ? -d : d) || a.name.localeCompare(b.name, 'vi') || (a.key < b.key ? -1 : 1);
    };
    list.sort(by);
    // Đang rê chuột trên bảng thì giữ nguyên thứ tự, để dòng không chạy mất đúng lúc bấm.
    if (this.hover) {
      const at = new Map([...this.shown.keys()].map((k, i) => [k, i]));
      list.sort((a, b) => (at.get(a.key) ?? 1e9) - (at.get(b.key) ?? 1e9));
    }
    return list;
  }
  make(line) {
    if (line.section) {
      const td = h('td');
      return { tr: h('tr', { class: 'section' }, td), td };
    }
    const e = { cells: this.cols.map((c) => h('td', { class: cls(c), hidden: c.hide })) };
    e.twist = h('button', { class: 'twist', type: 'button', tabindex: -1, 'aria-label': T.expand, onclick: (ev) => { ev.stopPropagation(); this.toggle(line.key); } });
    e.icon = makeIcon(); e.t = h('span', { class: 't' }); e.n = h('span', { class: 'n' }); e.s = h('span', { class: 's' });
    e.tag = h('span', { class: 'tag' });
    e.st = h('span', { class: 'st' }); // thay cho cột Trạng thái khi cột đó bị ẩn
    e.cells[0].append(h('div', { class: 'what' }, e.twist, e.icon, e.t, e.n, e.tag, e.st, e.s));
    e.tr = h('tr', { tabindex: -1,
      onclick: () => this.select(line.key), ondblclick: () => this.toggle(line.key),
      oncontextmenu: (ev) => { ev.preventDefault(); this.select(line.key); openMenu(ev, e.tr); } }, ...e.cells);
    return e;
  }
  toggle(key) {
    const e = this.shown.get(key);
    if (!e || e.line.items.length < 2 || e.line.child) return;
    if (!this.open.delete(key)) this.open.add(key);
    render();
  }
  select(key) { this.sel = key; more = null; render(); }
  get line() { return this.shown.get(this.sel)?.line || null; }
  key(ev) {
    const keys = [...this.shown.values()].filter((e) => !e.line.section).map((e) => e.line.key);
    const at = keys.indexOf(this.sel);
    const go = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: keys.length - 1, PageDown: at + 15, PageUp: at - 15 }[ev.key];
    if (go !== undefined) {
      ev.preventDefault();
      this.select(keys[Math.min(keys.length - 1, Math.max(0, go))]);
      this.shown.get(this.sel)?.tr.focus();
    } else if ((ev.key === 'ArrowRight' && !this.open.has(this.sel)) || (ev.key === 'ArrowLeft' && this.open.has(this.sel))) {
      ev.preventDefault(); this.toggle(this.sel);
    } else if (ev.key === 'Delete') run('stop');
  }
  // paint chỉ sửa những ô đã đổi, để bảng vài trăm dòng cập nhật liên tục mà vẫn nhẹ.
  paint(lines, empty) {
    const keep = new Set(lines.map((l) => l.key));
    for (const [k, e] of this.shown) if (!keep.has(k)) { e.tr.remove(); this.shown.delete(k); }
    if (this.sel && !keep.has(this.sel)) this.sel = null;
    let at = this.body.firstElementChild;
    const next = new Map();
    const first = this.sel || lines.find((l) => !l.section)?.key;
    for (const line of lines) {
      const e = this.shown.get(line.key) || this.make(line);
      e.line = line;
      if (line.section) setText(e.td, line.name);
      else this.update(e, line, first);
      if (e.tr === at) at = at.nextElementSibling;
      else this.body.insertBefore(e.tr, at);
      next.set(line.key, e);
    }
    this.shown.clear();
    for (const [k, e] of next) this.shown.set(k, e); // giữ đúng thứ tự đang hiện
    for (const c of this.cols) if (c.sum) setText(c.total, c.sum());
    this.none.hidden = lines.length > 0;
    setText(this.none, empty);
  }
  update(e, line, first) {
    const many = line.items.length > 1 && !line.child;
    e.twist.classList.toggle('off', !many);
    if (many) setAttr(e.twist, 'aria-expanded', String(this.open.has(line.key)));
    setIcon(e.icon, line.icon || '');
    setText(e.t, line.name);
    setText(e.n, many ? `(${line.items.length})` : '');
    setText(e.s, line.sub || '');
    const lv = tab === 'safety' ? '' : riskOf(line)?.lv || '', far = (line.data || line.first).cat === 'remote';
    e.tag.hidden = !lv && !far;
    e.tag.classList.toggle('danger', lv === 'danger');
    if (!e.tag.hidden) { setText(e.tag, lv ? T.level[lv] : T.remoteTag); setAttr(e.tag, 'title', lv ? T.signs : T.cat.remote); }
    setText(e.st, line.data ? '' : stateOf(line.items));
    setAttr(e.cells[0], 'title', line.sub ? `${line.name}\n${line.sub}` : line.name);
    this.cols.forEach((c, i) => {
      if (!i) return;
      const v = c.get(line), text = Array.isArray(v) ? v[0] : v, td = e.cells[i];
      setText(td, text);
      if (Array.isArray(v)) { td.classList.toggle('quiet', v[1] === 'quiet'); td.classList.toggle('warn', v[1] === 'warn'); }
      if (c.heat) setAttr(td, 'data-heat', String(c.heat(line)));
      else if (!c.num) setAttr(td, 'title', text || null);
    });
    e.tr.classList.toggle('child', !!line.child);
    e.tr.classList.toggle('on', line.key === this.sel);
    setAttr(e.tr, 'aria-selected', String(line.key === this.sel));
    e.tr.tabIndex = line.key === first ? 0 : -1;
  }
}

// riskOf lấy phần đáng lo nhất trong một dòng có nhiều tiến trình.
const riskOf = (l) => l.items.reduce((top, x) => (x.risk && (!top || x.risk.score > top.score) ? x.risk : top), null);
const levelOf = (r) => (r.trust && !r.lv ? T.trusted : T.level[r.lv || '']);
const gpuCol = { k: 'gpu', w: 60, num: true, opt: 2, val: (l) => l.gpu, get: (l) => (l.gpu ? pct(l.gpu) : ''), heat: (l) => step(l.gpu, 0.5, 5, 20, 50) };

const step = (v, ...at) => at.filter((x) => v >= x).length;
const sum = (k) => { let t = 0; for (const r of rows.values()) t += k(r); return t; };
const cpuCol = { k: 'cpu', w: 68, num: true, val: (l) => l.cpu, get: (l) => pct(l.cpu), heat: (l) => step(l.cpu, 0.5, 3, 10, 30) };
const memCol = { k: 'mem', w: 80, num: true, val: (l) => l.mem, get: (l) => bytes(l.mem), heat: (l) => step((100 * l.mem) / (info.machine?.memTotal || 1), 0.4, 1.5, 5, 15) };
const pidCol = { k: 'pid', w: 66, num: true, opt: 2, val: (l) => (l.items.length > 1 ? 0 : +pidOf(l.first.id)), get: (l) => (l.items.length > 1 ? '' : pidOf(l.first.id)) };
const stateCol = { k: 'state', w: 108, opt: 1, val: (l) => stateOf(l.items), get: (l) => [stateOf(l.items), l.items.some((r) => r.hung) ? 'warn' : ''] };
const textCol = (k, w, get, opt = 2) => ({ k, w, opt, get, val: (l) => { const v = get(l); return Array.isArray(v) ? v[0] : v; } });

const whenOf = (x) => (x.when || []).map((k) => T.when[k]).join(', ') || T.whenNone;
const grids = {
  procs: new Grid('procs', [
    { k: 'name', val: (l) => l.name },
    { ...stateCol }, textCol('pub', 158, (l) => publisher(l.first, l.first.path), 4), { ...pidCol },
    { ...cpuCol, sum: () => pct(info.cpu) },
    { ...gpuCol },
    { ...memCol, sum: () => pct((100 * (info.machine?.memUsed || 0)) / (info.machine?.memTotal || 1)) },
    { k: 'io', w: 92, num: true, opt: 3, val: (l) => l.io, get: (l) => (l.io ? speed(l.io) : '0'), heat: (l) => step(l.io, 5e4, 1e6, 1e7, 1e8), sum: () => speed(sum((r) => (r.rd || 0) + (r.wr || 0))) },
    { k: 'net', w: 88, num: true, opt: 3, val: (l) => l.net, get: (l) => (l.net ? bits(l.net) : ''), heat: (l) => step(l.net, 1e4, 1.25e5, 1.25e6, 1.25e7), sum: () => bits((info.now?.nets || []).reduce((t, n) => t + n[0] + n[1], 0)) },
  ], 'name'),
  details: new Grid('details', [
    { k: 'name', val: (l) => l.name }, { ...pidCol, opt: 9 }, { ...stateCol, opt: 6 }, textCol('user', 100, (l) => l.first.user || '', 7),
    { ...cpuCol }, { ...memCol },
    { k: 'time', w: 114, num: true, opt: 5, val: (l) => l.first.time, get: (l) => clock(l.first.time) },
    { k: 'thr', w: 64, num: true, opt: 2, val: (l) => l.first.thr, get: (l) => n0.format(l.first.thr) },
    { k: 'hnd', w: 74, num: true, opt: 1, val: (l) => l.first.hnd, get: (l) => n0.format(l.first.hnd) },
    textCol('arch', 84, (l) => l.first.arch || '', 3), textCol('admin', 118, (l) => (l.first.elev ? T.yes : l.first.user ? T.no : ''), 4),
    textCol('about', 200, (l) => aboutOf(l.first) || l.first.title || '', 8),
  ], 'name'),
  startup: new Grid('startup', [
    { k: 'name', val: (l) => l.name }, textCol('state', 90, (l) => (l.data.on ? T.on : [T.off, 'quiet']), 0),
    textCol('pub', 170, (l) => l.pub, 4), textCol('cat', 150, (l) => T.cat[l.data.cat], 3), textCol('from', 190, (l) => T.from[l.data.from]),
    textCol('path', 220, (l) => l.data.path || '', 1),
  ], 'name'),
  tasks: new Grid('tasks', [
    { k: 'name', val: (l) => l.name }, textCol('state', 90, (l) => [T.taskState[l.data.state] || '', l.data.on ? '' : 'quiet'], 0),
    textCol('when', 150, (l) => whenOf(l.data), 3), { k: 'last', w: 150, opt: 1, val: (l) => l.data.last || 0, get: (l) => (l.data.last ? when.format(new Date(l.data.last)) : [T.never, 'quiet']) },
    textCol('cat', 150, (l) => T.cat[l.data.cat], 4), textCol('pub', 170, (l) => l.pub, 2),
  ], 'name'),
  safety: new Grid('safety', [
    { k: 'name', val: (l) => l.name }, textCol('level', 110, (l) => [levelOf(l.data.risk), l.data.risk.lv ? 'warn' : 'quiet'], 0), { k: 'score', w: 70, num: true, val: (l) => l.data.risk.score, get: (l) => String(l.data.risk.score) },
    textCol('kind', 210, (l) => T.kind[l.data.kind], 1),
  ], 'score', true),
  hardware: new Grid('hardware', [
    { k: 'name', val: (l) => l.name }, textCol('state', 140, (l) => [T.hw.state[l.data.state], l.data.state === 'good' ? '' : l.data.state === 'unknown' ? 'quiet' : 'warn'], 0),
    { k: 'temp', w: 92, num: true, val: (l) => l.data.temp || 0, get: (l) => (l.data.temp ? T.hw.degrees(l.data.temp) : '') }, textCol('note', 260, (l) => l.note, 1),
  ]),
  history: new Grid('history', [
    { k: 'name', val: (l) => l.name }, textCol('what', 180, (l) => l.data.title, 0), { k: 'at', w: 145, num: true, val: (l) => l.data.at, get: (l) => when.format(new Date(l.data.at)) },
    textCol('undone', 170, (l) => (l.data.undone ? [T.undone, 'quiet'] : T.canUndo), 1),
  ], 'at', true),
  services: new Grid('services', [
    { k: 'name', val: (l) => l.name }, { k: 'pid', w: 66, num: true, opt: 2, val: (l) => l.data.pid || 0, get: (l) => (l.data.pid ? String(l.data.pid) : '') },
    textCol('state', 104, (l) => [T.svc[l.data.state] || '', l.data.state === 'running' ? '' : 'quiet'], 0),
    textCol('start', 116, (l) => T.startType[l.data.start] || ''), textCol('cat', 150, (l) => T.cat[l.data.cat]),
    textCol('pub', 190, (l) => l.pub, 1), textCol('user', 170, (l) => l.data.user || '', 1),
  ], 'name'),
};
// Cột trạng thái có khi là chữ thường, có khi kèm kiểu; đưa về một dạng để kiểu cũ không còn sót lại.
for (const g of Object.values(grids)) {
  for (const c of g.cols) if (c.get && !c.num) { const get = c.get; c.get = (l) => { const v = get(l); return Array.isArray(v) ? v : [v, '']; }; }
}

const sub = (l) => {
  const r = l.first;
  if (low(r.name) === 'svchost.exe' && r.svc) return '';
  return l.items.find((x) => x.win)?.win || aboutOf(r) || (r.title && low(r.title) !== low(r.name) ? r.name : '');
};
const lineOf = {
  procs() {
    const list = [...rows.values()].filter(keeps(filter.procs)).filter((r) => matches(r.name, r.title, r.signer, r.path, r.win, r.svc, pidOf(r.id)));
    const g = grids.procs, all = programs(list), out = [];
    for (const kind of ['app', 'bg', 'windows']) {
      const part = g.arrange(all.filter((x) => x.kind === kind));
      if (!part.length) continue;
      out.push({ key: `:${kind}`, section: true, name: T.sectionCount(T.sections[kind], part.length) });
      for (const p of part) {
        p.icon = p.first.path; p.sub = sub(p);
        out.push(p);
        if (p.items.length < 2 || !g.open.has(p.key)) continue;
        // Mã dòng con phải khác dòng cha: svchost.exe dùng luôn mã tiến trình làm mã nhóm.
        out.push(...g.arrange(p.items.map((r) => single(r, { key: `${p.key}>${r.id}`, child: true, icon: r.path, sub: r.win || (r.title ? r.name : '') }))));
      }
    }
    return out;
  },
  details() {
    const list = [...rows.values()].filter(keeps(filter.details)).filter((r) => matches(r.name, r.title, r.signer, r.path, r.user, r.svc, pidOf(r.id)));
    return grids.details.arrange(list.map((r) => single(r, { name: r.name, icon: r.path })));
  },
  startup: () => extra('startup', (x) => ({ key: startupKey(x), name: x.file?.title || x.name, sub: x.file?.title && low(x.file.title) !== low(x.name) ? x.name : '' })),
  tasks: () => extra('tasks', (x) => ({ key: x.id, name: base(x.id), sub: x.id.slice(0, x.id.lastIndexOf('\\')) })),
  safety: () => extra('safety', (x) => ({ key: x.risk.key + x.kind + x.where, name: x.kind === 'run' ? x.value : x.kind === 'tasks' || x.kind === 'task' ? base(x.name) : x.name,
    sub: x.risk.signs.map((s) => T.sign[s.k][0]).join('. ') })),
  hardware: () => (lists.hardware || []).length ? partLines() : [],
  history: () => extra('history', (x) => ({ key: String(x.id), name: x.name, sub: '' })),
  services: () => extra('services', (x) => ({ key: x.name, name: x.display || x.name, sub: x.name })),
};
const partName = (x) => (x.kind === 'disk' ? T.hw.disk(x.name) : x.kind === 'faults' ? T.hw.faults[x.id] : x.kind === 'ram' ? `RAM ${x.slot || ''}` : x.name || T.hw.kind[x.kind]);
function partLines() {
  const note = (x) => {
    if (x.kind === 'disk') return [x.media && T.hw.media[x.media], bytes(x.size), x.wear !== undefined && T.hw.worn(x.wear)];
    if (x.kind === 'battery') return [x.charge !== undefined && pct(x.charge), x.design && T.hw.left(Math.min(100, (100 * x.full) / x.design))];
    if (x.kind === 'ram') return [x.media, bytes(x.size), x.speed && T.hw.mts(x.speed)];
    if (x.kind === 'gpu') return [x.size && bytes(x.size), x.driver && `driver ${x.driver}`];
    return [T.hw.times(x.count || 0)];
  };
  const list = lists.hardware.filter((x) => filter.hardware === 'all' || x.state === 'warn' || x.state === 'bad');
  const lines = list.map((x) => ({ key: x.id, name: partName(x), sub: x.kind === 'disk' ? x.model : '', data: x, items: [x], part: x.kind, note: note(x).filter(Boolean).join(', ') })).filter((l) => matches(l.name, l.sub, l.note));
  // Giữ đúng thứ tự nhóm khi chưa chọn cột nào để xếp.
  return grids.hardware.sort ? grids.hardware.arrange(lines) : lines;
}
const startupKey = (x) => `${x.from}|${x.cmd || ''}|${x.name}`;
function flat(x) { // đưa thông tin file về cùng dạng với dòng tiến trình
  const s = x.file?.sig;
  return { sig: s?.state, signer: s?.signer, ms: s?.ms, missing: s?.code === 2 || s?.code === 3 };
}
function extra(name, about) {
  const list = (lists[name] || []).filter(keeps(filter[name])).map((x) => {
    const f = flat(x);
    x.path ||= '';
    return { ...about(x), data: x, items: [x], icon: x.path, pub: x.from === 'store' ? ['', ''] : x.inline ? [T.via(x.via), 'warn'] : publisher(f, x.path) };
  });
  return grids[name].arrange(list.filter((l) => matches(l.name, l.sub, l.pub[0], l.data.path, l.data.cmd, l.data.about, String(l.data.pid || ''))));
}

// ---- Lệnh ----

const grid = () => grids[tab];
const picked = () => grid()?.line || null;
const pathOf = (l) => (l ? (l.data ? l.data.path : l.first.path) || '' : '');
const isProc = () => tab === 'procs' || tab === 'details';
const lockedLine = (l) => l.items.some((r) => r.lock);

function commandsFor(l) {
  const frozen = l && isProc() && l.items.every((r) => r.susp);
  const canAct = !!l && isProc() && !lockedLine(l) && !asking;
  const act = isProc() ? [[frozen ? 'resume' : 'suspend', canAct], ['stop', canAct]] : [];
  const x = l?.data, may = !!x && !x.lock && !x.prot && !asking;
  if (tab === 'startup' || tab === 'tasks') act.push([x && !x.on ? 'enable' : 'disable', may && x.from !== 'wmi']);
  if (tab === 'services') act.push([x && x.state === 'stopped' ? 'start' : 'halt', may && x.state !== 'pending' && !(x.state === 'stopped' && x.start === 'disabled')], ['mode', may], ['goProc', !!x?.pid]);
  if (tab === 'hardware') return [];
  if (tab === 'safety') return [[x?.risk.trust ? 'untrust' : 'trust', !!x && !asking], ['goItem', !!x && !!GO[x.kind]], ['reveal', !!pathOf(l)]];
  if (tab === 'history') return [['undo', !!x && !x.undone && !asking]];
  return [...act, ['reveal', !!pathOf(l)]];
}
// Mục trong tab An toàn dẫn tới dòng tương ứng ở tab khác, nơi có nút dừng hoặc tắt.
const GO = { proc: 'details', svc: 'services', startup: 'startup', tasks: 'tasks' };
const ACT = {
  trust: () => act('trust', '/api/trust', (l) => ({ key: l.data.risk.key, on: true }), (l) => T.did.trust(l.name)),
  untrust: () => act('untrust', '/api/trust', (l) => ({ key: l.data.risk.key, on: false }), (l) => T.did.untrust(l.name)),
  async goItem() {
    const x = picked().data, to = GO[x.kind];
    go(to);
    if (to in lists && !lists[to]) await load(to);
    const hit = x.kind === 'startup' ? lists.startup?.find((s) => s.id === x.where) : null;
    jump(to, x.kind === 'startup' ? hit && startupKey(hit) : x.where);
  },
  stop: () => send('stop'), suspend: () => send('suspend'), resume: () => send('resume'),
  enable: () => change('enable', kindOf(), 'on'), disable: () => change('disable', kindOf(), 'off'),
  start: () => change('start', 'run', 'running'), halt: () => change('halt', 'run', 'stopped'),
  mode() {
    const l = picked(), now = l.data.start === 'trigger' ? 'manual' : l.data.start, at = $('commands').querySelector('[data-act="mode"]').getBoundingClientRect();
    showMenu(['auto', 'delayed', 'manual', 'disabled'].map((k) => [T.state[k], k !== now, () => change('mode', 'mode', k)]), at.left, at.bottom + 4, grids.services.shown.get(l.key)?.tr);
  },
  undo: () => act('undo', '/api/undo', (l) => ({ id: l.data.id }), (l) => T.undoneOne(l.name)),
  async reveal() {
    const res = await post('/api/reveal', { path: pathOf(picked()) });
    if (!res.ok) toast(await why(res));
  },
  async copy() { await navigator.clipboard.writeText(pathOf(picked())); toast(T.copied); },
  goDetails() { const id = picked().first.id; go('details'); jump('details', id); },
  goProc() {
    const pid = String(picked().data.pid);
    const r = [...rows.values()].find((x) => pidOf(x.id) === pid);
    if (r) { go('details'); jump('details', r.id); }
  },
};
function run(name) {
  const l = picked();
  if (l && (name === 'copy' || name === 'goDetails' || commandsFor(l).some(([k, on]) => k === name && on))) ACT[name]();
}
function jump(name, key) {
  query = ''; $('search').value = ''; filter[name] = 'all';
  render();
  grids[name].select(key);
  const e = grids[name].shown.get(key);
  e?.tr.scrollIntoView({ block: 'center' });
  e?.tr.focus({ preventScroll: true });
}

function renderCommands() {
  const box = $('commands');
  if (!grid()) { box.replaceChildren(); box.shape = ''; return; }
  const list = commandsFor(picked());
  const shape = `${tab} ${list.map((x) => x[0])}`;
  if (box.shape !== shape) {
    const had = box.contains(document.activeElement) && document.activeElement.dataset.act;
    box.shape = shape;
    const names = T.filters[tab];
    const select = h('select', { 'aria-label': T.show, onchange: (e) => { filter[tab] = e.target.value; render(); } },
      ...Object.keys(names).map((k) => h('option', { value: k }, names[k])));
    box.replaceChildren(
      ...list.map(([k]) => h('button', { class: 'cmd', type: 'button', 'data-act': k, onclick: () => run(k) }, glyph(k), h('span', null, T[k]))),
      h('label', { class: 'pick' }, T.show, select));
    if (had) box.querySelector(`[data-act="${had === 'suspend' ? 'resume' : had === 'resume' ? 'suspend' : had}"]`)?.focus();
  }
  list.forEach(([, on], i) => { box.children[i].disabled = !on; });
  box.querySelector('select').value = filter[tab];
}

let menuFrom = null;
function openMenu(ev, tr) {
  const l = picked();
  if (!l) return;
  const list = [...commandsFor(l), ['copy', !!pathOf(l)]];
  if (tab === 'procs') list.push(['goDetails', true]);
  // Mở bằng bàn phím thì không có tọa độ chuột, lấy vị trí của dòng.
  const r = tr.getBoundingClientRect();
  showMenu(list.map(([k, on]) => [T[k], on, () => run(k)]), ev.clientX || r.left + 60, ev.clientY || r.bottom, tr);
}
function showMenu(list, x, y, from) {
  const m = $('menu');
  m.replaceChildren(...list.map(([text, on, go]) => h('button', { type: 'button', role: 'menuitem', disabled: !on, onclick: () => { closeMenu(); go(); } }, text)));
  m.hidden = false;
  menuFrom = from;
  m.style.left = `${Math.min(x, innerWidth - m.offsetWidth - 8)}px`;
  m.style.top = `${Math.min(y, innerHeight - m.offsetHeight - 8)}px`;
  m.querySelector('button:not(:disabled)')?.focus();
}
function closeMenu() {
  if ($('menu').hidden) return;
  const back = $('menu').contains(document.activeElement);
  $('menu').hidden = true;
  if (back) menuFrom?.focus({ preventScroll: true });
}

function call(url, opt = {}) { return fetch(url, { cache: 'no-store', ...opt, headers: { 'X-S-Ware': page, ...opt.headers } }); }
function post(url, body) { return call(url, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) }); }
async function why(res) { try { return T.errors[(await res.json()).error] || T.errors.failed; } catch { return T.errors.failed; } }

function send(action) {
  return act(action, '/api/process', (l) => ({ ids: [...l.items].sort((a, b) => a.at - b.at).map((r) => r.id), action }), (l) => T.did[action](l.name));
}
const kindOf = () => (tab === 'tasks' ? 'task' : 'startup');
const change = (name, kind, to) => act(name, '/api/change', (l) => ({ kind, id: kind === 'run' || kind === 'mode' ? l.data.name : l.data.id, to }),
  (l) => T.did[name](l.name) + (kind === 'mode' && l.data.state === 'running' && to === 'disabled' ? `. ${T.stillRuns}` : ''));

// act gửi một việc cần người dùng xác nhận, rồi đọc lại danh sách để thấy kết quả thật.
async function act(name, url, body, done) {
  const l = picked();
  if (asking || !l) return;
  asking = true;
  toast(T.waiting, true);
  render();
  let text;
  try {
    const res = await post(url, body(l));
    text = res.ok ? done(l) : await why(res);
  } catch {
    text = T.errors.failed;
  }
  asking = false;
  toast(text);
  render();
  if (url !== '/api/process' && tab in lists) load(tab);
}

let toastTimer;
function toast(text, stay) {
  $('toast').textContent = text;
  $('toast').hidden = false;
  clearTimeout(toastTimer);
  if (!stay) toastTimer = setTimeout(() => { $('toast').hidden = true; }, 6000);
}
function notice(text) { $('notice').textContent = text || ''; $('notice').hidden = !text; }

// Kẻ lừa đảo hay nhờ nạn nhân tự cài phần mềm điều khiển từ xa, nên nhắc ở mọi tab khi nó đang chạy.
let seenRemote = '';
function renderRemote() {
  const names = [...new Set([...rows.values()].filter((r) => r.cat === 'remote').map(titleOf))].sort().join(', ');
  $('remote').hidden = !names || names === seenRemote;
  if ($('remote').hidden || $('remote').names === names) return;
  $('remote').names = names;
  $('remote').replaceChildren(h('span', null, T.remoteOn(names)),
    h('button', { class: 'link', type: 'button', onclick: () => { go('procs'); filter.procs = 'remote'; render(); } }, T.show),
    h('button', { class: 'link', type: 'button', onclick: () => { seenRemote = names; renderRemote(); } }, T.hide));
}

// Chỉ nhắc về chương trình đang chạy; phần còn lại nằm trong tab An toàn.
let seenRisk = '';
function renderRisk() {
  const names = [...new Set([...rows.values()].filter((r) => r.risk?.lv).map(titleOf))].sort().join(', ');
  $('risk').hidden = !names || names === seenRisk || tab === 'safety';
  if ($('risk').hidden || $('risk').names === names) return;
  $('risk').names = names;
  $('risk').replaceChildren(h('span', null, T.riskOn(names)),
    h('button', { class: 'link', type: 'button', onclick: () => go('safety') }, T.show),
    h('button', { class: 'link', type: 'button', onclick: () => { seenRisk = names; renderRisk(); } }, T.hide));
}

// ---- Bảng chi tiết ----

let more = null;    // { id, data } hỏi riêng cho tiến trình đang chọn
let asked = 0;
async function askMore(id) {
  if (more?.id === id && Date.now() - asked < 4000) return;
  asked = Date.now();
  if (more?.id !== id) more = { id, data: null };
  try {
    const res = await call(`/api/detail?id=${encodeURIComponent(id)}`);
    if (res.ok && more?.id === id) { more.data = await res.json(); renderDetail(); }
  } catch { /* nhịp sau hỏi lại */ }
}

// Mỗi mục là [nhãn, chữ, dựng?]. Chữ không đổi thì không vẽ lại, để người dùng bôi đen sao chép được.
let panel = null;
function renderDetail() {
  const box = $('detail'), l = picked();
  box.hidden = !l;
  if (!l) { panel = null; return; }
  const parts = l.data ? aboutItem(l) : aboutProc(l), risk = riskOf(l);
  if (risk) parts.unshift({ title: T.signs, list: risk.signs.map((s) => [`${T.sign[s.k][0]} (${T.points(s.p)}${s.hard ? `, ${T.hard}` : ''})`, T.sign[s.k][1](s.d || '')]), wide: true });
  const shape = `${tab}|${l.key}|${parts.map((p) => `${p.title}:${p.list.map((x) => x[0])}`)}`;
  if (panel?.shape !== shape) {
    const top = panel?.key === l.key ? box.scrollTop : 0;
    const focus = panel?.key === l.key && box.contains(document.activeElement);
    panel = { shape, key: l.key, icon: makeIcon(), name: h('h2'), sub: h('p'), hint: h('p', { class: 'hint' }), cells: new Map() };
    const close = h('button', { class: 'close', type: 'button', 'aria-label': T.d.close, onclick: () => { grid().sel = null; render(); } }, '×');
    box.replaceChildren(h('div', { class: 'head' }, panel.icon, h('div', null, panel.name, panel.sub), close), panel.hint);
    for (const p of parts) {
      const dl = h('dl');
      for (const [k] of p.list) {
        const dd = h('dd', { class: p.wide ? 'wide' : null });
        if (p.wide) { panel.cells.set(`${p.title}|${k}`, dd); dl.append(h('dt', { class: 'wide' }, k), dd); continue; }
        panel.cells.set(`${p.title}|${k}`, dd);
        if (k) dl.append(h('dt', null, k));
        else dd.style.gridColumn = '1 / -1';
        dl.append(dd);
      }
      box.append(h('h3', null, p.title), dl);
    }
    box.scrollTop = top;
    if (focus) close.focus();
  }
  setIcon(panel.icon, pathOf(l)); panel.icon.hidden = tab === 'hardware';
  setText(panel.name, l.name);
  setText(panel.sub, l.data ? l.data.about || l.sub || '' : aboutOf(l.first) || l.first.name);
  const tip = isProc() && lockedLine(l) ? T.locked : hintOf(l);
  panel.hint.hidden = !tip;
  setText(panel.hint, tip);
  for (const p of parts) {
    for (const [k, text, make] of p.list) {
      const dd = panel.cells.get(`${p.title}|${k}`);
      if (dd.was === text) continue;
      dd.was = text;
      if (make) dd.replaceChildren(make());
      else dd.textContent = text;
    }
  }
}

function hintOf(l) {
  const x = l.data || l.first;
  if (tab === 'safety') return T.safetyHint[x.risk.lv || ''];
  if (tab === 'hardware') return x.state === 'unknown' ? T.hw.unsure : x.why ? x.why.map((k) => T.hw.why[k]).join('\n') : T.hw.fine[x.kind];
  if (tab === 'history' || x.from === 'store') return '';
  if (l.data && x.prot) return T.protectedItem;
  if (x.inline) return `${T.inline}. ${T.hint.unknown}`;
  return (tab === 'services' && ofWindows(x.cat) && x.cat !== 'core' && LOSE[low(x.name).replace(/_[0-9a-f]+$/, '')]) || T.hint[x.cat] || '';
}

function fileFacts(f, path, cmd) {
  const out = [[T.d.path, path || T.d.noPath, () => h('div', null, path || T.d.noPath,
    path ? h('div', { class: 'links' }, h('button', { class: 'link', type: 'button', onclick: () => run('reveal') }, T.reveal), h('button', { class: 'link', type: 'button', onclick: () => run('copy') }, T.copy)) : null)]];
  if (cmd) out.push([T.d.cmd, cmd]);
  if (path && f) {
    const s = f.sig;
    let text = T.sigLong[s.state] || T.sigValid;
    if (s.code === 2 || s.code === 3) text = T.missing;
    else if (s.pkg && s.state === 'valid') text = T.sigPackage;
    else if (s.ms) text = T.sigMicrosoft;
    else if (s.state === 'valid' && /^microsoft (corporation|windows)$/i.test(s.signer || '')) text = T.sigFake;
    out.push([T.d.sig, text]);
    if (s.signer) out.push([T.d.signer, s.signer]);
    if (f.pkg) out.push([T.d.pkg, f.pkg]);
    if (f.version) out.push([T.d.version, f.version]);
    if (f.company) out.push([T.d.company, f.company]);
    if (f.size) out.push([T.d.size, bytes(f.size)], [T.d.modified, when.format(new Date(f.modified))]);
  } else if (path) out.push([T.d.sig, T.checking]);
  return out;
}

function aboutProc(l) {
  const r = l.first, d = more?.id === r.id ? more.data : null, many = l.items.length > 1;
  const add = (k) => l.items.reduce((t, x) => t + (x[k] || 0), 0);
  const win = l.items.find((x) => x.win)?.win;
  const use = [['CPU', pct(l.cpu)], [T.col.mem, bytes(l.mem)], [T.d.ws, bytes(add('ws'))], [T.d.commit, bytes(add('com'))],
    [T.d.read, speed(add('rd'))], [T.d.write, speed(add('wr'))], [T.col.net, bits(add('net'))], [T.col.thr, n0.format(add('thr'))], [T.col.hnd, n0.format(add('hnd'))], [T.col.time, clock(add('time'))]];
  if (many) use.unshift([T.d.count, n0.format(l.items.length)]);
  const par = r.par && rows.get(r.par);
  const proc = [['PID', pidOf(r.id)], [T.col.state, stateOf(l.items) || T.running]];
  if (win) proc.push([T.d.window, win]);
  if (r.svc) proc.push([T.d.services, r.svc]);
  proc.push([T.d.parent, par ? `${titleOf(par)} (PID ${pidOf(par.id)})` : T.d.parentGone, par
    ? () => h('button', { class: 'link', type: 'button', onclick: () => { go('details'); jump('details', par.id); } }, `${titleOf(par)} (PID ${pidOf(par.id)})`)
    : undefined]);
  if (r.at) proc.push([T.d.started, when.format(new Date(r.at))]);
  if (r.user) proc.push([T.col.user, r.user], [T.col.admin, r.elev ? T.yes : T.no]);
  if (r.arch) proc.push([T.col.arch, r.arch]);
  if (d?.prio) proc.push([T.d.prio, T.prio[d.prio]]);
  const parts = [{ title: T.d.use, list: use }, { title: T.d.file, list: fileFacts(d?.file, r.path, d?.cmd) }, { title: T.d.proc, list: proc }];
  if (d) parts.push({ title: T.d.net, list: [['', JSON.stringify(d.conns), () => connList(d.conns)]] });
  return parts;
}
function connList(list) {
  if (!list.length) return T.d.noNet;
  const most = 30, sorted = [...list].sort((a, b) => !a.remote - !b.remote);
  const items = sorted.slice(0, most).map((c) => h('li', null, c.remote || c.local, ' ', h('span', null, T.tcp[c.state])));
  if (list.length > most) items.push(h('li', null, T.d.more(list.length - most)));
  return h('ul', { class: 'conns' }, ...items);
}
function aboutItem(l) {
  const x = l.data, list = [];
  if (tab === 'history') {
    const step = (c) => `${c.id}: ${c.kind === 'startup' ? x.title : `${T.state[c.from] || c.from}, ${T.state[c.to] || c.to}`}`;
    return [{ title: T.tabs.history, list: [[T.col.what, x.title], [T.col.at, when.format(new Date(x.at))], [T.col.undone, x.undone ? T.undone : T.canUndo], [T.changedTo, x.changes.map(step).join('\n')]] }];
  }
  if (tab === 'hardware') {
    const f = T.hw.f, add = (k, v, show = String) => { if (v !== undefined && v !== '') list.push([f[k], show(v)]); };
    list.push([T.col.state, T.hw.state[x.state]]);
    add('kind', x.media && (T.hw.media[x.media] || x.media)); add('model', x.model); add('maker', x.maker); add('slot', x.slot); add(x.kind === 'gpu' ? 'memory' : 'kind', x.kind === 'gpu' && x.size ? x.size : undefined, bytes);
    if (x.kind !== 'gpu' && x.size) list.push([T.d.size, bytes(x.size)]);
    add('temp', x.temp, T.hw.degrees); add('wear', x.wear, pct); add('spare', x.spare, pct); add('written', x.written, bytes); add('read', x.read, bytes); add('hours', x.hours, T.hw.hours); add('unsafe', x.unsafe, T.hw.times);
    if (x.bus === 'nvme') add('errors', x.errors || 0, T.hw.times);
    add('charge', x.charge, pct); if (x.power) list.push([f.power, T.hw.power[x.power]]); add('full', x.full, T.hw.wh); add('design', x.design, T.hw.wh); add('cycles', x.cycles, T.hw.times);
    add('speed', x.speed, T.hw.mts); add('rated', x.rated, T.hw.mts); add('driver', x.driver); add('date', x.date, (v) => new Intl.DateTimeFormat('vi-VN', { dateStyle: 'short' }).format(new Date(v))); add('fan', x.fan, T.hw.rpm);
    if (x.kind === 'faults') { add('count', x.count || 0, T.hw.times); add('last', x.last, (v) => when.format(new Date(v))); }
    return [{ title: T.hw.kind[x.kind], list }];
  }
  if (tab === 'safety') {
    const facts = [[T.col.kind, T.kind[x.kind]], [T.col.level, levelOf(x.risk)], [T.col.score, String(x.risk.score)]];
    if (x.kind !== 'proc') facts.push([T.col.from, x.where]);
    if (x.value) facts.push([T.d.cmd, x.value]);
    return [{ title: T.tabs.safety, list: facts }, ...(x.path ? [{ title: T.d.file, list: x.file ? fileFacts(x.file, x.path) : [[T.d.path, x.path]] }] : [])];
  }
  if (tab === 'services') {
    list.push([T.d.name, x.name], [T.col.state, T.svc[x.state] || ''], [T.col.start, T.startType[x.start] || T.d.noPath]);
    if (x.pid) list.push(['PID', String(x.pid)]);
    if (x.user) list.push([T.col.user, x.user]);
  } else if (tab === 'tasks') {
    list.push([T.d.where, l.sub || '\\'], [T.col.state, T.taskState[x.state] || ''], [T.col.when, whenOf(x)], [T.col.last, x.last ? when.format(new Date(x.last)) : T.never]);
    if (x.last) list.push([T.d.result, x.result === 0 ? T.d.good : `0x${x.result.toString(16).toUpperCase()}`]);
    if (x.next) list.push([T.d.next, when.format(new Date(x.next))]);
    if (x.user) list.push([T.col.user, x.user]);
    list.push([T.col.admin, x.elev || x.user === 'SYSTEM' ? T.yes : T.no], [T.d.hidden, x.hidden ? T.yes : T.no]);
    if (x.also) list.push([T.d.also, x.also.join('\n')]);
    if (x.author) list.push([T.d.author, x.author]);
  } else list.push([T.col.state, x.on ? T.on : T.off], [T.col.from, T.from[x.from]]);
  if (x.via) list.push([T.d.via, x.inline ? `${T.via(x.via)}. ${T.inline}` : T.via(x.via)]);
  list.push([T.col.cat, T.cat[x.cat]]);
  return [{ title: T.tabs[tab], list }, { title: T.d.file, list: x.from === 'store' ? [[T.d.name, x.cmd]] : fileFacts(x.file, x.path, x.cmd) }];
}

// ---- Hiệu năng ----

let device = 'cpu', eachCore = false, sheet = null;
const SPAN = 60;
function devices() {
  const m = info.machine;
  if (!m) return [];
  const p = info.now || {};
  return [
    { id: 'cpu', tone: 'cpu', name: T.perf.cpu, line: pct(p.cpu || 0), max: 100, val: (x) => [x.cpu] },
    { id: 'mem', tone: 'mem', name: T.perf.mem, line: `${bytes(m.memUsed)} trên ${bytes(m.memTotal)}`, max: 100, val: (x) => [x.mem] },
    ...m.disks.map((d, i) => ({ id: `disk${i}`, tone: 'disk', name: T.hw.disk(d.name), line: `${pct(p.disks?.[i]?.[0] || 0)}, ${d.model}`, max: 100, val: (x) => [x.disks?.[i]?.[0]], disk: d, i })),
    ...m.nets.map((d, i) => ({ id: `net${i}`, tone: 'net', name: d.name, line: `↓ ${bits(p.nets?.[i]?.[0] || 0)}  ↑ ${bits(p.nets?.[i]?.[1] || 0)}`, max: 0, val: (x) => x.nets?.[i] || [], net: d, i })),
  ];
}
const recent = () => { const end = info.now?.t || 0; return hist.filter((p) => end - p.t <= (SPAN + 6) * 1000); };
function peak(val, floor) {
  let top = floor;
  for (const p of recent()) for (const v of val(p)) if (v > top) top = v;
  const unit = 10 ** Math.floor(Math.log10(top));
  return Math.ceil(top / unit) * unit;
}

class Chart {
  constructor(tone, label, format, small) {
    this.format = format; this.small = small;
    this.area = svg('path', { class: 'area' }); this.a = svg('path'); this.b = svg('path', { class: 'second' });
    this.cross = svg('line', { class: 'cross', y1: 0, y2: 100, visibility: 'hidden' });
    const lines = small ? [] : [25, 50, 75].map((y) => svg('line', { class: 'grid', x1: 0, x2: 600, y1: y, y2: y }))
      .concat([100, 200, 300, 400, 500].map((x) => svg('line', { class: 'grid', y1: 0, y2: 100, x1: x, x2: x })));
    this.svg = svg('svg', { class: 'plot', viewBox: '0 0 600 100', preserveAspectRatio: 'none', role: 'img', 'aria-label': label }, ...lines, this.area, this.a, this.b, this.cross);
    this.tip = h('div', { class: 'tip', hidden: true });
    this.el = h('div', { class: `chart ${tone}` }, this.svg, this.tip);
    if (small) return;
    this.el.addEventListener('pointermove', (e) => { this.at = (e.clientX - this.el.getBoundingClientRect().left) / this.el.clientWidth; this.point(); });
    this.el.addEventListener('pointerleave', () => { this.at = undefined; this.point(); });
  }
  draw(val, max, names) {
    const end = info.now?.t || 0;
    this.val = val; this.max = max; this.names = names;
    this.points = recent().map((p) => ({ t: p.t, x: 600 - (end - p.t) / (SPAN * 1000) * 600, v: val(p) })).filter((p) => p.v[0] !== undefined);
    const path = (n) => {
      let d = '', prev = null;
      for (const p of this.points) {
        if (p.v[n] === undefined) continue;
        // Máy ngủ thì có khoảng trống, không nối thẳng qua như thể vẫn đo được.
        d += `${prev !== null && p.t - prev < 15000 ? 'L' : 'M'}${p.x.toFixed(1)} ${(100 - Math.min(100, (100 * p.v[n]) / max)).toFixed(1)}`;
        prev = p.t;
      }
      return d;
    };
    const a = path(0);
    setAttr(this.a, 'd', a); setAttr(this.b, 'd', path(1));
    const last = a.lastIndexOf('M');
    setAttr(this.area, 'd', this.points.length ? `${a.slice(last)}L600 100L${a.slice(last + 1).split(' ')[0]} 100Z` : '');
    if (!this.small) this.point();
  }
  point() {
    const p = this.at === undefined || !this.points?.length ? null : this.points.reduce((a, b) => (Math.abs(b.x - this.at * 600) < Math.abs(a.x - this.at * 600) ? b : a));
    this.tip.hidden = !p;
    setAttr(this.cross, 'visibility', p ? 'visible' : 'hidden');
    if (!p) return;
    setAttr(this.cross, 'x1', String(p.x)); setAttr(this.cross, 'x2', String(p.x));
    const s = Math.round((info.now.t - p.t) / 1000);
    this.tip.replaceChildren(...p.v.map((v, i) => h('div', null, this.names ? `${this.names[i]} ${this.format(v)}` : this.format(v))), h('span', null, s ? T.perf.ago(s) : T.perf.now));
    const x = (Math.max(0, p.x) / 600) * this.el.clientWidth;
    this.tip.style.left = `${x > this.el.clientWidth / 2 ? x - this.tip.offsetWidth - 10 : x + 10}px`;
  }
}

function perfView() {
  const v = { cards: new Map(), list: h('div', { class: 'devices' }), main: h('div', { class: 'sheet' }) };
  v.el = h('div', { class: 'perf' }, v.list, v.main);
  return v;
}
let perf = null;
function renderPerf() {
  perf ||= perfView();
  const all = devices();
  if (!all.length) return perf.el;
  if (!all.some((d) => d.id === device)) device = 'cpu';
  const shape = all.map((d) => d.id + d.name).join();
  if (perf.shape !== shape) {
    perf.shape = shape; perf.cards.clear(); sheet = null;
    perf.list.replaceChildren(...all.map((d) => {
      const c = { chart: new Chart(d.tone, d.name, String, true), text: h('span') };
      c.chart.el.className = `mini ${d.tone}`;
      c.el = h('button', { class: `device ${d.tone}`, type: 'button', onclick: () => { device = d.id; render(); } }, c.chart.el, h('div', null, h('b', null, d.name), c.text));
      perf.cards.set(d.id, c);
      return c.el;
    }));
  }
  for (const d of all) {
    const c = perf.cards.get(d.id);
    setText(c.text, d.line); setAttr(c.el, 'title', d.line);
    setAttr(c.el, 'aria-current', d.id === device ? 'true' : null);
    c.chart.draw(d.val, d.max || peak(d.val, 12500));
  }
  renderSheet(all.find((d) => d.id === device));
  return perf.el;
}

function renderSheet(d) {
  const m = info.machine, p = info.now || {}, key = `${d.id} ${d.id === 'cpu' && eachCore} ${m.threads}`;
  if (sheet?.key !== key) { sheet = { key, stats: new Map(), dl: h('dl', { class: 'stats' }) }; buildSheet(d, m); }
  for (const draw of sheet.draw) draw();
  const disk = d.disk && (p.disks?.[d.i] || [0, 0, 0]), net = d.net && (p.nets?.[d.i] || [0, 0]);
  const stats = d.id === 'cpu' ? [[T.perf.use, pct(p.cpu || 0)], [T.perf.procs, n0.format(m.procs)], [T.perf.threads, n0.format(m.threadCount)], [T.perf.handles, n0.format(m.handles)],
    [T.perf.uptime, days(m.uptime)], [T.perf.base, `${(m.mhz / 1000).toLocaleString('vi-VN', { maximumFractionDigits: 2 })} GHz`], [T.perf.cores, String(m.cores)], [T.perf.logical, String(m.threads)]]
    : d.id === 'mem' ? [[T.perf.used, bytes(m.memUsed)], [T.perf.free, bytes(m.memTotal - m.memUsed)], [T.perf.commit, `${bytes(m.commit)} / ${bytes(m.commitLimit)}`],
      [T.perf.cached, bytes(m.cached)], [T.perf.paged, bytes(m.paged)], [T.perf.nonPaged, bytes(m.nonPaged)]]
    : disk ? [[T.perf.busy, pct(disk[0])], [T.perf.read, speed(disk[1])], [T.perf.write, speed(disk[2])], [T.perf.size, bytes(d.disk.size)]]
    : [[T.perf.recv, bits(net[0])], [T.perf.sent, bits(net[1])], [T.perf.link, bits(d.net.speed / 8)], [T.perf.kind, d.net.wifi ? T.perf.wifi : T.perf.wire]];
  for (const [k, text] of stats) {
    if (!sheet.stats.has(k)) { const dd = h('dd'); sheet.stats.set(k, dd); sheet.dl.append(h('div', null, h('dt', null, k), dd)); }
    setText(sheet.stats.get(k), text);
  }
}

function buildSheet(d, m) {
  sheet.draw = [];
  const wide = d.disk?.model || d.net?.model || (d.id === 'cpu' ? m.cpu : bytes(m.memTotal));
  const nodes = [h('div', { class: 'name' }, h('h2', null, d.name), h('span', null, wide))];
  const block = (label, chart, draw, names) => {
    const top = h('span');
    nodes.push(h('div', { class: `caption ${d.tone}` }, h('span', null, label), names ? h('span', { class: 'legend' }, h('span', { class: 'key' }, names[0]), h('span', { class: 'key second' }, names[1])) : null, top),
      chart.el, h('div', { class: 'axis' }, h('span', null, T.perf.minute), h('span', null, T.perf.now)));
    sheet.draw.push(() => draw(chart, top));
  };
  const fixed = (val) => (c, top) => { c.draw(val, 100); setText(top, '100%'); };
  if (d.id === 'cpu') {
    const swap = h('button', { class: 'link', type: 'button', onclick: () => { eachCore = !eachCore; render(); $('view').querySelector('.sheet > .link')?.focus(); } }, eachCore ? T.perf.whole : T.perf.each);
    if (eachCore) {
      const box = h('div', { class: 'cores' });
      for (let i = 0; i < m.threads; i++) {
        const c = new Chart('cpu', T.perf.core(i), pct, true), v = h('span');
        box.append(h('figure', null, c.el, h('figcaption', null, h('span', null, T.perf.core(i)), v)));
        sheet.draw.push(() => { c.draw((p) => [p.cores?.[i]], 100); setText(v, pct(info.now?.cores?.[i] || 0)); });
      }
      nodes.push(h('div', { class: 'caption' }, `${T.perf.cpuUse}, ${T.perf.minute}`), box, swap);
    } else {
      block(T.perf.cpuUse, new Chart('cpu', T.perf.cpuUse, pct), fixed(d.val));
      nodes.push(swap);
    }
  } else if (d.id === 'mem') {
    block(T.perf.memUse, new Chart('mem', T.perf.memUse, (v) => `${bytes((v / 100) * info.machine.memTotal)} (${pct(v)})`), (c, top) => { c.draw(d.val, 100); setText(top, bytes(info.machine.memTotal)); });
  } else if (d.disk) {
    block(T.perf.busy, new Chart('disk', T.perf.busy, pct), fixed(d.val));
    const val = (x) => x.disks?.[d.i]?.slice(1) || [], names = [T.perf.read, T.perf.write], c = new Chart('disk', T.perf.speed, speed);
    c.el.classList.add('small');
    block(T.perf.speed, c, (ch, top) => { const max = peak(val, 102400); ch.draw(val, max, names); setText(top, speed(max)); }, names);
  } else {
    const names = [T.perf.recv, T.perf.sent];
    block(T.perf.netSpeed, new Chart('net', T.perf.netSpeed, bits), (c, top) => { const max = peak(d.val, 12500); c.draw(d.val, max, names); setText(top, bits(max)); }, names);
  }
  perf.main.replaceChildren(...nodes, sheet.dl);
}

// ---- Vẽ và nhận dữ liệu ----

function render() {
  if (document.hidden) return;
  const view = $('view');
  const el = tab === 'perf' ? renderPerf() : grid().el;
  grid()?.fit(view.clientWidth);
  if (view.firstElementChild !== el) view.replaceChildren(el);
  if (tab !== 'perf') {
    const loaded = isProc() ? rows.size > 0 : lists[tab];
    const spotless = tab === 'safety' && loaded && !loaded.length;
    grid().paint(lineOf[tab](), !loaded ? T.empty.loading : spotless ? (unchecked ? T.checking : T.clean) : T.empty.none);
    if (tab === 'safety' || tab === 'hardware') {
      setText(blindNote, blind[tab].length ? T.blindNote([...new Set(blind[tab])].map((k) => T.blind[k]).join(', ')) : '');
      if (blindNote.parentNode !== grid().el) grid().el.append(blindNote);
    }
    const l = picked();
    if (l && isProc()) askMore(l.first.id);
  }
  $('search').hidden = tab === 'perf';
  renderCommands();
  renderDetail();
}

const blindNote = h('p', { class: 'blind' });
const loading = {};
async function load(name) {
  if (loading[name]) return;
  loading[name] = true;
  try {
    const res = await call(`/api/${name}`);
    if (res.ok) {
      const got = await res.json();
      if (name in blind) { lists[name] = got.items; blind[name] = got.blind; if (name === 'safety') unchecked = got.pending; } else lists[name] = got;
    }
    else if (tab === name) toast(await why(res));
  } catch { /* mất kết nối đã có thông báo riêng */ }
  loading[name] = false;
  if (tab === name) render();
}
let loadedAt = 0;
function refresh() { // danh sách ít đổi nên đọc thưa, trừ khi còn file đang kiểm tra chữ ký
  if (!(tab in lists) || document.hidden) return;
  const busy = tab === 'safety' ? unchecked : lists[tab]?.some((x) => x.cat === 'pending');
  const wait = busy ? 3000 : tab === 'tasks' || tab === 'safety' ? 30000 : 10000;
  if (lists[tab] && Date.now() - loadedAt < wait) return;
  loadedAt = Date.now();
  load(tab);
}

function go(name) {
  tab = name;
  closeMenu();
  more = null; panel = null; loadedAt = 0;
  store.set('tab', name);
  renderRisk();
  setText($('title'), T.tabs[name]);
  for (const b of $('tabs').children) setAttr(b, 'aria-current', b.dataset.tab === name ? 'page' : null);
  render();
  $('view').scrollTop = 0;
  refresh();
}

function onState(f) {
  if (f.full) {
    rows.clear();
    hist = f.hist || [];
    $('demo').hidden = !f.demo;
  } else if (f.now?.t && f.now.t !== hist.at(-1)?.t) {
    // Vừa cắm hay rút thiết bị thì điểm cũ chỉ vào thiết bị khác.
    const was = info.machine, is = f.machine;
    if (was && (was.disks.length !== is.disks.length || was.nets.length !== is.nets.length)) hist = [];
    hist.push(f.now);
    if (hist.length > 90) hist.shift();
  }
  for (const r of f.rows || []) rows.set(r.id, r);
  for (const id of f.gone || []) rows.delete(id);
  info = f;
  renderRemote();
  renderRisk();
  render();
}

// Mã trang chỉ nằm trong tab này. Xóa khỏi thanh địa chỉ để không lọt vào lịch sử duyệt web.
let page = '';
function takePage() {
  if (location.hash.length > 1) {
    page = location.hash.slice(1);
    try { sessionStorage.setItem('page', page); } catch { /* vẫn dùng được tới khi tải lại */ }
    history.replaceState(null, '', '/');
  } else {
    try { page = sessionStorage.getItem('page') || ''; } catch { page = ''; }
  }
}

// Dùng fetch thay cho EventSource vì EventSource không gửi kèm header được.
async function listen() {
  const res = await call('/api/stream');
  if (res.status === 401) return 'session';
  if (!res.ok) throw new Error(res.status);
  notice('');
  const reader = res.body.pipeThrough(new TextDecoderStream()).getReader();
  let rest = '';
  for (;;) {
    const { value, done } = await reader.read();
    if (done) return 'closed';
    const parts = (rest + value).split('\n\n');
    rest = parts.pop();
    for (const p of parts) if (p.startsWith('data: ')) onState(JSON.parse(p.slice(6)));
  }
}

async function connect() {
  for (let tries = 0; tries < 5; tries++) {
    try {
      const end = await listen();
      if (end === 'session') { notice(T.noSession); return; }
      tries = -1; // đã từng kết nối được thì đếm lại từ đầu
    } catch { /* S-ware chưa trả lời, thử lại bên dưới */ }
    notice(T.lost);
    await new Promise((ok) => setTimeout(ok, 1500));
  }
  notice(T.ended);
}

function setTheme(t) {
  document.documentElement.dataset.theme = t;
  const text = t === 'dark' ? T.toLight : T.toDark;
  $('theme').replaceChildren(glyph('theme'), h('span', null, text));
  $('theme').title = text;
}
function setFold(on) {
  document.body.classList.toggle('folded', on);
  setAttr($('fold'), 'aria-expanded', String(!on));
}

function start() {
  takePage();
  setTheme(document.documentElement.dataset.theme);
  $('theme').addEventListener('click', () => {
    const t = document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark';
    store.set('theme', t);
    setTheme(t);
  });
  $('fold').append(glyph('fold'), h('span', null, 'S-ware'));
  $('fold').title = T.fold;
  setFold(store.get('fold') === '1');
  $('fold').addEventListener('click', () => {
    const on = !document.body.classList.contains('folded');
    store.set('fold', on ? '1' : '0');
    setFold(on);
  });
  for (const k of Object.keys(T.tabs)) {
    $('tabs').append(h('button', { class: 'nav-item', type: 'button', 'data-tab': k, title: T.tabs[k], onclick: () => go(k) }, glyph(k), h('span', null, T.tabs[k])));
  }
  $('demo').textContent = T.demo;
  $('search').placeholder = T.search;
  $('search').setAttribute('aria-label', T.search);
  $('search').addEventListener('input', (e) => { query = e.target.value.trim().toLowerCase(); render(); });
  document.addEventListener('pointerdown', (e) => { if (!$('menu').contains(e.target)) closeMenu(); });
  $('view').addEventListener('scroll', closeMenu);
  addEventListener('blur', closeMenu);
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') closeMenu();
    if (e.key === 'f' && e.ctrlKey && tab !== 'perf') { e.preventDefault(); $('search').focus(); }
    if ($('menu').hidden || !['ArrowDown', 'ArrowUp'].includes(e.key)) return;
    e.preventDefault();
    const list = [...$('menu').querySelectorAll('button:not(:disabled)')], at = list.indexOf(document.activeElement);
    list[(at + (e.key === 'ArrowDown' ? 1 : list.length - 1)) % list.length]?.focus();
  });
  document.addEventListener('visibilitychange', () => { render(); refresh(); });
  new ResizeObserver(() => grid()?.fit($('view').clientWidth)).observe($('view'));
  setInterval(refresh, 1500);
  const saved = store.get('tab');
  go(saved in T.tabs ? saved : 'procs');
  connect();
}

document.addEventListener('DOMContentLoaded', start);
