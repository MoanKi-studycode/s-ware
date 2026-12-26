package win

import (
	"encoding/binary"
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"syscall"
	"time"
	"unsafe"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

var (
	advapi32          = dll("advapi32.dll")
	procRegEnumValue  = advapi32.NewProc("RegEnumValueW")
	procOpenSCManager = advapi32.NewProc("OpenSCManagerW")
	procOpenService   = advapi32.NewProc("OpenServiceW")
	procCloseService  = advapi32.NewProc("CloseServiceHandle")
	procEnumServices  = advapi32.NewProc("EnumServicesStatusExW")
	procServiceConfig = advapi32.NewProc("QueryServiceConfigW")
	procServiceMore   = advapi32.NewProc("QueryServiceConfig2W")

	procLoadString = dll("shlwapi.dll").NewProc("SHLoadIndirectString")
)

// ---- Registry ----

type key syscall.Handle

func openKey(root syscall.Handle, path string) (key, bool) {
	var k syscall.Handle
	err := syscall.RegOpenKeyEx(root, wide(path), 0, syscall.KEY_READ, &k)
	return key(k), err == nil
}

func (k key) close() { syscall.RegCloseKey(syscall.Handle(k)) }

func (k key) raw(name string) (uint32, []byte) {
	var kind, n uint32
	if syscall.RegQueryValueEx(syscall.Handle(k), wide(name), nil, &kind, nil, &n) != nil || n == 0 || n > 1<<20 {
		return 0, nil
	}
	b := make([]byte, n+2) // hai byte dư bảo đảm chuỗi luôn có ký tự kết thúc
	if syscall.RegQueryValueEx(syscall.Handle(k), wide(name), nil, &kind, &b[0], &n) != nil {
		return 0, nil
	}
	return kind, b[:n+2]
}

func (k key) text(name string) string {
	kind, b := k.raw(name)
	if kind != syscall.REG_SZ && kind != syscall.REG_EXPAND_SZ {
		return ""
	}
	return textZ(b)
}

func (k key) number(name string) uint32 {
	kind, b := k.raw(name)
	if kind != syscall.REG_DWORD || len(b) < 4 {
		return 0
	}
	return binary.LittleEndian.Uint32(b)
}

func (k key) values() []string {
	var out []string
	for i := range uint32(4096) {
		name := make([]uint16, 16384)
		n := uint32(len(name))
		if r, _, _ := procRegEnumValue.Call(uintptr(k), uintptr(i), uintptr(unsafe.Pointer(&name[0])), uintptr(unsafe.Pointer(&n)), 0, 0, 0, 0); r != 0 {
			break
		}
		out = append(out, syscall.UTF16ToString(name[:n]))
	}
	return out
}

func (k key) keys() []string {
	var out []string
	for i := range uint32(8192) {
		name := make([]uint16, 256)
		n := uint32(len(name))
		if syscall.RegEnumKeyEx(syscall.Handle(k), i, &name[0], &n, nil, nil, nil, nil) != nil {
			break
		}
		out = append(out, syscall.UTF16ToString(name[:n]))
	}
	return out
}

// ---- Đường dẫn trong dòng lệnh ----

type paths struct {
	drv  *drives
	vars map[string]string
}

func folder(id syscall.GUID) string {
	var p *uint16
	r, _, _ := procKnownFolder.Call(uintptr(unsafe.Pointer(&id)), 0, 0, uintptr(unsafe.Pointer(&p)))
	if p == nil {
		return ""
	}
	defer procCoTaskFree.Call(uintptr(unsafe.Pointer(p)))
	if r != 0 {
		return ""
	}
	return syscall.UTF16ToString(unsafe.Slice(p, wcslen(p)))
}

func wcslen(p *uint16) int {
	n := 0
	for *(*uint16)(unsafe.Add(unsafe.Pointer(p), 2*n)) != 0 {
		n++
	}
	return n
}

var (
	folderStartup       = syscall.GUID{Data1: 0xB97D20BB, Data2: 0xF46A, Data3: 0x4C97, Data4: [8]byte{0xBA, 0x10, 0x5E, 0x36, 0x08, 0x43, 0x08, 0x54}}
	folderCommonStartup = syscall.GUID{Data1: 0x82A5EA35, Data2: 0xD9CD, Data3: 0x47C5, Data4: [8]byte{0x96, 0x29, 0xE1, 0x5D, 0x2F, 0x71, 0x4E, 0x6E}}
	folderProfile       = syscall.GUID{Data1: 0x5E6C858F, Data2: 0x0E22, Data3: 0x4760, Data4: [8]byte{0x9A, 0xFE, 0xEA, 0x33, 0x17, 0xB6, 0x71, 0x73}}
	folderLocal         = syscall.GUID{Data1: 0xF1B32785, Data2: 0x6FBA, Data3: 0x4FCF, Data4: [8]byte{0x9D, 0x55, 0x7B, 0x8E, 0x7F, 0x15, 0x70, 0x91}}
	folderRoaming       = syscall.GUID{Data1: 0x3EB685DB, Data2: 0x65F9, Data3: 0x4CF6, Data4: [8]byte{0xA0, 0x3A, 0xE3, 0xEF, 0x65, 0x72, 0x9F, 0x3D}}
)

// DataDir là nơi S-ware cất dữ liệu của mình.
func DataDir() string {
	dir := folder(folderLocal)
	if dir == "" {
		return ""
	}
	return dir + `\S-ware`
}

// newPaths chuẩn bị giá trị cho %SystemRoot%, %ProgramFiles%... Lấy từ Windows và HKLM, không lấy
// từ biến môi trường vì người dùng thường sửa được chúng.
func newPaths() *paths {
	win := winDir()
	p := &paths{drv: drivesNow(), vars: map[string]string{
		"systemroot": win, "windir": win, "systemdrive": win[:min(2, len(win))],
		"userprofile": folder(folderProfile), "localappdata": folder(folderLocal), "appdata": folder(folderRoaming),
	}}
	if k, ok := openKey(syscall.HKEY_LOCAL_MACHINE, `SOFTWARE\Microsoft\Windows\CurrentVersion`); ok {
		p.vars["programfiles"], p.vars["programw6432"] = k.text("ProgramFilesDir"), k.text("ProgramFilesDir")
		p.vars["programfiles(x86)"] = k.text("ProgramFilesDir (x86)")
		p.vars["commonprogramfiles"] = k.text("CommonFilesDir")
		k.close()
	}
	if k, ok := openKey(syscall.HKEY_LOCAL_MACHINE, `SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList`); ok {
		p.vars["programdata"] = p.expand(k.text("ProgramData"))
		p.vars["allusersprofile"] = p.vars["programdata"]
		k.close()
	}
	return p
}

func (p *paths) expand(s string) string {
	var out strings.Builder
	for {
		a := strings.IndexByte(s, '%')
		if a < 0 {
			break
		}
		b := strings.IndexByte(s[a+1:], '%')
		if b < 0 {
			break
		}
		if v := p.vars[strings.ToLower(s[a+1:a+1+b])]; v != "" {
			out.WriteString(s[:a] + v)
			s = s[a+b+2:]
		} else {
			out.WriteString(s[:a+1])
			s = s[a+1:]
		}
	}
	return out.String() + s
}

// program lấy đường dẫn file chạy từ một dòng lệnh.
func (p *paths) program(cmd string) string {
	s := strings.TrimSpace(p.expand(cmd))
	if rest, ok := strings.CutPrefix(s, `"`); ok {
		s, _, _ = strings.Cut(rest, `"`)
	} else {
		// Không có dấu ngoặc thì tên thư mục có thể chứa khoảng trắng, nên cắt ở phần đuôi file.
		lower := strings.ToLower(s)
		end := -1
		for _, ext := range []string{".exe", ".cmd", ".bat", ".sys", ".dll", ".com"} {
			for at := 0; ; {
				i := strings.Index(lower[at:], ext)
				if i < 0 {
					break
				}
				at += i + len(ext)
				if at == len(s) || s[at] == ' ' || s[at] == ',' {
					if end < 0 || at < end {
						end = at
					}
					break
				}
			}
		}
		if end >= 0 {
			s = s[:end]
		} else {
			s, _, _ = strings.Cut(s, " ")
		}
	}
	win := winDir()
	s = strings.TrimPrefix(s, `\??\`)
	switch lower := strings.ToLower(s); {
	case strings.HasPrefix(lower, `\systemroot\`):
		s = win + s[len(`\systemroot`):]
	case strings.HasPrefix(lower, `system32\`):
		s = win + `\` + s
	case s != "" && !strings.ContainsAny(s, `\/:`):
		s = sysDir + `\` + s
	}
	return strings.ReplaceAll(s, "/", `\`)
}

// hosts là các chương trình chạy hộ thứ khác. Chữ ký của chúng luôn hợp lệ, nên nếu dừng ở đây thì
// mã độc chỉ cần chạy qua powershell.exe là trông như một phần của Windows.
var hosts = map[string]bool{
	"rundll32.exe": true, "regsvr32.exe": true, "cmd.exe": true, "powershell.exe": true, "powershell_ise.exe": true, "pwsh.exe": true,
	"wscript.exe": true, "cscript.exe": true, "mshta.exe": true, "msiexec.exe": true, "conhost.exe": true, "forfiles.exe": true,
	"installutil.exe": true, "regasm.exe": true, "regsvcs.exe": true, "msbuild.exe": true, "pcalua.exe": true, "wmic.exe": true,
	"python.exe": true, "pythonw.exe": true, "node.exe": true, "java.exe": true, "javaw.exe": true, "autohotkey.exe": true,
}

// target tìm file thật sự được chạy trong một dòng lệnh. via là trình chạy hộ, nếu có. inline nghĩa là
// không chỉ ra được đúng một file: lệnh viết thẳng, tải từ mạng, hoặc nhờ một file hợp lệ chạy thứ khác.
func (p *paths) target(cmd string) (path, via string, inline bool) {
	path = p.program(cmd)
	if path != "" && filepath.Ext(path) == "" {
		path += ".exe" // Windows tự thêm đuôi này khi chạy
	}
	name := strings.ToLower(filepath.Base(path))
	if !hosts[name] {
		return path, "", false
	}
	args := splitArgs(p.expand(cmd))
	if len(args) > 0 {
		args = args[1:]
	}
	file := ""
	switch name {
	case "rundll32.exe":
		// Dạng "thư viện.dll,Hàm tham số".
		if len(args) > 0 && strings.EqualFold(args[0], "/d") {
			args = args[1:]
		}
		if len(args) > 0 {
			file, _, _ = strings.Cut(args[0], ",")
		}
	case "cmd.exe":
		// Chỉ nhận dạng "/c file.cmd" không kèm gì thêm: nối thêm lệnh vào sau thì file không nói lên hết.
		for len(args) > 1 && (strings.EqualFold(args[0], "/d") || strings.EqualFold(args[0], "/q") || strings.EqualFold(args[0], "/c")) {
			args = args[1:]
		}
		if len(args) == 1 && !strings.ContainsAny(args[0], "&|<>^") {
			if ext := strings.ToLower(filepath.Ext(args[0])); ext == ".cmd" || ext == ".bat" {
				file = args[0]
			}
		}
	case "regsvr32.exe":
		for _, a := range args {
			if !strings.HasPrefix(a, "/") && !strings.HasPrefix(a, "-") {
				file = a
			} else if strings.HasPrefix(strings.ToLower(a[1:]), "i:") {
				return path, name, true // tham số /i: có thể trỏ tới một kịch bản trên mạng
			}
		}
	case "powershell.exe", "pwsh.exe":
		for i := 0; i < len(args); i++ {
			switch a := strings.ToLower(args[i]); {
			case a == "-file" || a == "-f":
				if i+1 < len(args) {
					file = args[i+1]
				}
				i = len(args)
			case a == "-executionpolicy" || a == "-ep" || a == "-ex" || a == "-windowstyle" || a == "-w" || a == "-version":
				i++
			case a == "-noprofile" || a == "-nop" || a == "-noninteractive" || a == "-nologo" || a == "-noni" || a == "-sta" || a == "-mta":
			default:
				i = len(args)
			}
		}
	case "wscript.exe", "cscript.exe", "python.exe", "pythonw.exe", "node.exe":
		for _, a := range args {
			if !strings.HasPrefix(a, "/") && !strings.HasPrefix(a, "-") {
				file = a
				break
			}
			if a == "-c" || a == "-e" || a == "-m" {
				break
			}
		}
	}
	if file == "" || strings.Contains(file, "://") {
		return path, name, true
	}
	full := p.program(`"` + file + `"`)
	switch strings.ToLower(filepath.Ext(full)) {
	case "":
		if name == "rundll32.exe" || name == "regsvr32.exe" {
			full += ".dll"
		}
	case ".exe", ".com":
		return path, name, true
	}
	// Các thư viện của Windows chuyên chạy hộ thứ khác, và kịch bản của Windows nhận lệnh qua tham số.
	if relays[strings.ToLower(filepath.Base(full))] {
		return path, name, true
	}
	return full, name, false
}

var relays = map[string]bool{
	"shell32.dll": true, "url.dll": true, "advpack.dll": true, "ieadvpack.dll": true, "ieframe.dll": true, "mshtml.dll": true,
	"pcwutl.dll": true, "setupapi.dll": true, "syssetup.dll": true, "zipfldr.dll": true, "scrobj.dll": true, "shdocvw.dll": true,
	"desk.cpl": true, "dfshim.dll": true, "comsvcs.dll": true, "syncappvpublishingserver.vbs": true, "pubprn.vbs": true, "winrm.vbs": true,
}

// splitArgs tách dòng lệnh theo dấu cách, giữ nguyên phần trong dấu ngoặc kép.
func splitArgs(s string) []string {
	var out []string
	var b strings.Builder
	quoted, any := false, false
	for _, r := range s {
		switch {
		case r == '"':
			quoted, any = !quoted, true
		case (r == ' ' || r == '\t') && !quoted:
			if any {
				out = append(out, b.String())
			}
			b.Reset()
			any = false
		default:
			b.WriteRune(r)
			any = true
		}
	}
	if any {
		out = append(out, b.String())
	}
	return out
}

// ---- Dịch vụ ----

var (
	serviceStates = map[uint32]string{1: "stopped", 2: "pending", 3: "pending", 4: "running", 5: "pending", 6: "pending", 7: "paused"}
	serviceStarts = map[uint32]string{0: "auto", 1: "auto", 2: "auto", 3: "manual", 4: "disabled"}
)

type serviceEntry struct {
	name, display string
	state, pid    uint32
}

// listServices trả về cả dịch vụ đang chạy và đã dừng.
func listServices(manager uintptr) ([]serviceEntry, error) {
	const byStatus, win32, all, entry, moreData = 0, 0x30, 3, 56, 234
	buf := make([]byte, 256<<10)
	for range 4 {
		var need, count, resume uint32
		r, _, e := procEnumServices.Call(manager, byStatus, win32, all, uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)),
			uintptr(unsafe.Pointer(&need)), uintptr(unsafe.Pointer(&count)), uintptr(unsafe.Pointer(&resume)), 0)
		if r != 0 {
			le := binary.LittleEndian
			b := blob{buf, uint64(uintptr(unsafe.Pointer(&buf[0])))}
			out := make([]serviceEntry, 0, count)
			for i := range int(count) {
				if (i+1)*entry > len(buf) {
					break
				}
				s := buf[i*entry:]
				out = append(out, serviceEntry{b.text(le.Uint64(s)), b.text(le.Uint64(s[8:])), le.Uint32(s[20:]), le.Uint32(s[44:])})
			}
			return out, nil
		}
		if e != syscall.Errno(moreData) {
			return nil, fmt.Errorf("EnumServicesStatusEx: %w", e)
		}
		buf = make([]byte, len(buf)+int(need)+4096)
	}
	return nil, fmt.Errorf("danh sách dịch vụ quá lớn")
}

// blob là vùng nhớ Windows điền vào, trong đó các con trỏ trỏ ngược lại chính nó.
type blob struct {
	b    []byte
	base uint64
}

func (b blob) text(ptr uint64) string {
	if ptr < b.base || ptr-b.base >= uint64(len(b.b)) {
		return ""
	}
	return textZ(b.b[ptr-b.base:])
}

func openManager() (uintptr, error) {
	const connect, enumerate = 1, 4
	h, _, e := procOpenSCManager.Call(0, 0, connect|enumerate)
	if h == 0 {
		return 0, fmt.Errorf("OpenSCManager: %w", e)
	}
	return h, nil
}

// watchServices nhớ dịch vụ nào chạy trong tiến trình nào, để phân biệt các svchost.exe với nhau.
func (m *Machine) watchServices() {
	for {
		if h, err := openManager(); err == nil {
			if list, err := listServices(h); err == nil {
				by := map[uint32][]string{}
				for _, s := range list {
					if s.pid != 0 {
						by[s.pid] = append(by[s.pid], s.display)
					}
				}
				names := make(map[uint32]string, len(by))
				for pid, l := range by {
					slices.Sort(l)
					names[pid] = strings.Join(l, ", ")
				}
				m.mu.Lock()
				m.services = names
				m.mu.Unlock()
			}
			procCloseService.Call(h)
		}
		dropSpare()
		for i := range 12 { // không ai xem thì một phút đọc lại một lần là đủ
			if time.Sleep(5 * time.Second); i >= 2 && !m.quiet.Load() {
				break
			}
		}
	}
}

func (m *Machine) Services() ([]model.Service, error) {
	h, err := openManager()
	if err != nil {
		return nil, err
	}
	defer procCloseService.Call(h)
	list, err := listServices(h)
	if err != nil {
		return nil, err
	}
	p := newPaths()
	out := make([]model.Service, 0, len(list))
	for _, e := range list {
		s := model.Service{Name: e.name, Display: e.display, PID: e.pid, State: serviceStates[e.state]}
		describeService(h, p, &s)
		s.File, s.System, s.Guard = m.origin(p, s.Path)
		out = append(out, s)
	}
	return out, nil
}

func describeService(manager uintptr, p *paths, s *model.Service) {
	const queryConfig, description, triggers, delayed = 1, 1, 8, 3
	h, _, _ := procOpenService.Call(manager, uintptr(unsafe.Pointer(wide(s.Name))), queryConfig)
	if h == 0 {
		// Vài dịch vụ của Windows không cho người dùng thường hỏi cấu hình, nhưng registry thì đọc được.
		if k, ok := openKey(syscall.HKEY_LOCAL_MACHINE, servicesKey+s.Name); ok {
			s.Command, s.User = k.text("ImagePath"), k.text("ObjectName")
			s.Start = serviceStarts[k.number("Start")]
			k.close()
			if k, ok := openKey(syscall.HKEY_LOCAL_MACHINE, servicesKey+s.Name+`\TriggerInfo`); ok {
				if s.Start == "manual" && len(k.keys()) > 0 {
					s.Start = "trigger"
				}
				k.close()
			}
			s.Path = p.serviceFile(s.Name)
		}
		return
	}
	defer procCloseService.Call(h)
	le := binary.LittleEndian
	buf := make([]byte, 8<<10)
	b := blob{buf, uint64(uintptr(unsafe.Pointer(&buf[0])))}
	var need uint32
	if ok, _, _ := procServiceConfig.Call(h, uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)), uintptr(unsafe.Pointer(&need))); ok != 0 {
		s.Start = serviceStarts[le.Uint32(buf[4:])]
		s.Command, s.User = b.text(le.Uint64(buf[16:])), b.text(le.Uint64(buf[48:]))
		s.Path = p.program(s.Command)
	}
	more := func(level uintptr) bool {
		clear(buf)
		ok, _, _ := procServiceMore.Call(h, level, uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)), uintptr(unsafe.Pointer(&need)))
		return ok != 0
	}
	const launchProtected = 12
	s.Protected = more(launchProtected) && le.Uint32(buf) != 0
	if more(description) {
		s.About = b.text(le.Uint64(buf))
	}
	switch {
	case s.Start == "auto" && more(delayed) && le.Uint32(buf) != 0:
		s.Start = "delayed"
	case s.Start == "manual" && more(triggers) && le.Uint32(buf) != 0:
		s.Start = "trigger"
	}
	if strings.EqualFold(filepath.Base(s.Path), "svchost.exe") {
		s.Path = p.serviceFile(s.Name)
	}
}

const servicesKey = `SYSTEM\CurrentControlSet\Services\`

// serviceFile tìm file của dịch vụ trong registry. svchost.exe luôn là của Microsoft, còn mã thật của
// dịch vụ nằm trong DLL ghi ở ServiceDll.
func (p *paths) serviceFile(name string) string {
	image := ""
	// Dịch vụ theo người dùng có tên dạng "CDPUserSvc_3a5f2"; cấu hình nằm ở mục gốc.
	all := []string{name}
	if i := strings.LastIndexByte(name, '_'); i > 0 {
		all = append(all, name[:i])
	}
	for _, n := range all {
		for _, sub := range []string{`\Parameters`, ``} {
			k, ok := openKey(syscall.HKEY_LOCAL_MACHINE, servicesKey+n+sub)
			if !ok {
				continue
			}
			file := k.text("ServiceDll")
			if image == "" && sub == "" {
				image = k.text("ImagePath")
			}
			k.close()
			if file != "" {
				return p.program(file)
			}
		}
	}
	return p.program(image)
}

// ---- Mục khởi động ----

const (
	runKey      = `Software\Microsoft\Windows\CurrentVersion\Run`
	runKey32    = `Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run`
	approvedKey = `Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\`
	packagesKey = `Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages`
	storeKey    = `Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData`
)

// approved đọc trạng thái mà Task Manager lưu. Không có giá trị nghĩa là chưa ai tắt.
func approved(b []byte) bool { return len(b) == 0 || b[0]&1 == 0 }

func (m *Machine) Startup() ([]model.Startup, error) {
	p := newPaths()
	out := []model.Startup{}
	add := func(s model.Startup) {
		s.File, s.System, s.Guard = m.origin(p, s.Path)
		out = append(out, s)
	}
	state := func(root syscall.Handle, list, name string) bool {
		k, ok := openKey(root, approvedKey+list)
		if !ok {
			return true
		}
		defer k.close()
		_, b := k.raw(name)
		return approved(b)
	}

	for _, r := range []struct {
		root             syscall.Handle
		path, list, from string
	}{
		{syscall.HKEY_CURRENT_USER, runKey, "Run", "user"},
		{syscall.HKEY_LOCAL_MACHINE, runKey, "Run", "machine"},
		{syscall.HKEY_LOCAL_MACHINE, runKey32, "Run32", "machine32"},
	} {
		k, ok := openKey(r.root, r.path)
		if !ok {
			continue
		}
		for _, name := range k.values() {
			cmd := k.text(name)
			if cmd == "" {
				continue
			}
			s := model.Startup{ID: r.from + "|" + name, Name: name, Command: cmd, From: r.from, Enabled: state(r.root, r.list, name)}
			s.Path, s.Via, s.Inline = p.target(cmd)
			add(s)
		}
		k.close()
	}

	for _, f := range []struct {
		id   syscall.GUID
		root syscall.Handle
		from string
	}{
		{folderStartup, syscall.HKEY_CURRENT_USER, "folder"},
		{folderCommonStartup, syscall.HKEY_LOCAL_MACHINE, "folderAll"},
	} {
		dir := folder(f.id)
		files, err := os.ReadDir(dir)
		if dir == "" || err != nil {
			continue
		}
		for _, e := range files {
			if e.IsDir() || strings.EqualFold(e.Name(), "desktop.ini") {
				continue
			}
			full := filepath.Join(dir, e.Name())
			s := model.Startup{ID: f.from + "|" + e.Name(), Name: strings.TrimSuffix(e.Name(), filepath.Ext(e.Name())), Command: full, Path: full, From: f.from,
				Enabled: state(f.root, "StartupFolder", e.Name())}
			if strings.EqualFold(filepath.Ext(e.Name()), ".lnk") {
				if b, err := os.ReadFile(full); err == nil {
					if target := lnkTarget(b); target != "" {
						s.Path = target
					}
				}
			}
			add(s)
		}
	}

	// Ứng dụng Store tự khai mục khởi động trong gói của nó.
	if k, ok := openKey(syscall.HKEY_CURRENT_USER, storeKey); ok {
		names := packageNames()
		for _, pkg := range k.keys() {
			pk, ok := openKey(syscall.Handle(k), pkg)
			if !ok {
				continue
			}
			for _, task := range pk.keys() {
				tk, ok := openKey(syscall.Handle(pk), task)
				if !ok {
					continue
				}
				if kind, b := tk.raw("State"); kind == syscall.REG_DWORD {
					v := binary.LittleEndian.Uint32(b)
					name := names[strings.ToLower(pkg)]
					if name == "" {
						name, _, _ = strings.Cut(pkg, "_")
					}
					add(model.Startup{ID: "store|" + pkg + "!" + task, Name: name, Command: pkg + "!" + task, From: "store", Enabled: v == 2 || v == 4})
				}
				tk.close()
			}
			pk.close()
		}
		k.close()
	}
	for _, s := range consumers(p) {
		add(s)
	}
	return out, nil
}

// packageNames trả về tên hiển thị của các gói đã cài, theo mã họ gói viết thường.
func packageNames() map[string]string {
	out := map[string]string{}
	k, ok := openKey(syscall.HKEY_CURRENT_USER, packagesKey)
	if !ok {
		return out
	}
	defer k.close()
	for _, full := range k.keys() {
		// Tên đầy đủ: tên_phiênbản_kiếntrúc_tàinguyên_mãhãng. Mã họ gói: tên_mãhãng.
		part := strings.Split(full, "_")
		pk, ok := openKey(syscall.Handle(k), full)
		if !ok {
			continue
		}
		name := pk.text("DisplayName")
		pk.close()
		if strings.HasPrefix(name, "@{") {
			buf := make([]uint16, 256)
			if r, _, _ := procLoadString.Call(uintptr(unsafe.Pointer(wide(name))), uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)), 0); r != 0 {
				continue
			}
			name = syscall.UTF16ToString(buf)
		}
		if len(part) == 5 && name != "" {
			out[strings.ToLower(part[0]+"_"+part[4])] = name
		}
	}
	return out
}

// lnkTarget đọc đường dẫn đích trong file lối tắt, theo tài liệu MS-SHLLINK.
func lnkTarget(b []byte) string {
	le := binary.LittleEndian
	if len(b) < 76 || le.Uint32(b) != 76 {
		return ""
	}
	const hasList, hasInfo = 1, 2
	flags := le.Uint32(b[20:])
	at := 76
	if flags&hasList != 0 {
		if at+2 > len(b) {
			return ""
		}
		at += 2 + int(le.Uint16(b[at:]))
	}
	if flags&hasInfo == 0 || at+28 > len(b) {
		return ""
	}
	info := b[at:]
	if n := le.Uint32(info); uint64(n) < uint64(len(info)) {
		info = info[:n]
	}
	if len(info) < 28 || le.Uint32(info[8:])&1 == 0 { // không phải ổ trên máy này
		return ""
	}
	if le.Uint32(info[4:]) >= 0x24 && len(info) >= 36 { // có thêm bản Unicode
		if p := le.Uint32(info[28:]); p > 0 && uint64(p) < uint64(len(info)) {
			if s := textZ(info[p:]); s != "" {
				return s
			}
		}
	}
	p := le.Uint32(info[16:])
	if uint64(p) >= uint64(len(info)) {
		return ""
	}
	s := info[p:]
	for i, c := range s {
		if c == 0 {
			return ansi(s[:i])
		}
	}
	return ""
}

// ansi đổi chuỗi theo bảng mã của máy sang UTF-8.
func ansi(b []byte) string {
	if len(b) == 0 {
		return ""
	}
	buf := make([]uint16, len(b)+1)
	n, _, _ := procFromANSI.Call(0, 0, uintptr(unsafe.Pointer(&b[0])), uintptr(len(b)), uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)))
	return syscall.UTF16ToString(buf[:n])
}

var procFromANSI = kernel32.NewProc("MultiByteToWideChar")
