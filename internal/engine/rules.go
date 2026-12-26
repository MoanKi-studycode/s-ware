package engine

import (
	"slices"
	"strings"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// Nhóm của chương trình, dịch vụ, tác vụ và mục khởi động. Mỗi mục thuộc đúng một nhóm.
const (
	CatPending    = "pending"    // chưa kiểm tra xong chữ ký
	CatUnknown    = "unknown"    // không ký, chữ ký hỏng hoặc không kiểm tra được
	CatCore       = "core"       // Windows không chạy được nếu thiếu, chỉ xem
	CatSecurity   = "security"   // phần mềm diệt virus đã đăng ký với Windows và driver
	CatRemote     = "remote"     // phần mềm điều khiển từ xa
	CatWindows    = "windows"    // của Windows nhưng tắt được
	CatBackground = "background" // trình cập nhật, trình khởi chạy
	CatApp        = "app"
)

// Công cụ điều khiển từ xa hợp pháp mà kẻ lừa đảo hay nhờ nạn nhân cài. Chữ ký của chúng luôn
// hợp lệ nên phải nhận ra bằng tên file; người dùng tự trả lời "mình có cài nó không".
var remoteTools = []string{
	"anydesk", "teamviewer", "tv_w32", "tv_x64", "ultraviewer", "rustdesk", "screenconnect", "connectwisecontrol",
	"splashtop", "srserver", "srservice", "logmein", "lmiguardian", "parsecd", "supremo", "aeroadmin", "ammyy",
	"dwagent", "dwservice", "remoting_host", "vncserver", "winvnc", "tvnserver", "radmin", "rserver3", "atera",
	"nxservice", "getscreen", "meshagent", "quickassist", "todesk", "sunlogin", "netsupport", "client32", "remoteutilities", "rutserv",
}

// Chỉ để gợi ý nên nhìn tên file là đủ: xếp nhầm một ứng dụng có ký vào nhóm này không gây hại gì.
var backgroundNames = []string{
	"update", "launcher", "crashpad", "crashreport", "crashhandler", "telemetry", "softwarereporter", "adobearm", "jusched", "quicklaunch", "preloader",
}

// coreServices là các dịch vụ mà dừng hoặc tắt sẽ làm máy không đăng nhập, không khởi động hoặc
// không dùng được mạng. Dịch vụ theo người dùng có thêm đuôi "_xxxxx".
var coreServices = names("RpcSs RpcEptMapper DcomLaunch LSM SamSs EventLog EventSystem PlugPlay Power ProfSvc Schedule BFE mpssvc CryptSvc " +
	"gpsvc BrokerInfrastructure SystemEventsBroker TimeBrokerSvc CoreMessagingRegistrar StateRepository UserManager Winmgmt nsi Dhcp Dnscache " +
	"NlaSvc netprofm LanmanWorkstation KeyIso VaultSvc TrustedInstaller AppXSvc ClipSVC sppsvc StorSvc Wcmsvc WinHttpAutoProxySvc DeviceInstall " +
	"camsvc TokenBroker TextInputManagementService Appinfo msiserver")

// securityServices nằm trong thư mục Windows nhưng thuộc phần bảo vệ máy.
var securityServices = names("WinDefend WdNisSvc MDCoreSvc Sense SecurityHealthService wscsvc webthreatdefsvc webthreatdefusersvc")

// coreTasks là các thư mục tác vụ giữ cho Windows cập nhật và khởi động được.
var coreTasks = []string{
	`\microsoft\windows\updateorchestrator\`, `\microsoft\windows\windowsupdate\`, `\microsoft\windows\waasmedic\`, `\microsoft\windows\servicing\`,
	`\microsoft\windows\tpm\`, `\microsoft\windows\bitlocker\`, `\microsoft\windows\certificateservicesclient\`, `\microsoft\windows\pi\`,
	`\microsoft\windows\registry\`, `\microsoft\windows\staterepository\`, `\microsoft\windows\windows filtering platform\`,
}

func names(list string) map[string]bool {
	out := map[string]bool{}
	for _, n := range strings.Fields(strings.ToLower(list)) {
		out[n] = true
	}
	return out
}

func baseName(path string) string { return strings.ToLower(path[strings.LastIndexByte(path, '\\')+1:]) }

// thing là những gì cần biết để xếp nhóm một mục bất kỳ.
type thing struct {
	path   string
	system bool // file nằm trong thư mục được Windows bảo vệ
	guard  bool // file nằm trong thư mục của phần mềm diệt virus
	inline bool // chạy lệnh viết thẳng, không có file nào để kiểm tra
	core   bool // tên nằm trong danh sách thiết yếu; chỉ có giá trị khi file đúng là của Windows
	safety bool // tên thuộc phần bảo vệ máy của Windows; điều kiện như trên
	file   *model.FileInfo
}

// category xét từ trên xuống và dừng ở nhóm đầu tiên khớp.
func (t thing) category() string {
	switch {
	case t.inline:
		return CatUnknown
	case t.file == nil:
		return CatPending
	case t.file.Sig.State != model.SigValid:
		return CatUnknown
	}
	name, windows := baseName(t.path), t.file.Sig.Microsoft && t.system
	switch {
	case windows && t.core:
		return CatCore
	case t.guard, t.file.Sig.Hardware, windows && t.safety, t.system && strings.Contains(strings.ToLower(t.path), `\driverstore\filerepository\`):
		return CatSecurity
	}
	for _, tool := range remoteTools {
		if strings.HasPrefix(name, tool) {
			return CatRemote
		}
	}
	if windows {
		return CatWindows
	}
	for _, n := range backgroundNames {
		if strings.Contains(name, n) {
			return CatBackground
		}
	}
	return CatApp
}

func ofProc(p *model.Proc) string {
	if p.Path == "" && p.Locked {
		return CatCore // System, Registry: phần của nhân, không có file để kiểm tra
	}
	if p.Path == "" {
		return CatUnknown // Windows không cho biết file nào, nên chờ mãi cũng không có chữ ký để xét
	}
	return thing{path: p.Path, system: p.System, guard: p.Guard, core: p.Locked, file: p.File}.category()
}

// Service xếp nhóm một dịch vụ và khóa phần lõi.
func Service(s *model.Service) {
	name := strings.ToLower(s.Name)
	base := name
	if i := strings.LastIndexByte(name, '_'); i > 0 {
		base = name[:i]
	}
	core := coreServices[name] || coreServices[base]
	s.Category = thing{path: s.Path, system: s.System, guard: s.Guard, file: s.File,
		core: core, safety: securityServices[name] || securityServices[base]}.category()
	s.Locked = locked(s.Category, core)
}

// locked khóa cả mục chưa kiểm tra xong mà tên nằm trong danh sách thiết yếu, để vài giây đầu sau khi mở
// S-ware không ai tắt nhầm phần lõi.
func locked(category string, core bool) bool {
	return category == CatCore || category == CatPending && core
}

// Startup xếp nhóm một mục khởi động.
func Startup(s *model.Startup) {
	if s.From == "store" {
		s.Category = CatApp // Windows chỉ cài gói đã ký, và gói không có một file chạy duy nhất
		return
	}
	s.Category = thing{path: s.Path, system: s.System, guard: s.Guard, inline: s.Inline, file: s.File}.category()
}

// notable xếp các nhóm theo mức đáng chú ý, cao trước.
var notable = []string{CatUnknown, CatPending, CatRemote, CatBackground, CatApp, CatSecurity, CatWindows, CatCore}

// Task xếp nhóm một tác vụ và khóa phần lõi. Tác vụ có nhiều lệnh thì lấy theo lệnh đáng chú ý nhất,
// nếu không thì chỉ cần chèn thêm lệnh thứ hai vào tác vụ của Windows là qua mặt được.
func Task(t *model.Task) {
	path, core := strings.ToLower(t.Path), false
	for _, dir := range coreTasks {
		core = core || strings.HasPrefix(path, dir)
	}
	if len(t.Steps) == 0 {
		t.Category = CatUnknown
		return
	}
	pick, best := 0, len(notable)
	for i := range t.Steps {
		s := &t.Steps[i]
		s.Category = thing{path: s.Program, system: s.System, guard: s.Guard, inline: s.Inline, core: core, file: s.File}.category()
		if rank := slices.Index(notable, s.Category); rank < best {
			pick, best = i, rank
		}
	}
	t.Step, t.Also = t.Steps[pick], nil
	for i, s := range t.Steps {
		if i != pick {
			t.Also = append(t.Also, s.Command)
		}
	}
	t.Locked = locked(t.Category, core)
}
