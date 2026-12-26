// Package model chứa kiểu dữ liệu chung giữa phần lấy mẫu, phần chấm điểm và máy chủ.
package model

import (
	"context"
	"errors"
	"fmt"
	"strconv"
	"strings"
	"time"
)

// ID nhận ra đúng một tiến trình. Windows cấp lại PID sau khi tiến trình đóng,
// nên PID đứng riêng có thể trỏ nhầm sang chương trình khác.
type ID struct {
	PID   uint32
	Start uint64 // thời điểm tạo, đơn vị 100 ns như Windows trả về
}

func (id ID) String() string {
	return strconv.FormatUint(uint64(id.PID), 10) + "-" + strconv.FormatUint(id.Start, 10)
}

// MarshalText ghi ID thành chuỗi, vì Start vượt quá số nguyên lớn nhất JavaScript giữ chính xác được.
func (id ID) MarshalText() ([]byte, error) { return []byte(id.String()), nil }

func (id *ID) UnmarshalText(b []byte) error {
	pid, start, ok := strings.Cut(string(b), "-")
	if !ok {
		return fmt.Errorf("mã tiến trình sai dạng")
	}
	p, err := strconv.ParseUint(pid, 10, 32)
	if err != nil {
		return fmt.Errorf("mã tiến trình sai dạng")
	}
	s, err := strconv.ParseUint(start, 10, 64)
	if err != nil {
		return fmt.Errorf("mã tiến trình sai dạng")
	}
	*id = ID{PID: uint32(p), Start: s}
	return nil
}

// Proc là số liệu thô của một tiến trình tại một thời điểm.
type Proc struct {
	ID        ID
	ParentPID uint32
	Name      string
	Path      string
	System    bool          // nằm trong thư mục Windows mà người dùng thường không ghi được
	Guard     bool          // nằm trong thư mục của phần mềm diệt virus đã đăng ký với Windows
	Locked    bool          // chỉ xem: dừng nó sẽ làm hỏng phiên Windows
	GPU       float64       // phần trăm card đồ họa trong vài giây gần nhất
	CPUTime   time.Duration // tổng thời gian CPU đã dùng, cộng mọi nhân
	Mem       uint64        // RAM riêng, tính bằng byte
	Working   uint64        // RAM gồm cả phần dùng chung
	Commit    uint64        // bộ nhớ đã xin, gồm cả phần nằm trong file trang
	Read      uint64        // tổng byte đã đọc: đĩa, mạng và đường ống
	Written   uint64
	Net       uint64 // tổng byte gửi và nhận qua mạng; 0 khi Windows không cho biết
	Threads   uint32
	Handles   uint32
	Suspended bool
	User      string    // trống khi không có quyền hỏi
	Arch      string    // "x64", "x86", "arm64"
	Elevated  bool      // chạy bằng quyền quản trị
	Window    string    // tiêu đề cửa sổ chính, trống khi chạy nền
	Hung      bool      // cửa sổ không phản hồi
	Services  string    // tên các dịch vụ chạy bên trong, cách nhau bằng dấu phẩy
	File      *FileInfo // nil khi còn đang kiểm tra; không sửa sau khi đã gắn vào
	Side      []Module  // DLL đã nạp từ chính thư mục của chương trình, khi thư mục đó người dùng ghi được
	Swapped   bool      // phần đang chạy không khớp với file trên đĩa
}

// Module là một DLL mà tiến trình đã nạp.
type Module struct {
	Path string
	File *FileInfo
}

// Trạng thái chữ ký số.
const (
	SigValid     = "valid"
	SigNone      = "none"
	SigBroken    = "broken"    // file bị sửa sau khi ký, hoặc chứng chỉ đã bị thu hồi
	SigUntrusted = "untrusted" // có ký nhưng Windows không tin chứng chỉ
	SigUnknown   = "unknown"   // không kiểm tra được
)

// Signature là kết quả kiểm tra chữ ký số của một file.
type Signature struct {
	State     string `json:"state"`
	Signer    string `json:"signer,omitempty"` // tên trong chứng chỉ, chỉ để hiển thị
	Microsoft bool   `json:"ms,omitempty"`     // chuỗi chứng chỉ dẫn về đúng gốc của Microsoft
	Catalog   bool   `json:"cat,omitempty"`    // chữ ký nằm trong danh mục của Windows
	Hardware  bool   `json:"hw,omitempty"`     // Microsoft ký cho phần mềm đi kèm driver của hãng khác
	Package   bool   `json:"pkg,omitempty"`    // chữ ký của cả gói ứng dụng, nội dung file đã khớp với bản kê
	Code      uint32 `json:"code"`             // mã Windows trả về
}

// FileInfo là thông tin đọc từ file. Title, Company và Version do file tự khai, ai cũng ghi được,
// nên chỉ dùng làm tên hiển thị khi chữ ký hợp lệ.
type FileInfo struct {
	Title    string    `json:"title,omitempty"`
	Company  string    `json:"company,omitempty"`
	Version  string    `json:"version,omitempty"`
	Size     int64     `json:"size"`
	Modified int64     `json:"modified"`      // mili giây Unix
	Package  string    `json:"pkg,omitempty"` // tên gói ứng dụng chứa file này
	Sig      Signature `json:"sig"`
	Blocked  bool      `json:"blocked,omitempty"` // driver nằm trong danh sách chặn của Microsoft
}

// Disk và Net giữ bộ đếm cộng dồn, engine tính ra tốc độ.
type Disk struct {
	Name, Model string
	Size        uint64
	Read, Write uint64
	Idle, Clock int64 // thời gian rảnh và đồng hồ của ổ, cùng đơn vị
}

type Net struct {
	Name, Model string
	WiFi        bool
	Speed       uint64 // bit mỗi giây
	Recv, Sent  uint64
}

type CoreTime struct{ Idle, Total time.Duration }

// Hardware là phần không đổi khi máy đang chạy.
type Hardware struct {
	CPU     string `json:"cpu"`
	MHz     uint32 `json:"mhz"`
	Cores   int    `json:"cores"`
	Threads int    `json:"threads"`
}

// Sample là một lần chụp toàn máy.
type Sample struct {
	At       time.Time
	Procs    []Proc
	CPUIdle  time.Duration // cộng mọi nhân
	CPUTotal time.Duration // cộng mọi nhân, gồm cả lúc rảnh
	MemUsed  uint64
	MemTotal uint64

	HW          Hardware
	Cores       []CoreTime
	Disks       []Disk
	Nets        []Net
	Uptime      time.Duration
	Threads     uint32
	Handles     uint32
	Commit      uint64
	CommitLimit uint64
	Cached      uint64
	Paged       uint64
	NonPaged    uint64
}

// Conn là một kết nối TCP, hoặc một cổng UDP đang mở.
type Conn struct {
	Local  string `json:"local"`
	Remote string `json:"remote,omitempty"` // trống khi đang chờ người khác gọi tới, và luôn trống với UDP
	State  string `json:"state"`
}

// Detail là thông tin chỉ hỏi khi người dùng mở một tiến trình.
type Detail struct {
	CommandLine string    `json:"cmd,omitempty"`
	Priority    string    `json:"prio,omitempty"`
	File        *FileInfo `json:"file,omitempty"`
	Conns       []Conn    `json:"conns"`
	Linux       []string  `json:"linux"` // chỉ có ở máy ảo WSL: các bản Linux đang chạy; null là không hỏi được
}

// Service là một dịch vụ Windows.
type Service struct {
	Name      string    `json:"name"`
	Display   string    `json:"display"`
	About     string    `json:"about,omitempty"`
	State     string    `json:"state"` // running, stopped, paused, pending
	PID       uint32    `json:"pid,omitempty"`
	Start     string    `json:"start"` // auto, delayed, trigger, manual, disabled
	User      string    `json:"user,omitempty"`
	Path      string    `json:"path,omitempty"` // DLL bên trong nếu chạy trong svchost.exe
	Command   string    `json:"cmd,omitempty"`
	System    bool      `json:"sys,omitempty"`
	Guard     bool      `json:"-"`
	Locked    bool      `json:"lock,omitempty"` // phần lõi của Windows, chỉ xem
	Protected bool      `json:"prot,omitempty"` // Windows từ chối mọi thay đổi, kể cả từ quản trị viên
	Category  string    `json:"cat"`
	File      *FileInfo `json:"file,omitempty"`
	Risk      *Risk     `json:"risk,omitempty"`
}

// Startup là một mục tự chạy khi đăng nhập.
type Startup struct {
	ID       string    `json:"id"` // nơi khai báo và tên gốc, dạng "user|Tên"
	Name     string    `json:"name"`
	Command  string    `json:"cmd,omitempty"`
	Path     string    `json:"path,omitempty"`
	From     string    `json:"from"` // user, machine, machine32, folder, folderAll, store, wmi
	Enabled  bool      `json:"on"`
	System   bool      `json:"sys,omitempty"`
	Guard    bool      `json:"-"`
	Via      string    `json:"via,omitempty"`    // trình chạy hộ như rundll32.exe; Path là file được chạy hộ
	Inline   bool      `json:"inline,omitempty"` // lệnh viết thẳng cho trình chạy hộ, không có file để kiểm tra
	Category string    `json:"cat"`
	File     *FileInfo `json:"file,omitempty"`
	Risk     *Risk     `json:"risk,omitempty"`
}

// Step là một lệnh mà tác vụ sẽ chạy.
type Step struct {
	Command  string    `json:"cmd,omitempty"`
	Program  string    `json:"path,omitempty"`
	Via      string    `json:"via,omitempty"`
	Inline   bool      `json:"inline,omitempty"`
	System   bool      `json:"sys,omitempty"`
	Guard    bool      `json:"-"`
	Category string    `json:"cat"`
	File     *FileInfo `json:"file,omitempty"`
}

// Task là một tác vụ theo lịch.
type Task struct {
	Step                // lệnh đáng chú ý nhất trong Steps, do engine chọn
	Steps      []Step   `json:"-"`
	Also       []string `json:"also,omitempty"` // các lệnh còn lại
	Path       string   `json:"id"`             // "\Thư mục\Tên", định danh duy nhất
	State      string   `json:"state"`
	Enabled    bool     `json:"on"`
	Hidden     bool     `json:"hidden,omitempty"`
	Author     string   `json:"author,omitempty"`
	About      string   `json:"about,omitempty"`
	Triggers   []string `json:"when,omitempty"`
	User       string   `json:"user,omitempty"`
	Elevated   bool     `json:"elev,omitempty"`
	LastRun    int64    `json:"last,omitempty"` // mili giây Unix, 0 nếu chưa chạy
	NextRun    int64    `json:"next,omitempty"`
	LastResult uint32   `json:"result"`
	Locked     bool     `json:"lock,omitempty"`
	Risk       *Risk    `json:"risk,omitempty"`
}

// Sign là một dấu hiệu đáng chú ý, kèm bằng chứng cụ thể để người dùng tự kiểm chứng.
type Sign struct {
	Key    string `json:"k"`
	Points int    `json:"p"`
	Hard   bool   `json:"hard,omitempty"` // bấm "tin cậy" không xóa được
	Detail string `json:"d,omitempty"`
}

// Risk là kết quả chấm điểm. Không sửa sau khi đã gắn vào, vì nhiều luồng cùng đọc.
type Risk struct {
	Key     string `json:"key"` // để người dùng bấm tin cậy đúng mục này
	Score   int    `json:"score"`
	Level   string `json:"lv,omitempty"` // warn, danger; trống khi dưới ngưỡng
	Trusted bool   `json:"trust,omitempty"`
	Signs   []Sign `json:"signs"`
}

// Finding là một chỗ mà mã độc hay bám vào, đọc được trên máy này. Bản thân nó chưa có nghĩa là xấu.
type Finding struct {
	Kind    string    `json:"kind"` // ifeo, winlogon, appinit, com, path, extension, process, policy, hosts, run, service, task, driver
	Name    string    `json:"name"`
	Where   string    `json:"where"`
	Value   string    `json:"value,omitempty"`
	Path    string    `json:"path,omitempty"`
	Via     string    `json:"via,omitempty"`
	System  bool      `json:"sys,omitempty"`
	Shadows bool      `json:"-"` // đăng ký COM của người dùng đè lên đăng ký của máy
	File    *FileInfo `json:"file,omitempty"`
	Risk    *Risk     `json:"risk,omitempty"`
}

// Audit là kết quả một lượt soát. Blind là những chỗ không đọc được, phải nói rõ cho người dùng.
type Audit struct {
	Findings []Finding
	Blind    []string
}

// Part là một phần cứng, hoặc một loại lỗi phần cứng mà Windows đã ghi lại. Trường bằng 0 hoặc nil là không
// biết, không phải là tốt.
type Part struct {
	Kind   string   `json:"kind"` // disk, battery, ram, gpu, faults
	ID     string   `json:"id"`
	Name   string   `json:"name,omitempty"`
	State  string   `json:"state"`         // good, warn, bad, unknown; do engine xét
	Why    []string `json:"why,omitempty"` // lý do, theo khóa trong web/app.js
	Model  string   `json:"model,omitempty"`
	Maker  string   `json:"maker,omitempty"`
	Size   uint64   `json:"size,omitempty"`
	Temp   float64  `json:"temp,omitempty"`  // độ C
	Media  string   `json:"media,omitempty"` // ssd, hdd; với RAM là DDR4, DDR5...
	Driver string   `json:"driver,omitempty"`

	// Ổ đĩa
	Bus      string `json:"bus,omitempty"`
	Reported string `json:"-"`              // Windows tự đánh giá: good, warn, bad
	Critical uint8  `json:"-"`              // cờ cảnh báo do ổ NVMe tự bật
	Wear     *int   `json:"wear,omitempty"` // phần trăm tuổi thọ đã dùng, có thể vượt 100
	Spare    *int   `json:"spare,omitempty"`
	SpareMin int    `json:"-"`
	Read     uint64 `json:"read,omitempty"`
	Written  uint64 `json:"written,omitempty"`
	Hours    uint64 `json:"hours,omitempty"`
	Unsafe   uint64 `json:"unsafe,omitempty"` // số lần mất điện đột ngột
	Errors   uint64 `json:"errors,omitempty"`
	Daily    uint64 `json:"daily,omitempty"` // byte ghi mỗi ngày, đo trong Days ngày gần nhất
	Days     int    `json:"days,omitempty"`
	Left     int    `json:"left,omitempty"`   // số ngày ước tính tới khi hết tuổi thọ, theo mức ghi trên
	LeftOn   uint64 `json:"leftOn,omitempty"` // số giờ bật máy còn lại, theo mức dùng từ trước tới nay

	// Pin
	Design uint32 `json:"design,omitempty"` // mWh
	Full   uint32 `json:"full,omitempty"`
	Cycles uint32 `json:"cycles,omitempty"`
	Charge *int   `json:"charge,omitempty"`
	Power  string `json:"power,omitempty"` // charging, plugged, using

	// RAM
	Slot  string `json:"slot,omitempty"`
	Speed uint32 `json:"speed,omitempty"` // triệu lần truyền mỗi giây
	Rated uint32 `json:"rated,omitempty"`

	// Card đồ họa
	DriverDate string `json:"date,omitempty"`
	Fan        uint32 `json:"fan,omitempty"`

	// Lỗi đã ghi trong 30 ngày
	Count int   `json:"count,omitempty"`
	Last  int64 `json:"last,omitempty"`
}

// Health là tình trạng phần cứng của máy. Blind là những thứ không đọc được.
type Health struct {
	Parts []Part
	Blind []string
}

// Change là một bước chuyển trạng thái. Hoàn tác là đổi chỗ From và To.
type Change struct {
	Kind string `json:"kind"` // startup, task, run (dịch vụ chạy hay dừng), mode (kiểu khởi động dịch vụ)
	ID   string `json:"id"`
	From string `json:"from"`
	To   string `json:"to"`
}

// Source là nơi cung cấp số liệu: máy thật hoặc máy mô phỏng.
type Source interface {
	// Sample trả về vùng nhớ dùng lại, chỉ có giá trị tới lần gọi kế tiếp.
	// Hàm này không được chờ đĩa hoặc mạng.
	Sample() (*Sample, error)

	// Các hàm dưới chạy khi người dùng bấm, được phép chậm và được gọi từ nhiều luồng.
	Detail(ID) (*Detail, error)
	Services() ([]Service, error)
	Startup() ([]Startup, error)
	Tasks() ([]Task, error)
	Audit() (*Audit, error)
	Health() (*Health, error)
	Icon(path string) ([]byte, error) // ảnh PNG
	Reveal(path string) error         // mở thư mục chứa file
	Stop(ID) error
	Suspend(ID) error
	Resume(ID) error

	// Plan đọc trạng thái hiện tại và trả về các bước cần làm, chưa thay đổi gì.
	Plan(kind, id, to string) ([]Change, error)
	// Apply làm từng bước, trả về số bước đã xong. Bước nào có trạng thái hiện tại khác From thì dừng lại.
	Apply([]Change) (done int, err error)

	// Autoruns báo loại mục tự chạy vừa bị đổi trong Windows: startup, service, task.
	Autoruns() <-chan string

	// Hai hàm dưới đọc nhiều file nên chạy lâu, và dừng khi ctx đóng. seen nhận số file đã xem.
	Junk(ctx context.Context, seen func(int)) ([]Junk, error)
	Hunt(ctx context.Context, seen func(int)) ([]Stray, error)
	// Clean xóa hẳn các loại file thừa đã chọn. Trash đưa một file vào Thùng rác.
	Clean(ctx context.Context, kinds []string) (freed uint64, err error)
	Trash(Stray) error
	Settings(page string) error // mở trang cài đặt của Windows: storage, defender

	// Linux trả về các bản Linux đang chạy trong WSL, StopLinux tắt chúng cùng máy ảo.
	Linux() ([]string, error)
	StopLinux() error
}

// Junk là một loại file thừa.
type Junk struct {
	Kind  string   `json:"kind"` // temp, crash, shader, browser, bin
	Bytes uint64   `json:"bytes"`
	Files int      `json:"files"`
	Kept  uint64   `json:"kept,omitempty"` // phần giữ lại vì còn mới hoặc đang được dùng
	Open  []string `json:"open,omitempty"` // trình duyệt đang mở nên bộ nhớ đệm của nó được giữ nguyên
}

// Stray là một file chạy được nằm ở chỗ mã độc hay nấp.
type Stray struct {
	Path   string    `json:"path"`
	Hidden bool      `json:"hidden,omitempty"`
	Lair   bool      `json:"-"` // nằm ngay trong thư mục dữ liệu, nơi phần mềm bình thường không đặt file chạy
	Posing bool      `json:"-"` // nội dung là chương trình nhưng mang đuôi tài liệu hoặc ảnh
	File   *FileInfo `json:"file,omitempty"`
	Risk   *Risk     `json:"risk,omitempty"`
}

// Episode là một đợt máy nặng.
type Episode struct {
	Kind  string    `json:"kind"`  // cpu, mem, disk
	Start int64     `json:"start"` // mili giây Unix
	End   int64     `json:"end"`   // khi Live thì là lần đo gần nhất
	Peak  float64   `json:"peak"`  // phần trăm
	Live  bool      `json:"live,omitempty"`
	Top   []Culprit `json:"top"`
}

// Culprit là một chương trình góp phần vào đợt đó, tính trung bình cả đợt.
type Culprit struct {
	Name  string  `json:"name"`
	Path  string  `json:"path,omitempty"`
	Value float64 `json:"value"` // cpu: phần trăm; mem: byte; disk: byte mỗi giây
}

var (
	ErrGone   = errors.New("tiến trình đã đóng")
	ErrDenied = errors.New("Windows không cho phép")
	ErrLocked = errors.New("tiến trình lõi của Windows, chỉ xem")

	ErrCore      = errors.New("phần lõi của Windows, chỉ xem")
	ErrNeeded    = errors.New("một phần lõi của Windows đang cần tới nó")
	ErrProtected = errors.New("Windows bảo vệ dịch vụ này")
	ErrViewOnly  = errors.New("mục này chỉ xem được")
	ErrSame      = errors.New("đã ở trạng thái này rồi")
	ErrChanged   = errors.New("trạng thái đã đổi từ lúc đó")
	ErrRefused   = errors.New("dịch vụ không nhận lệnh")
	ErrSlow      = errors.New("chưa xong, không rõ kết quả")
	ErrOff       = errors.New("dịch vụ đang bị vô hiệu hóa")
	ErrNoDelay   = errors.New("dịch vụ này không khởi động trễ được")
	ErrHeld      = errors.New("Windows chưa trả lại RAM của máy ảo")
	ErrInUse     = errors.New("file đang được dùng")
	ErrDeclined  = errors.New("người dùng không cấp quyền quản trị")
)

// Row là một tiến trình đã tính xong, sẵn sàng để hiển thị.
// Mọi trường đều so sánh được bằng ==, để máy chủ biết dòng nào đã đổi.
type Row struct {
	ID        ID      `json:"id"`
	Parent    string  `json:"par,omitempty"` // trống khi tiến trình cha đã đóng
	Name      string  `json:"name"`
	Path      string  `json:"path,omitempty"`
	System    bool    `json:"sys,omitempty"`
	Locked    bool    `json:"lock,omitempty"`
	CPU       float64 `json:"cpu"` // phần trăm trên toàn máy, trung bình vài giây gần nhất
	GPU       float64 `json:"gpu,omitempty"`
	Mem       uint64  `json:"mem"`
	Working   uint64  `json:"ws"`
	Commit    uint64  `json:"com"`
	Read      uint64  `json:"rd,omitempty"` // byte mỗi giây
	Write     uint64  `json:"wr,omitempty"`
	Net       uint64  `json:"net,omitempty"` // byte mỗi giây, cả gửi lẫn nhận
	CPUTime   int64   `json:"time"`          // giây
	Threads   uint32  `json:"thr"`
	Handles   uint32  `json:"hnd"`
	Suspended bool    `json:"susp,omitempty"`
	Hung      bool    `json:"hung,omitempty"`
	User      string  `json:"user,omitempty"`
	Arch      string  `json:"arch,omitempty"`
	Elevated  bool    `json:"elev,omitempty"`
	Window    string  `json:"win,omitempty"`
	Services  string  `json:"svc,omitempty"`
	Title     string  `json:"title,omitempty"` // chỉ có khi chữ ký hợp lệ
	Signer    string  `json:"signer,omitempty"`
	Microsoft bool    `json:"ms,omitempty"`
	Sig       string  `json:"sig,omitempty"` // trống khi còn đang kiểm tra
	Category  string  `json:"cat"`
	Started   int64   `json:"at,omitempty"`    // mili giây Unix
	Risk      *Risk   `json:"risk,omitempty"`  // engine trả lại đúng con trỏ cũ khi không có gì đổi
	Root      string  `json:"root"`            // mã của tiến trình đứng đầu nhóm, có thể đã đóng
	VMFor     string  `json:"vmfor,omitempty"` // chỉ có ở máy ảo WSL: Root của các nhóm đang dùng nó, cách nhau bằng dấu cách
	By        string  `json:"by"`              // ai mở nhóm này: you, logon, service, task, windows, gone
}

// Usage là mức dùng trung bình trong vài phút gần nhất, để không kết luận từ một khoảnh khắc.
type Usage struct {
	CPU, GPU, IO, Net float64
	Span              time.Duration // đã theo dõi được bao lâu
}

// Point là một điểm trên biểu đồ hiệu năng.
type Point struct {
	At    int64        `json:"t"` // mili giây Unix
	CPU   float64      `json:"cpu"`
	Mem   float64      `json:"mem"` // phần trăm
	Cores []float64    `json:"cores,omitempty"`
	Disks [][3]float64 `json:"disks,omitempty"` // phần trăm bận, byte đọc và ghi mỗi giây
	Nets  [][2]float64 `json:"nets,omitempty"`  // byte nhận và gửi mỗi giây
}

type DiskInfo struct {
	Name  string `json:"name"`
	Model string `json:"model"`
	Size  uint64 `json:"size"`
}

type NetInfo struct {
	Name  string `json:"name"`
	Model string `json:"model"`
	WiFi  bool   `json:"wifi,omitempty"`
	Speed uint64 `json:"speed"`
}

// Machine là thông tin chung của máy.
type Machine struct {
	Hardware
	Uptime      int64      `json:"uptime"` // giây
	Procs       int        `json:"procs"`
	ThreadCount uint32     `json:"threadCount"`
	Handles     uint32     `json:"handles"`
	MemUsed     uint64     `json:"memUsed"`
	MemTotal    uint64     `json:"memTotal"`
	Commit      uint64     `json:"commit"`
	CommitLimit uint64     `json:"commitLimit"`
	Cached      uint64     `json:"cached"`
	Paged       uint64     `json:"paged"`
	NonPaged    uint64     `json:"nonPaged"`
	Disks       []DiskInfo `json:"disks"`
	Nets        []NetInfo  `json:"nets"`
}

// State là toàn cảnh máy sau khi tính.
type State struct {
	Ready   bool // false khi mới có một lần chụp, chưa tính được CPU
	CPU     float64
	Machine Machine
	Now     Point
	History []Point // cũ trước, gồm cả Now
	Rows    []Row
	Usage   []Usage   // cùng thứ tự với Rows
	Slow    []Episode // các đợt máy nặng vừa bắt đầu, vừa kết thúc, hoặc tới lúc ghi lại
}

// Heavy là một nhóm chương trình đang chiếm nhiều tài nguyên.
type Heavy struct {
	Root  string   `json:"root"`
	Why   []string `json:"why"`             // cpu, gpu, mem, io, net; thứ tự này cũng là thứ tự hiển thị
	Users []string `json:"users,omitempty"` // Root của các nhóm đang dùng máy ảo này
	Say   string   `json:"say"`             // nên làm gì, giải thích trong web/vi.js
	CPU   float64  `json:"cpu"`             // các số dưới là trung bình vài phút gần nhất, trừ Mem là lúc này
	GPU   float64  `json:"gpu"`
	Mem   uint64   `json:"mem"`
	IO    float64  `json:"io"`
	Net   float64  `json:"net"`
}

// Spare là một thứ đang chạy nền mà người dùng tắt được.
type Spare struct {
	Kind   string  `json:"kind"` // svc, startup
	ID     string  `json:"id"`   // mã dùng để đổi trạng thái
	Name   string  `json:"name"`
	Path   string  `json:"path,omitempty"`
	Why    string  `json:"why"`             // optional, updater, app
	Start  string  `json:"start,omitempty"` // kiểu khởi động, chỉ có ở dịch vụ
	Root   string  `json:"root,omitempty"`  // nhóm đang chạy của nó, để dừng ngay được
	CPU    float64 `json:"cpu"`
	Mem    uint64  `json:"mem"`
	Shared int     `json:"shared,omitempty"` // số dịch vụ khác nằm chung tiến trình; khi đó không tính riêng được CPU và RAM
	Open   bool    `json:"open,omitempty"`   // ứng dụng của nó đang có cửa sổ
}

// Checkup là kết quả lọc những thứ đang tốn máy.
type Checkup struct {
	Span  int      `json:"span"` // đã đo được bao nhiêu giây
	Heavy []Heavy  `json:"heavy"`
	Spare []Spare  `json:"spare"`
	Linux []string `json:"linux"` // các bản Linux đang chạy, chỉ hỏi khi máy ảo WSL đang làm máy nặng; null là không rõ
}

// InstallTarget là nơi sẽ cài S-ware. Problem rỗng nghĩa là cài được; giá trị khác có câu giải thích trong web/vi.js.
type InstallTarget struct {
	Dir     string `json:"dir"`
	Free    uint64 `json:"free"`
	Weak    bool   `json:"weak"` // nằm ngoài Program Files
	Problem string `json:"problem,omitempty"`
}

// Installer là phần của bộ cài phải gọi tới Windows.
type Installer interface {
	// Check xét thư mục mà không thay đổi gì. Chữ rỗng nghĩa là nơi nên cài.
	Check(dir string) InstallTarget
	// Pick mở hộp chọn thư mục, trả về rỗng nếu người dùng bấm Hủy.
	Pick(title, start string) (string, error)
	Installed() (dir, version string, desktop bool)
	Install(dir string, desktop bool) error
	Open() error
}
