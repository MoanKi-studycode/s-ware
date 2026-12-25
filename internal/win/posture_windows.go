package win

import (
	"encoding/binary"
	"os"
	"path/filepath"
	"strings"
	"syscall"
	"unsafe"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

const (
	ntKey     = `SOFTWARE\Microsoft\Windows NT\CurrentVersion\`
	nt32Key   = `SOFTWARE\WOW6432Node\Microsoft\Windows NT\CurrentVersion\`
	ifeoKey   = `Image File Execution Options`
	taskTree  = ntKey + `Schedule\TaskCache\Tree`
	exclKey   = `SOFTWARE\Microsoft\Windows Defender\Exclusions\`
	policyKey = `SOFTWARE\Policies\Microsoft\Windows Defender`
	explorer  = `Software\Microsoft\Windows\CurrentVersion\Explorer\`
)

// Audit gom những chỗ mã độc hay bám mà Task Manager không cho thấy. Chỉ đọc, việc đánh giá là của engine.
func (m *Machine) Audit() (*model.Audit, error) {
	a := &audit{m: m, p: newPaths()}
	a.debuggers()
	a.winlogon()
	a.appInit()
	a.com()
	a.exclusions()
	a.hosts()
	a.pasted()
	if err := a.services(); err != nil {
		return nil, err
	}
	a.tasks()
	a.drivers()
	return &a.out, nil
}

type audit struct {
	m   *Machine
	p   *paths
	out model.Audit
}

func (a *audit) blind(what string) { a.out.Blind = append(a.out.Blind, what) }

// add xét file mà dòng lệnh thật sự chạy.
func (a *audit) add(kind, name, where, value string) {
	f := model.Finding{Kind: kind, Name: name, Where: where, Value: value}
	f.Path, f.Via, _ = a.p.target(value)
	f.File, f.System, _ = a.m.origin(a.p, f.Path)
	a.out.Findings = append(a.out.Findings, f)
}

// debuggers đọc IFEO: ghi một chương trình vào đây là nó được chạy thay cho chương trình trùng tên.
func (a *audit) debuggers() {
	for _, base := range []string{ntKey, nt32Key} {
		root, ok := openKey(syscall.HKEY_LOCAL_MACHINE, base+ifeoKey)
		if !ok {
			a.blind("ifeo")
			return
		}
		for _, name := range root.keys() {
			path := base + ifeoKey + `\` + name
			k, ok := openKey(syscall.HKEY_LOCAL_MACHINE, path)
			if !ok {
				continue
			}
			if v := k.text("Debugger"); v != "" {
				a.add("ifeo", name, `HKLM\`+path, v)
			}
			k.close()
			// Cách thứ hai: Windows chạy chương trình này mỗi khi chương trình trùng tên thoát.
			exit := base + `SilentProcessExit\` + name
			if k, ok := openKey(syscall.HKEY_LOCAL_MACHINE, exit); ok {
				if v := k.text("MonitorProcess"); v != "" {
					a.add("ifeo", name, `HKLM\`+exit, v)
				}
				k.close()
			}
		}
		root.close()
	}
}

func (a *audit) winlogon() {
	for _, r := range []struct {
		root syscall.Handle
		name string
	}{{syscall.HKEY_LOCAL_MACHINE, `HKLM\`}, {syscall.HKEY_CURRENT_USER, `HKCU\`}} {
		k, ok := openKey(r.root, ntKey+"Winlogon")
		if !ok {
			continue
		}
		for name, normal := range map[string]string{"Shell": winDir() + `\explorer.exe`, "Userinit": sysDir + `\userinit.exe`} {
			for _, part := range extraShell(a.p, k.text(name), normal) {
				a.add("winlogon", name, r.name+ntKey+"Winlogon", part)
			}
		}
		k.close()
	}
}

// extraShell trả về các chương trình khác với chương trình mặc định trong danh sách cách nhau bằng dấu phẩy.
func extraShell(p *paths, value, normal string) []string {
	var out []string
	for _, part := range strings.Split(value, ",") {
		part = strings.TrimSpace(part)
		if part == "" || strings.EqualFold(part, filepath.Base(normal)) || strings.EqualFold(strings.Trim(p.expand(part), `"`), normal) {
			continue
		}
		out = append(out, part)
	}
	return out
}

func (a *audit) appInit() {
	for _, base := range []string{ntKey, nt32Key} {
		k, ok := openKey(syscall.HKEY_LOCAL_MACHINE, base+"Windows")
		if !ok {
			continue
		}
		if k.number("LoadAppInit_DLLs") != 0 {
			for _, dll := range strings.FieldsFunc(k.text("AppInit_DLLs"), func(r rune) bool { return r == ',' || r == ' ' }) {
				a.add("appinit", filepath.Base(dll), `HKLM\`+base+"Windows", dll)
			}
		}
		k.close()
	}
}

// com tìm đăng ký COM trong phần của người dùng. Windows xét phần này trước phần của máy, nên ghi trùng
// mã của Windows vào đây là chương trình khác sẽ nạp DLL của kẻ xấu.
func (a *audit) com() {
	const classes = `Software\Classes\CLSID`
	root, ok := openKey(syscall.HKEY_CURRENT_USER, classes)
	if !ok {
		return // chưa có chương trình nào đăng ký, là chuyện bình thường
	}
	defer root.close()
	for _, id := range root.keys() {
		for _, kind := range []string{"InprocServer32", "LocalServer32"} {
			path := classes + `\` + id + `\` + kind
			k, ok := openKey(syscall.HKEY_CURRENT_USER, path)
			if !ok {
				continue
			}
			v := k.text("")
			k.close()
			if v == "" {
				continue
			}
			f := model.Finding{Kind: "com", Name: id, Where: `HKCU\` + path, Value: v}
			if kind == "InprocServer32" {
				f.Path = a.p.program(`"` + strings.Trim(v, `"`) + `"`) // chỉ là đường dẫn, không phải dòng lệnh
			} else {
				f.Path, f.Via, _ = a.p.target(v)
			}
			f.File, f.System, _ = a.m.origin(a.p, f.Path)
			if k, ok := openKey(syscall.HKEY_LOCAL_MACHINE, path); ok {
				f.Shadows = true
				k.close()
			}
			a.out.Findings = append(a.out.Findings, f)
		}
	}
}

func (a *audit) exclusions() {
	for _, where := range []string{exclKey, policyKey + `\Exclusions\`} {
		for kind, name := range map[string]string{"path": "Paths", "extension": "Extensions", "process": "Processes"} {
			k, ok := openKey(syscall.HKEY_LOCAL_MACHINE, where+name)
			if !ok {
				// Windows giấu danh sách này khỏi tài khoản thường, để mã độc không biết chỗ mà núp.
				if where == exclKey && kind == "path" {
					a.blind("exclusions")
				}
				continue
			}
			for _, v := range k.values() {
				a.out.Findings = append(a.out.Findings, model.Finding{Kind: kind, Name: v, Where: `HKLM\` + where + name, Value: v})
			}
			k.close()
		}
	}
	for path, name := range map[string]string{policyKey: "DisableAntiSpyware", policyKey + `\Real-Time Protection`: "DisableRealtimeMonitoring"} {
		if k, ok := openKey(syscall.HKEY_LOCAL_MACHINE, path); ok {
			if k.number(name) == 1 {
				a.out.Findings = append(a.out.Findings, model.Finding{Kind: "policy", Name: name, Where: `HKLM\` + path, Value: name + " = 1"})
			}
			k.close()
		}
	}
}

func (a *audit) hosts() {
	const most = 4 << 20
	path := sysDir + `\drivers\etc\hosts`
	st, err := os.Stat(path)
	if os.IsNotExist(err) {
		return
	}
	if err != nil || st.Size() > most {
		a.blind("hosts")
		return
	}
	b, err := os.ReadFile(path)
	if err != nil {
		a.blind("hosts")
		return
	}
	a.out.Findings = append(a.out.Findings, model.Finding{Kind: "hosts", Name: "hosts", Where: path, Value: string(b)})
}

// pasted đọc những lệnh từng được gõ hoặc dán vào hộp Run và thanh địa chỉ của cửa sổ thư mục.
func (a *audit) pasted() {
	for _, list := range []string{"RunMRU", "TypedPaths"} {
		k, ok := openKey(syscall.HKEY_CURRENT_USER, explorer+list)
		if !ok {
			continue
		}
		for _, name := range k.values() {
			if name == "MRUList" {
				continue
			}
			if v := strings.TrimSuffix(k.text(name), `\1`); v != "" {
				a.out.Findings = append(a.out.Findings, model.Finding{Kind: "run", Name: list, Where: `HKCU\` + explorer + list, Value: v})
			}
		}
		k.close()
	}
}

// services tìm dịch vụ có trong registry mà Windows không chịu liệt kê. Kẻ xấu làm vậy bằng cách đổi quyền
// của dịch vụ để không ai hỏi được về nó.
func (a *audit) services() error {
	manager, err := openManager()
	if err != nil {
		return err
	}
	defer procCloseService.Call(manager)
	list, err := listServices(manager)
	if err != nil {
		return err
	}
	seen := make(map[string]bool, len(list))
	for _, s := range list {
		seen[strings.ToLower(s.name)] = true
	}
	root, ok := openKey(syscall.HKEY_LOCAL_MACHINE, strings.TrimSuffix(servicesKey, `\`))
	if !ok {
		a.blind("services")
		return nil
	}
	defer root.close()
	for _, name := range root.keys() {
		if seen[strings.ToLower(name)] {
			continue
		}
		k, ok := openKey(syscall.HKEY_LOCAL_MACHINE, servicesKey+name)
		if !ok {
			continue
		}
		const runsProgram, template = 0x30, 0x40
		kind, removed, cmd := k.number("Type"), k.number("DeleteFlag"), k.text("ImagePath")
		k.close()
		// Mẫu dịch vụ theo người dùng không bao giờ được liệt kê. Dịch vụ vừa gỡ thì còn khóa tới lần khởi động sau.
		if kind&runsProgram == 0 || kind&template != 0 || removed != 0 || !deniedService(manager, name) {
			continue
		}
		f := model.Finding{Kind: "service", Name: name, Where: `HKLM\` + servicesKey + name, Value: cmd}
		f.Path = a.p.serviceFile(name)
		if f.Path == "" {
			f.Path, f.Via, _ = a.p.target(cmd)
		}
		f.File, f.System, _ = a.m.origin(a.p, f.Path)
		a.out.Findings = append(a.out.Findings, f)
	}
	return nil
}

// deniedService phân biệt dịch vụ bị giấu với khóa registry bỏ lại của phần mềm đã gỡ: khóa bỏ lại thì
// Windows trả lời "không có dịch vụ này".
func deniedService(manager uintptr, name string) bool {
	h, _, e := procOpenService.Call(manager, uintptr(unsafe.Pointer(wide(name))), svcQueryStatus)
	if h != 0 {
		procCloseService.Call(h)
		return false
	}
	return e == syscall.ERROR_ACCESS_DENIED
}

// drivers gom file của mọi driver đã cài hoặc đang nạp trong nhân. Phải xét cả hai: kẻ xấu hay nạp một driver
// có lỗ hổng rồi xóa ngay phần khai báo.
func (a *audit) drivers() {
	if microsoftBlocklist() == nil {
		a.blind("drivers")
	}
	seen := map[string]bool{}
	add := func(path, where string) {
		if key := strings.ToLower(path); path != "" && !seen[key] && isDriver(path) {
			seen[key] = true
			f := model.Finding{Kind: "driver", Name: filepath.Base(path), Where: where, Path: path}
			if f.File, f.System, _ = a.m.origin(a.p, path); f.File != nil && f.File.Sig.State == model.SigUnknown {
				return // file không còn, thường là của phần mềm đã gỡ
			}
			a.out.Findings = append(a.out.Findings, f)
		}
	}
	root, ok := openKey(syscall.HKEY_LOCAL_MACHINE, strings.TrimSuffix(servicesKey, `\`))
	if ok {
		for _, name := range root.keys() {
			k, ok := openKey(syscall.Handle(root), name)
			if !ok {
				continue
			}
			const runsInKernel = 0x0b
			if kind := k.number("Type"); kind != 0 && kind&^runsInKernel == 0 {
				cmd := k.text("ImagePath")
				if cmd == "" {
					cmd = `System32\drivers\` + name + `.sys`
				}
				add(a.p.program(cmd), `HKLM\`+servicesKey+name)
			}
			k.close()
		}
		root.close()
	}
	for _, path := range loadedModules() {
		add(a.p.program(`"`+path+`"`), "kernel")
	}
}

// loadedModules trả về đường dẫn các file đang nằm trong nhân.
func loadedModules() []string {
	const classModules = 11
	buf := make([]byte, 256<<10)
	for range 4 {
		var n uint32
		st, _, _ := procNtQuery.Call(classModules, uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)), uintptr(unsafe.Pointer(&n)))
		switch uint32(st) {
		case 0:
			return parseModules(buf[:min(int(n), len(buf))])
		case statusLengthMismatch:
			buf = make([]byte, max(int(n), len(buf))+16<<10)
		default:
			return nil
		}
	}
	return nil
}

// parseModules đọc RTL_PROCESS_MODULES bản 64 bit.
func parseModules(b []byte) []string {
	const head, entry, offPath = 8, 296, 40
	if len(b) < head {
		return nil
	}
	var out []string
	count := int(binary.LittleEndian.Uint32(b))
	for at := head; count > 0 && at+entry <= len(b); at, count = at+entry, count-1 {
		if path := ansi(b[at+offPath : at+entry]); path != "" {
			out = append(out, path)
		}
	}
	return out
}

// tasks tìm tác vụ bị xóa phần mô tả quyền (SD). Thiếu nó, tác vụ vẫn chạy nhưng không công cụ nào của
// Windows liệt kê ra.
func (a *audit) tasks() {
	root, ok := openKey(syscall.HKEY_LOCAL_MACHINE, taskTree)
	if !ok {
		a.blind("tasks")
		return
	}
	root.close()
	denied := false
	var walk func(at string, depth int)
	walk = func(at string, depth int) {
		k, ok := openKey(syscall.HKEY_LOCAL_MACHINE, taskTree+at)
		if !ok {
			denied = true
			return
		}
		defer k.close()
		if k.text("Id") != "" {
			if _, sd := k.raw("SD"); len(sd) <= 2 {
				a.out.Findings = append(a.out.Findings, model.Finding{Kind: "task", Name: at, Where: `HKLM\` + taskTree + at})
			}
		}
		if depth < 16 {
			for _, name := range k.keys() {
				walk(at+`\`+name, depth+1)
			}
		}
	}
	walk("", 0)
	if denied {
		a.blind("tasks")
	}
}
