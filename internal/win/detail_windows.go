package win

import (
	"encoding/binary"
	"errors"
	"net/netip"
	"path/filepath"
	"runtime"
	"strings"
	"syscall"
	"unsafe"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

var (
	procNtQueryProcess = ntdll.NewProc("NtQueryInformationProcess")
	procGetPriority    = kernel32.NewProc("GetPriorityClass")
	procIsWow64        = kernel32.NewProc("IsWow64Process2")
	procParseName      = shell32.NewProc("SHParseDisplayName")
	procOpenFolder     = shell32.NewProc("SHOpenFolderAndSelectItems")
	procKnownFolder    = shell32.NewProc("SHGetKnownFolderPath")

	ole32          = dll("ole32.dll")
	procCoInit     = ole32.NewProc("CoInitializeEx")
	procCoUninit   = ole32.NewProc("CoUninitialize")
	procCoTaskFree = ole32.NewProc("CoTaskMemFree")
)

var priorities = map[uintptr]string{0x40: "idle", 0x4000: "below", 0x20: "normal", 0x8000: "above", 0x80: "high", 0x100: "realtime"}

// identity hỏi tài khoản, kiến trúc và quyền của tiến trình. Chỉ hỏi một lần lúc mới thấy tiến trình.
func (i *info) identity(pid uint32) {
	r, _, _ := procOpenProcess.Call(accessQuery, 0, uintptr(pid))
	if r == 0 {
		return
	}
	h := syscall.Handle(r)
	defer syscall.CloseHandle(h)
	var image, native uint16
	if procIsWow64.Find() == nil {
		if ok, _, _ := procIsWow64.Call(r, uintptr(unsafe.Pointer(&image)), uintptr(unsafe.Pointer(&native))); ok != 0 {
			if image == 0 {
				image = native
			}
			i.arch = map[uint16]string{0x14c: "x86", 0x8664: "x64", 0xAA64: "arm64", 0x1c4: "arm"}[image]
		}
	}
	var token syscall.Token
	if syscall.OpenProcessToken(h, syscall.TOKEN_QUERY, &token) != nil {
		return
	}
	defer token.Close()
	if u, err := token.GetTokenUser(); err == nil {
		i.sid, _ = u.User.Sid.String()
	}
	var elevated, n uint32
	const tokenElevation = 20
	if syscall.GetTokenInformation(token, tokenElevation, (*byte)(unsafe.Pointer(&elevated)), 4, &n) == nil {
		i.elevated = elevated != 0
	}
}

// Detail trả về phần chỉ cần khi người dùng mở xem một tiến trình.
func (m *Machine) Detail(id model.ID) (*model.Detail, error) {
	d := &model.Detail{Conns: connections(id.PID)}
	m.mu.Lock()
	i := m.known[id]
	m.mu.Unlock()
	if i == nil {
		return nil, model.ErrGone
	}
	d.File = m.files.get(i.nt)
	// Dòng lệnh nằm trong bộ nhớ của tiến trình đó. Không đọc bộ nhớ của phần lõi Windows,
	// nhất là lsass.exe.
	if i.locked {
		return d, nil
	}
	h, err := openProcess(id, accessQuery)
	if err != nil {
		if errors.Is(err, model.ErrGone) {
			return nil, err
		}
		return d, nil // không đủ quyền thì vẫn hiện những gì có
	}
	defer syscall.CloseHandle(h)
	p, _, _ := procGetPriority.Call(uintptr(h))
	d.Priority = priorities[p]
	d.CommandLine = clip(commandLine(h), 8<<10)
	return d, nil
}

func clip(s string, n int) string {
	if r := []rune(s); len(r) > n {
		return string(r[:n]) + "…"
	}
	return s
}

func commandLine(h syscall.Handle) string {
	const classCommandLine = 60
	buf := make([]byte, 70<<10)
	var n uint32
	st, _, _ := procNtQueryProcess.Call(uintptr(h), classCommandLine, uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)), uintptr(unsafe.Pointer(&n)))
	if uint32(st) != 0 || n < 16 {
		return ""
	}
	size, ptr := uint64(binary.LittleEndian.Uint16(buf)), binary.LittleEndian.Uint64(buf[8:])
	at := ptr - uint64(uintptr(unsafe.Pointer(&buf[0])))
	if at > uint64(len(buf)) || at+size > uint64(len(buf)) {
		return ""
	}
	return decode(buf[at : at+size])
}

var tcpStates = []string{"", "closed", "listen", "syn", "syn", "established", "closing", "closing", "closing", "closing", "closing", "closing", "closing"}

// connections liệt kê kết nối TCP rồi tới cổng UDP của một tiến trình.
func connections(pid uint32) []model.Conn {
	const tcpByProcess, udpByProcess = 5, 1
	return table(procUDPTable, udpByProcess, parseUDP, pid, table(procTCPTable, tcpByProcess, parseTCP, pid, []model.Conn{}))
}

func table(call *syscall.LazyProc, class uintptr, parse func([]byte, bool, uint32, []model.Conn) []model.Conn, pid uint32, out []model.Conn) []model.Conn {
	for _, v6 := range []bool{false, true} {
		family := uintptr(2)
		if v6 {
			family = 23
		}
		n := uint32(64 << 10)
		for range 4 {
			buf := make([]byte, n)
			r, _, _ := call.Call(uintptr(unsafe.Pointer(&buf[0])), uintptr(unsafe.Pointer(&n)), 0, family, class, 0)
			if r == 0 {
				out = parse(buf, v6, pid, out)
				break
			}
			if syscall.Errno(r) != syscall.ERROR_INSUFFICIENT_BUFFER {
				break
			}
			n += 16 << 10
		}
	}
	return out
}

// parseUDP đọc MIB_UDPTABLE_OWNER_PID, hoặc bản IPv6 của nó. UDP không có khái niệm kết nối nên Windows
// chỉ biết cổng đang mở, không biết đang nói chuyện với ai.
func parseUDP(b []byte, v6 bool, pid uint32, out []model.Conn) []model.Conn {
	if len(b) < 4 {
		return out
	}
	size, offPort := 12, 4
	if v6 {
		size, offPort = 28, 20
	}
	count := int(binary.LittleEndian.Uint32(b))
	for b = b[4:]; count > 0 && len(b) >= size; b, count = b[size:], count-1 {
		if binary.LittleEndian.Uint32(b[size-4:]) != pid {
			continue
		}
		ip := netip.AddrFrom4([4]byte(b))
		if v6 {
			ip = netip.AddrFrom16([16]byte(b))
		}
		out = append(out, model.Conn{Local: netip.AddrPortFrom(ip, binary.BigEndian.Uint16(b[offPort:])).String(), State: "udp"})
	}
	return out
}

// parseTCP đọc MIB_TCPTABLE_OWNER_PID, hoặc bản IPv6 của nó.
func parseTCP(b []byte, v6 bool, pid uint32, out []model.Conn) []model.Conn {
	if len(b) < 4 {
		return out
	}
	le := binary.LittleEndian
	port := func(b []byte) uint16 { return binary.BigEndian.Uint16(b) }
	count := int(le.Uint32(b))
	b = b[4:]
	for ; count > 0; count-- {
		var state, owner uint32
		var local, remote netip.AddrPort
		if v6 {
			if len(b) < 56 {
				break
			}
			local = netip.AddrPortFrom(netip.AddrFrom16([16]byte(b)), port(b[20:]))
			remote = netip.AddrPortFrom(netip.AddrFrom16([16]byte(b[24:])), port(b[44:]))
			state, owner = le.Uint32(b[48:]), le.Uint32(b[52:])
			b = b[56:]
		} else {
			if len(b) < 24 {
				break
			}
			local = netip.AddrPortFrom(netip.AddrFrom4([4]byte(b[4:])), port(b[8:]))
			remote = netip.AddrPortFrom(netip.AddrFrom4([4]byte(b[12:])), port(b[16:]))
			state, owner = le.Uint32(b), le.Uint32(b[20:])
			b = b[24:]
		}
		if owner != pid || state == 0 || int(state) >= len(tcpStates) {
			continue
		}
		c := model.Conn{Local: local.String(), State: tcpStates[state]}
		if c.State != "listen" {
			c.Remote = remote.String()
		}
		out = append(out, c)
	}
	return out
}

func (m *Machine) Icon(path string) ([]byte, error) {
	if onNetwork(drivesNow().nt(path)) || strings.HasPrefix(path, `\\`) {
		return nil, model.ErrDenied
	}
	return icon(path)
}

// Reveal mở thư mục chứa file trong File Explorer và chọn sẵn file đó.
func (m *Machine) Reveal(path string) error {
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	procCoInit.Call(0, 2)
	defer procCoUninit.Call()
	parse := func(path string) (item uintptr) {
		procParseName.Call(uintptr(unsafe.Pointer(wide(path))), 0, uintptr(unsafe.Pointer(&item)), 0, 0)
		return item
	}
	item := parse(path)
	if item == 0 { // file đã bị xóa hoặc tên có ký tự lạ: vẫn mở được thư mục
		item = parse(filepath.Dir(path))
	}
	if item == 0 {
		return model.ErrGone
	}
	defer procCoTaskFree.Call(item)
	if r, _, _ := procOpenFolder.Call(item, 0, 0, 0); r != 0 {
		return model.ErrDenied
	}
	return nil
}

// accounts đổi mã tài khoản thành tên. Tài khoản của công ty có thể phải hỏi qua mạng nên chạy ở luồng nền.
func (m *Machine) accounts() {
	for sid := range m.sids {
		name := sid
		if s, err := syscall.StringToSid(sid); err == nil {
			if account, _, _, err := s.LookupAccount(""); err == nil && account != "" {
				name = account
			}
		}
		m.mu.Lock()
		m.names[sid] = name
		m.mu.Unlock()
	}
}

// userName gọi khi đang giữ m.mu.
func (m *Machine) userName(sid string) string {
	if sid == "" {
		return ""
	}
	name, ok := m.names[sid]
	if !ok {
		select {
		case m.sids <- sid:
			m.names[sid] = ""
		default:
		}
	}
	return name
}

// drivesNow đọc danh sách ổ mới, để dùng ngoài luồng lấy mẫu.
func drivesNow() *drives {
	d := &drives{}
	d.load()
	return d
}

// nt đổi đường dẫn thường thành đường dẫn thiết bị. Phần nằm trong thư mục Windows đổi theo
// windowsNT, vì chữ cái ổ đĩa có thể bị gán lại.
func (d *drives) nt(path string) string {
	win := winDir()
	if len(sysDir) > len(win) && len(path) > len(win) && strings.EqualFold(path[:len(win)], win) && path[len(win)] == '\\' && windowsNT != "" {
		return windowsNT + path[len(win):]
	}
	if len(path) > 2 && path[1] == ':' && path[2] == '\\' {
		if device := d.root[strings.ToUpper(path[:2])]; device != "" {
			return device + path[2:]
		}
		return ""
	}
	if rest, ok := strings.CutPrefix(path, `\\`); ok && !strings.HasPrefix(rest, `?\`) && !strings.HasPrefix(rest, `.\`) {
		return `\Device\Mup\` + rest
	}
	return ""
}
