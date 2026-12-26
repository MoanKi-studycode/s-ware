package engine

import (
	"cmp"
	"math"
	"slices"
	"strconv"
	"strings"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// Phần "Kiểm tra máy" trả lời hai câu: cái gì đang làm máy nặng, và cái gì tắt được mà không hỏng gì. Mọi kết luận đều
// tính từ số đo trên máy này, không gửi gì ra ngoài.

const (
	usageOver = 5 * time.Minute // khoảng lấy trung bình
	usageMin  = 20 * time.Second

	heavyCPU = 5.0  // phần trăm cả máy
	heavyGPU = 30.0 // phần trăm card đồ họa
	heavyMem = 8.0  // phần trăm RAM của máy
	heavyIO  = 10 << 20
	heavyNet = 640 << 10 // khoảng 5 Mbps

	// Dưới mức này thì tắt đi cũng không thấy khác, chỉ làm danh sách dài ra.
	worthMem = 5 << 20
	worthCPU = 0.1
)

type usage struct {
	cpu, gpu, io, net float64
	span              time.Duration
}

// add cộng thêm một nhịp. Lúc mới mở thì chia đều cho cả khoảng đã đo, về sau phần cũ mờ dần.
func (u *usage) add(dt time.Duration, cpu, gpu, io, net float64) {
	dt = min(dt, 10*time.Second) // máy vừa ngủ dậy
	if dt <= 0 {
		return
	}
	u.span += dt
	w := max(float64(dt)/float64(u.span), 1-math.Exp(-float64(dt)/float64(usageOver/2)))
	u.cpu += w * (cpu - u.cpu)
	u.gpu += w * (gpu - u.gpu)
	u.io += w * (io - u.io)
	u.net += w * (net - u.net)
}

func (u usage) now() model.Usage {
	return model.Usage{CPU: u.cpu, GPU: u.gpu, IO: u.io, Net: u.net, Span: u.span}
}

// optional là các dịch vụ của Windows mà máy gia đình thường không cần. Dịch vụ khác của Windows không được đưa vào gợi
// ý, dù về kỹ thuật là tắt được: lời khuyên sai ở đây đáng ghét hơn là thiếu lời khuyên. SharedAccess và iphlpsvc từng
// có ở đây, nhưng máy ảo, WSL và điểm phát sóng di động cần chúng để có mạng.
var optional = names("DiagTrack dmwappushservice MapsBroker RetailDemo Fax RemoteRegistry WerSvc PhoneSvc WMPNetworkSvc lfsvc " +
	"XblAuthManager XblGameSave XboxNetApiSvc XboxGipSvc SEMgrSvc WpcMonSvc TermService wisvc TrkWks CscService SNMP")

type group struct {
	head *model.Row
	model.Usage
	mem     uint64
	window  bool
	locked  bool
	vm      bool // có máy ảo
	wsl     bool // máy ảo đó là của WSL
	users   []string
	hosts   int // số tiến trình là dịch vụ
	cats    map[string]bool
	signer  map[string]bool
	strange bool // có file chưa rõ nguồn gốc
}

// Check xét trạng thái gần nhất cùng danh sách dịch vụ và mục khởi động đã xếp nhóm.
func Check(st *model.State, services []model.Service, startup []model.Startup) model.Checkup {
	out := model.Checkup{Heavy: []model.Heavy{}, Spare: []model.Spare{}}
	if st == nil || len(st.Usage) != len(st.Rows) {
		return out
	}
	groups, byPID, own := gather(st)
	for _, g := range groups {
		out.Span = max(out.Span, int(min(g.Span, usageOver)/time.Second))
	}
	for root, g := range groups {
		if h, ok := heavy(root, g, st.Machine.MemTotal); ok {
			out.Heavy = append(out.Heavy, h)
		}
	}
	// Quy về cùng thang phần trăm để thứ ảnh hưởng tới máy nhiều nhất đứng đầu.
	weight := func(h model.Heavy) float64 {
		return h.CPU + h.GPU/4 + 100*float64(h.Mem)/float64(max(st.Machine.MemTotal, 1)) + h.IO/(4<<20)
	}
	slices.SortFunc(out.Heavy, func(a, b model.Heavy) int {
		return cmp.Or(cmp.Compare(weight(b), weight(a)), cmp.Compare(a.Root, b.Root))
	})

	for i := range services {
		if x, ok := spareService(&services[i], byPID, own, groups); ok {
			out.Spare = append(out.Spare, x)
		}
	}
	for i := range startup {
		if x, ok := spareStartup(&startup[i], groups); ok {
			out.Spare = append(out.Spare, x)
		}
	}
	slices.SortStableFunc(out.Spare, func(a, b model.Spare) int {
		return cmp.Or(cmp.Compare(b.CPU*(100<<20)+float64(b.Mem), a.CPU*(100<<20)+float64(a.Mem)), cmp.Compare(a.Name, b.Name))
	})
	return out
}

func gather(st *model.State) (map[string]*group, map[uint32]*model.Row, map[uint32]model.Usage) {
	groups, byPID, own := map[string]*group{}, map[uint32]*model.Row{}, map[uint32]model.Usage{}
	for i := range st.Rows {
		r, u := &st.Rows[i], st.Usage[i]
		byPID[r.ID.PID], own[r.ID.PID] = r, u
		g := groups[r.Root]
		if g == nil {
			g = &group{head: r, cats: map[string]bool{}, signer: map[string]bool{}}
			groups[r.Root] = g
		}
		if r.ID.String() == r.Root || g.head.ID.String() != r.Root && r.ID.Start < g.head.ID.Start {
			g.head = r
		}
		g.CPU, g.GPU, g.IO, g.Net = g.CPU+u.CPU, min(g.GPU+u.GPU, 100), g.IO+u.IO, g.Net+u.Net
		g.Span, g.mem = max(g.Span, u.Span), g.mem+r.Mem
		g.window, g.locked = g.window || r.Window != "", g.locked || r.Locked
		// Tên thì ai cũng đặt được, nhưng chỉ tiến trình của nhân Windows mới bị khóa mà không có file.
		g.wsl = g.wsl || IsWSL(r)
		g.vm = g.vm || r.System && strings.HasPrefix(strings.ToLower(r.Name), "vmmem") || r.Microsoft && r.System && strings.EqualFold(r.Name, "vmwp.exe")
		g.users = append(g.users, strings.Fields(r.VMFor)...)
		if r.Services != "" {
			g.hosts++
		}
		g.strange = g.strange || r.Category == CatUnknown && r.Path != ""
		g.cats[r.Category], g.signer[r.Signer] = true, true
	}
	return groups, byPID, own
}

// IsWSL cho biết r có phải phần bộ nhớ của máy ảo WSL không. Chỉ xét tên và việc nó không có file, nên chỉ dùng để giải thích và
// để hiện nút tắt WSL. Nút đó gọi công cụ của Windows chứ không đụng vào tiến trình này, nên mượn tên cũng không lợi dụng được gì.
func IsWSL(r *model.Row) bool { return r.Path == "" && strings.EqualFold(r.Name, "vmmemWSL") }

func heavy(root string, g *group, memTotal uint64) (model.Heavy, bool) {
	h := model.Heavy{Root: root, CPU: round1(g.CPU), GPU: round1(g.GPU), Mem: g.mem, IO: math.Round(g.IO), Net: math.Round(g.Net)}
	if g.Span < usageMin {
		return h, false
	}
	for _, x := range []struct {
		why string
		yes bool
	}{
		{"cpu", g.CPU >= heavyCPU}, {"gpu", g.GPU >= heavyGPU}, {"mem", memTotal > 0 && 100*float64(g.mem)/float64(memTotal) >= heavyMem},
		{"io", g.IO >= heavyIO}, {"net", g.Net >= heavyNet},
	} {
		if x.yes {
			h.Why = append(h.Why, x.why)
		}
	}
	// Xét từ điều phải cẩn thận nhất. Một nhóm có lẫn thứ chưa rõ nguồn gốc thì nói về thứ đó trước.
	switch {
	case g.strange:
		h.Say = "unknown"
	case g.wsl:
		h.Say, h.Users = "wsl", g.users
	case g.vm:
		h.Say = "vm"
	case g.cats[CatUnknown]:
		h.Say = "blank" // không có file nào để nói là tốt hay xấu
	case g.locked || g.cats[CatCore]:
		h.Say = "core"
	case g.cats[CatSecurity]:
		h.Say = "security"
	case g.window:
		h.Say = "yours"
	case g.head.Category == CatWindows:
		h.Say = "windows"
	default:
		h.Say = "idle"
	}
	return h, len(h.Why) > 0
}

func spareService(s *model.Service, byPID map[uint32]*model.Row, own map[uint32]model.Usage, groups map[string]*group) (model.Spare, bool) {
	x := model.Spare{Kind: "svc", ID: s.Name, Name: s.Display, Path: s.Path, Start: s.Start}
	if s.State != "running" || s.Locked || s.Protected || s.Risk != nil && s.Risk.Level != "" {
		return x, false // mục đáng ngờ có chỗ riêng, không để lẫn vào lời khuyên dọn máy
	}
	name := strings.ToLower(s.Name)
	if i := strings.LastIndexByte(name, '_'); i > 0 {
		name = name[:i]
	}
	switch s.Category {
	case CatWindows:
		if !optional[name] {
			return x, false
		}
		x.Why = "optional"
	case CatBackground:
		x.Why = "updater"
	case CatApp:
		x.Why = "app"
	default:
		return x, false
	}
	if r := byPID[s.PID]; r != nil {
		g := groups[r.Root]
		x.Shared = strings.Count(r.Services, ", ")
		switch {
		case x.Shared > 0: // không biết phần nào là của dịch vụ này
		case g.hosts > 1: // nhóm có nhiều dịch vụ thì mỗi dịch vụ chỉ nhận phần của chính nó, nếu không sẽ đếm trùng
			x.CPU, x.Mem = round1(own[s.PID].CPU), r.Mem
		default:
			x.CPU, x.Mem = round1(g.CPU), g.mem
		}
		if x.Shared == 0 && x.Mem < worthMem && x.CPU < worthCPU {
			return x, false
		}
		if g.window {
			return x, false
		}
	}
	// Ứng dụng đang mở thì đang cần dịch vụ của nó.
	return x, s.Category == CatWindows || !openNear(s.Path, s.File, groups)
}

func spareStartup(s *model.Startup, groups map[string]*group) (model.Spare, bool) {
	x := model.Spare{Kind: "startup", ID: s.ID, Name: s.Name, Path: s.Path}
	if !s.Enabled || s.From == "wmi" || s.Risk != nil && s.Risk.Level != "" {
		return x, false
	}
	switch s.Category {
	case CatBackground:
		x.Why = "updater"
	case CatApp:
		x.Why = "app"
	default:
		return x, false
	}
	if s.File != nil && s.File.Title != "" && s.File.Sig.State == model.SigValid {
		x.Name = s.File.Title
	}
	for root, g := range groups {
		// Nhiều ứng dụng khai báo một trình khởi chạy nằm cạnh ứng dụng thật, nên so theo thư mục và người ký.
		if s.Path == "" || g.head.Path == "" || g.head.Category == CatUnknown {
			continue
		}
		same := strings.EqualFold(g.head.Path, s.Path)
		if !same && s.File != nil && s.File.Sig.Signer != "" {
			same = g.head.Signer == s.File.Sig.Signer && within(g.head.Path, s.Path)
		}
		if !same {
			continue
		}
		if g.locked { // chính S-ware
			return x, false
		}
		x.CPU, x.Mem, x.Open = x.CPU+g.CPU, x.Mem+g.mem, x.Open || g.window
		if x.Root == "" || older(root, x.Root) {
			x.Root = root
		}
	}
	x.CPU = round1(x.CPU)
	// Mục không để lại gì đang chạy thì chỉ tốn vài giây lúc đăng nhập, không đáng làm phiền người dùng.
	return x, x.Root != ""
}

// older giữ kết quả không đổi giữa các lần gọi, vì map của Go duyệt theo thứ tự ngẫu nhiên.
func older(a, b string) bool {
	start := func(id string) uint64 {
		_, at, _ := strings.Cut(id, "-")
		n, _ := strconv.ParseUint(at, 10, 64)
		return n
	}
	return start(a) < start(b)
}

// openNear cho biết ứng dụng của dịch vụ này có đang mở cửa sổ không.
func openNear(path string, f *model.FileInfo, groups map[string]*group) bool {
	if path == "" || f == nil || f.Sig.Signer == "" {
		return false
	}
	for _, g := range groups {
		if g.window && g.signer[f.Sig.Signer] && g.head.Path != "" && (within(path, g.head.Path) || within(g.head.Path, path)) {
			return true
		}
	}
	return false
}
