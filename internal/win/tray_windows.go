package win

import (
	"encoding/binary"
	"fmt"
	"os"
	"os/exec"
	"runtime"
	"slices"
	"sync"
	"sync/atomic"
	"syscall"
	"unsafe"

	"github.com/MoanKi-studycode/s-ware/internal/lang"
)

var (
	user32                 = dll("user32.dll")
	procRegisterClass      = user32.NewProc("RegisterClassExW")
	procCreateWindow       = user32.NewProc("CreateWindowExW")
	procDefWindowProc      = user32.NewProc("DefWindowProcW")
	procDestroyWindow      = user32.NewProc("DestroyWindow")
	procGetMessage         = user32.NewProc("GetMessageW")
	procDispatchMessage    = user32.NewProc("DispatchMessageW")
	procPostMessage        = user32.NewProc("PostMessageW")
	procPostQuitMessage    = user32.NewProc("PostQuitMessage")
	procFindWindow         = user32.NewProc("FindWindowW")
	procRegisterMessage    = user32.NewProc("RegisterWindowMessageW")
	procCreatePopupMenu    = user32.NewProc("CreatePopupMenu")
	procAppendMenu         = user32.NewProc("AppendMenuW")
	procTrackPopupMenu     = user32.NewProc("TrackPopupMenu")
	procDestroyMenu        = user32.NewProc("DestroyMenu")
	procSetMenuDefaultItem = user32.NewProc("SetMenuDefaultItem")
	procGetCursorPos       = user32.NewProc("GetCursorPos")
	procSetForeground      = user32.NewProc("SetForegroundWindow")
	procMessageBox         = user32.NewProc("MessageBoxW")
	procCreateIcon         = user32.NewProc("CreateIconFromResourceEx")
	procGetSystemMetrics   = user32.NewProc("GetSystemMetrics")
	procSetDpiContext      = user32.NewProc("SetProcessDpiAwarenessContext")

	shell32          = dll("shell32.dll")
	procNotifyIcon   = shell32.NewProc("Shell_NotifyIconW")
	procShellExecute = shell32.NewProc("ShellExecuteW")
)

const (
	wmDestroy     = 0x0002
	wmCommand     = 0x0111
	wmLButtonUp   = 0x0202
	wmContextMenu = 0x007B
	wmShow        = 0x8001 // bản S-ware thứ hai gửi tới để gọi cửa sổ
	wmTray        = 0x8002

	wmGlance = 0x8004 // có số liệu mới
	wmTell   = 0x8005 // có thông báo cần hiện

	menuOpen  = 1
	menuQuit  = 2 // bộ cài của bản khác cũng gửi số này, đừng đổi
	menuGame  = 3
	menuIcon  = 100
	menuPanel = 200

	className = "SwareTray"
)

type wndClass struct {
	size, style                   uint32
	proc                          uintptr
	clsExtra, wndExtra            int32
	instance, icon, cursor, brush uintptr
	menuName, className           *uint16
	iconSmall                     uintptr
}

type point struct{ x, y int32 }

type message struct {
	hwnd           uintptr
	message        uint32
	wparam, lparam uintptr
	time           uint32
	pt             point
	private        uint32
}

// notifyIcon là NOTIFYICONDATAW.
type notifyIcon struct {
	size              uint32
	hwnd              uintptr
	id, flags, notify uint32
	icon              uintptr
	tip               [128]uint16
	state, stateMask  uint32
	info              [256]uint16
	version           uint32
	infoTitle         [64]uint16
	infoFlags         uint32
	guid              [16]byte
	balloonIcon       uintptr
}

func wide(s string) *uint16 {
	p, err := syscall.UTF16PtrFromString(s)
	if err != nil { // có ký tự NUL ở giữa
		p, _ = syscall.UTF16PtrFromString("?")
	}
	return p
}

// First giữ chỗ cho bản S-ware duy nhất trong phiên đăng nhập này. Trả về false nếu đã có bản khác.
func First() bool {
	r, _, e := procCreateMutex.Call(0, 0, uintptr(unsafe.Pointer(wide(`Local\S-ware`))))
	return r != 0 && e != syscall.ERROR_ALREADY_EXISTS // cố ý không đóng: giữ tới khi thoát
}

// ShowOther bảo bản đang chạy mở cửa sổ của nó.
func ShowOther() bool {
	h, _, _ := procFindWindow.Call(uintptr(unsafe.Pointer(wide(className))), 0)
	if h == 0 {
		return false
	}
	r, _, _ := procPostMessage.Call(h, wmShow, 0, 0)
	return r != 0
}

// Tray là biểu tượng cạnh đồng hồ.
type Tray struct {
	Icon  []byte // nội dung file .ico
	Open  func()
	Get   func(key string) string // lựa chọn đã lưu
	Set   func(key, value string)
	Watch func() (stop func()) // báo là có người đang xem số liệu
	Go    func(tab string)     // mở cửa sổ ở một tab

	Playing func() bool // chế độ chơi game đang bật
	Play    func(on bool)

	hwnd    atomic.Uintptr
	window  uintptr // như hwnd, chỉ dùng trên luồng của khay
	logo    uintptr
	drawn   uintptr // biểu tượng có con số, phải tự hủy
	shown   string  // những gì biểu tượng đang hiện, để không vẽ lại khi không đổi
	created uint32  // thông điệp Explorer gửi khi thanh tác vụ được tạo lại
	panel   panel

	mu   sync.Mutex
	last Glance
	news news
}

// news là một thông báo cạnh đồng hồ và tab sẽ mở khi bấm vào nó.
type news struct{ title, text, tab string }

// Tell hiện một thông báo cạnh đồng hồ. Gọi được từ mọi luồng.
func (t *Tray) Tell(title, text, tab string) {
	h := t.hwnd.Load()
	if h == 0 {
		return
	}
	t.mu.Lock()
	t.news = news{title, text, tab}
	t.mu.Unlock()
	procPostMessage.Call(h, wmTell, 0, 0)
}

func (t *Tray) latest() news {
	t.mu.Lock()
	defer t.mu.Unlock()
	return t.news
}

func (t *Tray) announce() {
	const modify, withInfo, ownIcon, respectQuiet = 1, 0x10, 4, 0x80
	n := t.latest()
	d := notifyIcon{hwnd: t.window, id: 1, flags: withInfo, infoFlags: ownIcon | respectQuiet, balloonIcon: t.logo}
	d.size = uint32(unsafe.Sizeof(d))
	copy(d.infoTitle[:len(d.infoTitle)-1], syscall.StringToUTF16(n.title))
	copy(d.info[:len(d.info)-1], syscall.StringToUTF16(n.text))
	procNotifyIcon.Call(modify, uintptr(unsafe.Pointer(&d)))
}

// Update nhận số liệu của nhịp mới. Gọi được từ mọi luồng.
func (t *Tray) Update(g Glance) {
	h := t.hwnd.Load()
	if h == 0 {
		return
	}
	t.mu.Lock()
	g.temp = t.last.temp
	t.last = g
	t.mu.Unlock()
	procPostMessage.Call(h, wmGlance, 0, 0)
}

func (t *Tray) glance() Glance {
	t.mu.Lock()
	defer t.mu.Unlock()
	return t.last
}

func (t *Tray) lines() []line {
	g := t.glance()
	return g.lines(chosen(t.Get(panelPref)))
}

// refresh vẽ lại khi có số mới. Chỉ hỏi nhiệt độ lúc bảng đang mở, vì hỏi liên tục có thể đánh thức card đồ họa rời
// của máy tính xách tay.
func (t *Tray) refresh() {
	if t.panel.hwnd != 0 {
		if slices.Contains(chosen(t.Get(panelPref)), "temp") {
			temp := gpuTemperature()
			t.mu.Lock()
			t.last.temp = temp
			t.mu.Unlock()
		}
		t.panel.refresh()
	}
	t.notify(1) // NIM_MODIFY
}

// where là chỗ biểu tượng đang nằm, hoặc con trỏ chuột nếu Windows không cho biết.
func (t *Tray) where() point {
	id := trayPlace{hwnd: t.window, id: 1}
	id.size = uint32(unsafe.Sizeof(id))
	var r rect
	if st, _, _ := procNotifyRect.Call(uintptr(unsafe.Pointer(&id)), uintptr(unsafe.Pointer(&r))); st == 0 {
		return point{(r.left + r.right) / 2, (r.top + r.bottom) / 2}
	}
	var p point
	procGetCursorPos.Call(uintptr(unsafe.Pointer(&p)))
	return p
}

// Run hiện biểu tượng và chờ tới khi người dùng chọn Thoát.
func (t *Tray) Run() error {
	runtime.LockOSThread() // cửa sổ Win32 gắn với luồng tạo ra nó
	defer runtime.UnlockOSThread()
	dpiAware()
	inst, _, _ := procGetModuleHandle.Call(0)
	wc := wndClass{proc: syscall.NewCallback(t.handle), instance: inst, className: wide(className)}
	wc.size = uint32(unsafe.Sizeof(wc))
	if r, _, e := procRegisterClass.Call(uintptr(unsafe.Pointer(&wc))); r == 0 {
		return fmt.Errorf("RegisterClassEx: %w", e)
	}
	r, _, _ := procRegisterMessage.Call(uintptr(unsafe.Pointer(wide("TaskbarCreated"))))
	t.created = uint32(r)
	t.logo = loadIcon(t.Icon)
	t.panel.tray = t
	t.panel.register(inst)
	h, _, e := procCreateWindow.Call(0, uintptr(unsafe.Pointer(wide(className))), uintptr(unsafe.Pointer(wide("S-ware"))),
		0, 0, 0, 0, 0, 0, 0, inst, 0)
	if h == 0 {
		return fmt.Errorf("CreateWindowEx: %w", e)
	}
	t.window = h
	t.hwnd.Store(h)
	t.show()

	var m message
	for {
		r, _, e := procGetMessage.Call(uintptr(unsafe.Pointer(&m)), 0, 0, 0)
		switch int32(r) {
		case 0:
			return nil
		case -1:
			return fmt.Errorf("GetMessage: %w", e)
		}
		procDispatchMessage.Call(uintptr(unsafe.Pointer(&m)))
	}
}

func (t *Tray) handle(hwnd, msg, wparam, lparam uintptr) uintptr {
	switch uint32(msg) {
	case wmShow:
		go t.Open()
		return 0
	case wmTray:
		switch uint32(lparam) {
		case wmLButtonUp:
			t.panel.toggle()
		case 0x0203: // bấm đúp
			go t.Open()
		case 0x0405: // NIN_BALLOONUSERCLICK
			go t.Go(t.latest().tab)
		case wmContextMenu, 0x0205: // WM_RBUTTONUP
			t.menu()
		}
		return 0
	case wmGlance:
		t.refresh()
		return 0
	case wmTell:
		t.announce()
		return 0
	case wmCommand:
		switch id := int(wparam & 0xffff); {
		case id == menuOpen:
			go t.Open()
		case id == menuGame:
			go t.Play(!t.Playing())
		case id == menuQuit:
			procDestroyWindow.Call(hwnd)
		case id >= menuPanel && id < menuPanel+len(panelChoices):
			t.Set(panelPref, toggled(t.Get(panelPref), panelChoices[id-menuPanel]))
			t.refresh()
		case id >= menuIcon && id < menuIcon+len(iconChoices):
			t.Set(iconPref, iconChoices[id-menuIcon])
			t.refresh()
		}
		return 0
	case wmDestroy:
		t.hwnd.Store(0)
		t.notify(2) // NIM_DELETE
		procPostQuitMessage.Call(0)
		return 0
	case orNever(t.created):
		t.show() // Explorer vừa khởi động lại nên biểu tượng cũ đã mất
		return 0
	}
	r, _, _ := procDefWindowProc.Call(hwnd, msg, wparam, lparam)
	return r
}

// orNever tránh trùng với thông điệp số 0 khi chưa đăng ký được TaskbarCreated.
func orNever(id uint32) uint32 {
	if id == 0 {
		return ^uint32(0)
	}
	return id
}

func (t *Tray) show() { t.shown = ""; t.notify(0) } // NIM_ADD

func (t *Tray) notify(op uintptr) {
	g := t.glance()
	tip, icon, old := g.tip(chosen(t.Get(panelPref))), t.logo, uintptr(0)
	what := t.Get(iconPref)
	if v, ok := map[string]float64{"cpu": g.CPU, "ram": g.Mem, "gpu": g.GPU}[what]; ok {
		dark := darkTaskbar()
		what = fmt.Sprintf("%s %.0f %v", what, v, dark)
		if what+tip == t.shown {
			return
		}
		if h := numberIcon(v, dark); h != 0 {
			icon, old, t.drawn = h, t.drawn, h
		}
	} else if tip == t.shown {
		return
	} else {
		what, old, t.drawn = "", t.drawn, 0
	}
	t.shown = what + tip
	d := notifyIcon{hwnd: t.window, id: 1, flags: 1 | 2 | 4, notify: wmTray, icon: icon}
	d.size = uint32(unsafe.Sizeof(d))
	copy(d.tip[:len(d.tip)-1], syscall.StringToUTF16(tip))
	procNotifyIcon.Call(op, uintptr(unsafe.Pointer(&d)))
	if old != 0 {
		procDestroyIcon.Call(old)
	}
}

func (t *Tray) menu() {
	const popup, checked, separator = 0x10, 0x8, 0x800
	words := lang.Now()
	m, _, _ := procCreatePopupMenu.Call()
	if m == 0 {
		return
	}
	defer procDestroyMenu.Call(m) // hủy luôn các menu con
	add := func(to, flags, id uintptr, text string) {
		procAppendMenu.Call(to, flags, id, uintptr(unsafe.Pointer(wide(text))))
	}
	add(m, 0, menuOpen, words.Open)
	game := uintptr(0)
	if t.Playing() {
		game = checked
	}
	add(m, game, menuGame, words.GameMode)
	icons, _, _ := procCreatePopupMenu.Call()
	now := max(slices.Index(iconChoices, t.Get(iconPref)), 0)
	for i, k := range iconChoices {
		add(icons, 0, uintptr(menuIcon+i), words.Metrics[k])
	}
	procCheckRadio.Call(icons, menuIcon, uintptr(menuIcon+len(iconChoices)-1), uintptr(menuIcon+now), 0)
	add(m, popup, icons, words.IconShows)
	shows, _, _ := procCreatePopupMenu.Call()
	on := chosen(t.Get(panelPref))
	for i, k := range panelChoices {
		flags := uintptr(0)
		if slices.Contains(on, k) {
			flags = checked
		}
		add(shows, flags, uintptr(menuPanel+i), words.Metrics[k])
	}
	add(m, popup, shows, words.PanelShows)
	procAppendMenu.Call(m, separator, 0, 0)
	add(m, 0, menuQuit, words.Quit)
	procSetMenuDefaultItem.Call(m, menuOpen, 0)
	var p point
	procGetCursorPos.Call(uintptr(unsafe.Pointer(&p)))
	procSetForeground.Call(t.window) // thiếu dòng này thì bấm ra ngoài menu không tự đóng
	procTrackPopupMenu.Call(m, 0x0002, uintptr(p.x), uintptr(p.y), 0, t.window, 0)
}

// loadIcon chọn hình có cỡ gần nhất với cỡ biểu tượng khay ở độ phóng màn hình hiện tại.
func loadIcon(ico []byte) uintptr { return loadIconSize(ico, 49) } // SM_CXSMICON

func loadIconSize(ico []byte, metric uintptr) uintptr {
	want, _, _ := procGetSystemMetrics.Call(metric)
	img := pickIcon(ico, int(want))
	if img == nil {
		return 0
	}
	h, _, _ := procCreateIcon.Call(uintptr(unsafe.Pointer(&img[0])), uintptr(len(img)), 1, 0x00030000, want, want, 0)
	return h
}

// pickIcon trả về hình nhỏ nhất không nhỏ hơn want, hoặc hình lớn nhất nếu không có.
func pickIcon(ico []byte, want int) []byte {
	if len(ico) < 6 {
		return nil
	}
	var best []byte
	bestSize := 0
	for i := range int(binary.LittleEndian.Uint16(ico[4:])) {
		at := 6 + 16*i
		if at+16 > len(ico) {
			return best
		}
		size := int(ico[at])
		if size == 0 {
			size = 256
		}
		n, off := uint64(binary.LittleEndian.Uint32(ico[at+8:])), uint64(binary.LittleEndian.Uint32(ico[at+12:]))
		if n == 0 || off+n > uint64(len(ico)) {
			continue
		}
		if best == nil || (bestSize < want && size > bestSize) || (size >= want && size < bestSize) {
			best, bestSize = ico[off:off+n], size
		}
	}
	return best
}

// Confirm hỏi bằng hộp thoại của Windows. Nút Không được chọn sẵn, để bấm Enter theo thói quen
// không gây hại.
func Confirm(title, text string) bool {
	const yesNo, warning, second, foreground, topmost, yes = 0x4, 0x30, 0x100, 0x10000, 0x40000, 6
	return box(title, text, yesNo|warning|second|foreground|topmost) == yes
}

// Alert báo lỗi khi chưa có giao diện để hiển thị.
func Alert(text string) { box("S-ware", text, 0x10|0x10000) }

// Ask hỏi trước một việc bình thường, nên không dùng dấu cảnh báo như Confirm.
func Ask(title, text string) bool {
	const yesNo, question, foreground, topmost, yes = 0x4, 0x20, 0x10000, 0x40000, 6
	return box(title, text, yesNo|question|foreground|topmost) == yes
}

// Notify báo một việc đã xong.
func Notify(text string) { box("S-ware", text, 0x40|0x10000) }

func box(title, text string, flags uintptr) int {
	r, _, _ := procMessageBox.Call(0, uintptr(unsafe.Pointer(wide(text))), uintptr(unsafe.Pointer(wide(title))), flags)
	return int(r)
}

// OpenWindow mở giao diện thành một cửa sổ riêng bằng Edge, hoặc trong trình duyệt mặc định
// nếu máy không có Edge.
func OpenWindow(url string) error { return openWindow(url, "1180,820") }

// OpenSetup mở cửa sổ của bộ cài.
func OpenSetup(url string) error { return openWindow(url, "640,620") }

func openWindow(url, size string) error {
	if edge := edgePath(); edge != "" {
		cmd := exec.Command(edge, "--app="+url, "--window-size="+size)
		if cmd.Start() == nil {
			go cmd.Wait()
			return nil
		}
	}
	const showNormal = 1
	r, _, e := procShellExecute.Call(0, uintptr(unsafe.Pointer(wide("open"))), uintptr(unsafe.Pointer(wide(url))), 0, 0, showNormal)
	if r <= 32 {
		return fmt.Errorf("%s\n%w", lang.Now().NoBrowser, e)
	}
	return nil
}

// edgePath đọc từ HKLM vì chỉ quản trị viên sửa được khóa này.
func edgePath() string {
	var k syscall.Handle
	if syscall.RegOpenKeyEx(syscall.HKEY_LOCAL_MACHINE, wide(`SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\msedge.exe`),
		0, syscall.KEY_READ, &k) != nil {
		return ""
	}
	defer syscall.RegCloseKey(k)
	buf := make([]uint16, 512)
	var kind uint32
	n := uint32(2 * len(buf))
	if syscall.RegQueryValueEx(k, nil, nil, &kind, (*byte)(unsafe.Pointer(&buf[0])), &n) != nil || kind != syscall.REG_SZ {
		return ""
	}
	path := syscall.UTF16ToString(buf[:n/2])
	if st, err := os.Stat(path); err != nil || st.IsDir() {
		return ""
	}
	return path
}
