package win

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"runtime"
	"sync"
	"syscall"
	"time"
	"unsafe"

	"github.com/MoanKi-studycode/s-ware/assets"
)

// Cửa sổ của S-ware không có thanh tiêu đề. Trang web tự vẽ phần đầu và ba nút, còn Windows vẫn lo việc kéo, đổi cỡ,
// bóng đổ và ghép cửa sổ vào cạnh màn hình.

var (
	procDwmSet           = dwmapi.NewProc("DwmSetWindowAttribute")
	procGetTickCount     = kernel32.NewProc("GetTickCount")
	procDwmExtend        = dwmapi.NewProc("DwmExtendFrameIntoClientArea")
	procDwmDefWindowProc = dwmapi.NewProc("DwmDefWindowProc")
	procStockObject      = gdi32.NewProc("GetStockObject")
	procRectRgn          = gdi32.NewProc("CreateRectRgn")
	procCombineRgn       = gdi32.NewProc("CombineRgn")
	procSetWindowRgn     = user32.NewProc("SetWindowRgn")
	procClientToScreen   = user32.NewProc("ClientToScreen")
	procShowWindow       = user32.NewProc("ShowWindow")
	procIsIconic         = user32.NewProc("IsIconic")
	procIsZoomed         = user32.NewProc("IsZoomed")
	procSetWindowPos     = user32.NewProc("SetWindowPos")
	procSetTimer         = user32.NewProc("SetTimer")
	procGetClientRect    = user32.NewProc("GetClientRect")
	procGetWindowRect    = user32.NewProc("GetWindowRect")
	procGetDpiForWindow  = user32.NewProc("GetDpiForWindow")
	procDpiForSystem     = user32.NewProc("GetDpiForSystem")
	procMetricsForDpi    = user32.NewProc("GetSystemMetricsForDpi")
	procTranslateMessage = user32.NewProc("TranslateMessage")
	procLoadCursor       = user32.NewProc("LoadCursorW")
	procMonitorFromRect  = user32.NewProc("MonitorFromRect")
	procMonitorInfo      = user32.NewProc("GetMonitorInfoW")
)

const (
	wmSize          = 0x0005
	wmMove          = 0x0003
	wmSetFocus      = 0x0007
	wmClose         = 0x0010
	wmGetMinMaxInfo = 0x0024
	wmEraseBkgnd    = 0x0014
	wmNcCalcSize    = 0x0083
	wmNcHitTest     = 0x0084
	wmDpiChanged    = 0x02E0
	wmTimer         = 0x0113
	wmJobs          = 0x8003

	frameClass = "SwareWindow"
	grip       = 5 // bề dày vùng đổi cỡ ở cạnh trên, tính ở độ phóng 100%
)

// desk là luồng giữ mọi cửa sổ. Cửa sổ và WebView2 chỉ dùng được trên luồng đã tạo ra chúng.
type desk struct {
	hwnd uintptr
	jobs chan func()
	err  error
}

var theDesk = sync.OnceValue(func() *desk {
	d := &desk{jobs: make(chan func(), 32)}
	ready := make(chan struct{})
	go d.loop(ready)
	<-ready
	return d
})

// dpiAware phải chạy trước khi tạo cửa sổ đầu tiên, nếu không chữ sẽ bị nhòe.
var dpiAware = sync.OnceFunc(func() {
	if procSetDpiContext.Find() == nil {
		procSetDpiContext.Call(^uintptr(3)) // PER_MONITOR_AWARE_V2
	}
})

func (d *desk) loop(ready chan struct{}) {
	const messageOnly = ^uintptr(2) // HWND_MESSAGE
	dpiAware()
	defer apartmentThread()()
	inst, _, _ := procGetModuleHandle.Call(0)
	cursor, _, _ := procLoadCursor.Call(0, 32512)
	black, _, _ := procStockObject.Call(4) // GDI vẽ màu đen thành trong suốt trên nền Mica
	for name, proc := range map[string]uintptr{"SwareDesk": syscall.NewCallback(d.handle), frameClass: syscall.NewCallback(frameProc)} {
		wc := wndClass{proc: proc, instance: inst, cursor: cursor, brush: black, icon: loadIconSize(assets.Icon, 11), iconSmall: loadIcon(assets.Icon), className: wide(name)}
		wc.size = uint32(unsafe.Sizeof(wc))
		if r, _, e := procRegisterClass.Call(uintptr(unsafe.Pointer(&wc))); r == 0 {
			d.err = fmt.Errorf("RegisterClassEx: %w", e)
		}
	}
	h, _, e := procCreateWindow.Call(0, uintptr(unsafe.Pointer(wide("SwareDesk"))), 0, 0, 0, 0, 0, 0, messageOnly, 0, inst, 0)
	if h == 0 {
		d.err = fmt.Errorf("CreateWindowEx: %w", e)
	}
	d.hwnd = h
	close(ready)
	var m message
	for d.err == nil {
		if r, _, _ := procGetMessage.Call(uintptr(unsafe.Pointer(&m)), 0, 0, 0); int32(r) <= 0 {
			return
		}
		procTranslateMessage.Call(uintptr(unsafe.Pointer(&m)))
		procDispatchMessage.Call(uintptr(unsafe.Pointer(&m)))
	}
	runtime.KeepAlive(d)
}

func (d *desk) handle(hwnd, msg, wparam, lparam uintptr) uintptr {
	if uint32(msg) == wmJobs {
		for {
			select {
			case job := <-d.jobs:
				job()
			default:
				return 0
			}
		}
	}
	r, _, _ := procDefWindowProc.Call(hwnd, msg, wparam, lparam)
	return r
}

func (d *desk) do(job func()) {
	d.jobs <- job
	procPostMessage.Call(d.hwnd, wmJobs, 0, 0)
}

// Frame là một cửa sổ của S-ware. Đóng thì hủy hẳn, để lúc chạy nền không còn trình duyệt nào trong RAM.
type Frame struct {
	Dir           string // nơi WebView2 cất dữ liệu của nó
	Memory        string // file nhớ vị trí, trống thì không nhớ
	Width, Height int32
	Dark          bool

	hwnd  uintptr
	view  *view
	place placement
}

type placement struct {
	X, Y, W, H int32
	Max        bool
}

var frames = map[uintptr]*Frame{} // chỉ dùng trên luồng giao diện

// Open mở trang trong cửa sổ, hoặc đưa cửa sổ đang mở ra trước. url chỉ được gọi khi thật sự cần địa chỉ mới.
func (f *Frame) Open(url func() string) error {
	d := theDesk()
	if d.err != nil {
		return d.err
	}
	if _, err := webViewLibrary(); err != nil {
		return err
	}
	out := make(chan error, 1)
	d.do(func() {
		if f.hwnd != 0 {
			f.front()
			out <- nil
			return
		}
		f.create(url(), func(err error) {
			select {
			case out <- err:
			default:
			}
		})
	})
	select {
	case err := <-out:
		return err
	case <-time.After(20 * time.Second):
		return errNoWebView
	}
}

func (f *Frame) front() {
	const restore = 9
	if r, _, _ := procIsIconic.Call(f.hwnd); r != 0 {
		procShowWindow.Call(f.hwnd, restore)
	}
	procSetForeground.Call(f.hwnd)
}

func (f *Frame) create(url string, done func(error)) {
	const (
		overlapped, clipChildren = 0x00CF0000, 0x02000000
		showNormal, showMax      = 1, 3
		frameChanged             = 0x20 | 0x1 | 0x2 | 0x4
	)
	p := f.recall()
	inst, _, _ := procGetModuleHandle.Call(0)
	h, _, e := procCreateWindow.Call(0, uintptr(unsafe.Pointer(wide(frameClass))), uintptr(unsafe.Pointer(wide("S-ware"))), overlapped|clipChildren,
		uintptr(p.X), uintptr(p.Y), uintptr(p.W), uintptr(p.H), 0, 0, inst, 0)
	if h == 0 {
		done(fmt.Errorf("CreateWindowEx: %w", e))
		return
	}
	f.hwnd, frames[h] = h, f
	f.paint()
	procSetWindowPos.Call(h, 0, 0, 0, 0, 0, frameChanged) // để WM_NCCALCSIZE bỏ thanh tiêu đề ngay từ đầu
	show := uintptr(showNormal)
	if p.Max {
		show = showMax
	}
	procShowWindow.Call(h, show)
	procSetForeground.Call(h)
	openView(h, f.Dir, url, func(v *view, err error) {
		if err != nil || f.hwnd != h {
			v.close()
			if f.hwnd == h {
				procDestroyWindow.Call(h)
			}
			done(err)
			return
		}
		f.view = v
		f.fit()
		v.focus()
		procSetTimer.Call(h, tidyTimer, 30_000, 0)
		done(nil)
	})
}

// tidyTimer là đồng hồ nhắc trang web trả lại RAM. Windows tự hủy nó cùng cửa sổ.
const tidyTimer = 1

// paint chọn nền sáng hay tối và nền Mica cho cửa sổ.
func (f *Frame) paint() {
	const darkMode, backdrop, mica = 20, 38, 2
	on, kind := int32(0), int32(mica)
	if f.Dark {
		on = 1
	}
	all := [4]int32{-1, -1, -1, -1}
	procDwmSet.Call(f.hwnd, darkMode, uintptr(unsafe.Pointer(&on)), 4)
	procDwmSet.Call(f.hwnd, backdrop, uintptr(unsafe.Pointer(&kind)), 4)
	procDwmExtend.Call(f.hwnd, uintptr(unsafe.Pointer(&all)))
}

func (f *Frame) scale(v int32) int32 {
	dpi, _, _ := procGetDpiForWindow.Call(f.hwnd)
	return v * int32(max(dpi, 96)) / 96
}

func (f *Frame) zoomed() bool { r, _, _ := procIsZoomed.Call(f.hwnd); return r != 0 }

// fit đặt trang kín cửa sổ, chừa một vệt mỏng ở cạnh trên để còn chỗ nắm mà đổi cỡ.
func (f *Frame) fit() {
	var r rect
	procGetClientRect.Call(f.hwnd, uintptr(unsafe.Pointer(&r)))
	if !f.zoomed() {
		r.top += f.scale(grip)
	}
	f.view.place(r)
	f.cut(r)
}

// cut khoét phần trang nằm trên ba nút thu nhỏ, phóng to và đóng. Nhờ vậy chuột tới được nút thật của Windows, có đủ
// Snap Layouts và cách đọc màn hình, thay vì phải vẽ nút giả.
func (f *Frame) cut(page rect) {
	const child, diff = 5, 4
	at, ok := f.buttons()
	h, _, _ := procGetWindow.Call(f.hwnd, child)
	if !ok || h == 0 {
		return
	}
	all, _, _ := procRectRgn.Call(0, 0, uintptr(page.right-page.left), uintptr(page.bottom-page.top))
	hole, _, _ := procRectRgn.Call(uintptr(at.left-page.left), 0, uintptr(page.right-page.left), uintptr(at.bottom-page.top))
	procCombineRgn.Call(all, all, hole, diff)
	procDeleteObject.Call(hole)
	procSetWindowRgn.Call(h, all, 1) // từ đây all thuộc về Windows
}

// buttons là vùng ba nút, tính trong tọa độ của vùng vẽ.
func (f *Frame) buttons() (rect, bool) {
	const captionButtons = 5
	var b, w rect
	r, _, _ := procDwmAttr.Call(f.hwnd, captionButtons, uintptr(unsafe.Pointer(&b)), unsafe.Sizeof(b))
	if int32(r) < 0 || b.right <= b.left {
		return b, false
	}
	// Windows trả về theo góc cửa sổ, kể cả viền vô hình bên trái.
	var origin point
	procGetWindowRect.Call(f.hwnd, uintptr(unsafe.Pointer(&w)))
	procClientToScreen.Call(f.hwnd, uintptr(unsafe.Pointer(&origin)))
	dx, dy := origin.x-w.left, origin.y-w.top
	return rect{b.left - dx, b.top - dy, b.right - dx, b.bottom - dy}, true
}

// SetDark đổi nền của cửa sổ theo lựa chọn trên trang.
func (f *Frame) SetDark(on bool) {
	theDesk().do(func() {
		if f.Dark = on; f.hwnd != 0 {
			f.paint()
		}
	})
}

func frameProc(hwnd, msg, wparam, lparam uintptr) uintptr {
	f := frames[hwnd]
	if f == nil {
		r, _, _ := procDefWindowProc.Call(hwnd, msg, wparam, lparam)
		return r
	}
	// Windows xử lý trước các thông điệp của ba nút: rê chuột, nhấn, hiện Snap Layouts.
	var out uintptr
	if done, _, _ := procDwmDefWindowProc.Call(hwnd, msg, wparam, lparam, uintptr(unsafe.Pointer(&out))); done != 0 {
		return out
	}
	switch uint32(msg) {
	case wmNcCalcSize:
		if wparam == 0 {
			break
		}
		// Giữ viền hai bên và cạnh dưới của Windows (vô hình, dùng để đổi cỡ), chỉ bỏ phần thanh tiêu đề.
		r := *(**rect)(unsafe.Pointer(&lparam))
		top := r.top
		procDefWindowProc.Call(hwnd, msg, wparam, lparam)
		r.top = top
		if f.zoomed() { // cửa sổ phóng to thì lấn ra ngoài màn hình đúng bằng bề dày viền
			dpi, _, _ := procGetDpiForWindow.Call(hwnd)
			for _, metric := range []uintptr{33, 92} { // SM_CYSIZEFRAME, SM_CXPADDEDBORDER
				n, _, _ := procMetricsForDpi.Call(metric, dpi)
				r.top += int32(n)
			}
		}
		return 0
	case wmNcHitTest:
		const client, top = 1, 12
		r, _, _ := procDefWindowProc.Call(hwnd, msg, wparam, lparam)
		if r == client && !f.zoomed() {
			return top // trang che hết phần còn lại, nên chỉ vệt ở cạnh trên mới tới được đây
		}
		return r
	case wmSize:
		const minimized = 1
		f.view.show(wparam != minimized)
		if wparam != minimized {
			f.fit()
		}
		return 0
	case wmTimer:
		const minutes5 = 5 * 60_000 // lần đầu sớm hơn, để bỏ phần chỉ dùng lúc mở trang
		procSetTimer.Call(hwnd, tidyTimer, minutes5, 0)
		f.view.tidy()
		return 0
	case wmMove:
		f.view.moved()
	case wmSetFocus:
		f.view.focus()
		return 0
	case wmDpiChanged:
		const noOrder = 0x4 | 0x10
		r := *(**rect)(unsafe.Pointer(&lparam))
		procSetWindowPos.Call(hwnd, 0, uintptr(r.left), uintptr(r.top), uintptr(r.right-r.left), uintptr(r.bottom-r.top), noOrder)
		return 0
	case wmGetMinMaxInfo:
		m := *(**[5]point)(unsafe.Pointer(&lparam))
		m[3] = point{f.scale(520), f.scale(420)}
		return 0
	case wmClose:
		f.remember()
		f.view.close()
		f.view = nil
		procDestroyWindow.Call(hwnd)
		return 0
	case wmDestroy:
		f.view.close()
		f.view, f.hwnd = nil, 0
		delete(frames, hwnd)
		return 0
	}
	r, _, _ := procDefWindowProc.Call(hwnd, msg, wparam, lparam)
	return r
}

// recall lấy lại vị trí lần trước, hoặc đặt giữa màn hình chính. Màn hình đã rút ra thì vị trí cũ bị bỏ.
func (f *Frame) recall() placement {
	p := f.place
	if p.W == 0 && f.Memory != "" {
		if b, err := os.ReadFile(f.Memory); err == nil {
			json.Unmarshal(b, &p)
		}
	}
	const none, primary, minimum = 0, 1, 200
	if p.W >= minimum && p.H >= minimum {
		r := rect{p.X + 40, p.Y, p.X + p.W - 40, p.Y + 40}
		if m, _, _ := procMonitorFromRect.Call(uintptr(unsafe.Pointer(&r)), none); m != 0 {
			return p
		}
	}
	dpi, _, _ := procDpiForSystem.Call()
	p = placement{W: f.Width * int32(max(dpi, 96)) / 96, H: f.Height * int32(max(dpi, 96)) / 96}
	var at rect
	m, _, _ := procMonitorFromRect.Call(uintptr(unsafe.Pointer(&at)), primary)
	area := workArea(m)
	p.W, p.H = min(p.W, area.right-area.left), min(p.H, area.bottom-area.top)
	p.X, p.Y = area.left+(area.right-area.left-p.W)/2, area.top+(area.bottom-area.top-p.H)/2
	return p
}

// workArea là phần màn hình không bị thanh tác vụ che.
func workArea(monitor uintptr) rect {
	info := struct {
		size          uint32
		monitor, work rect
		flags         uint32
	}{size: 40}
	procMonitorInfo.Call(monitor, uintptr(unsafe.Pointer(&info)))
	return info.work
}

func (f *Frame) remember() {
	if r, _, _ := procIsIconic.Call(f.hwnd); r != 0 {
		return
	}
	if f.place.Max = f.zoomed(); !f.place.Max || f.place.W == 0 {
		var r rect
		procGetWindowRect.Call(f.hwnd, uintptr(unsafe.Pointer(&r)))
		f.place = placement{r.left, r.top, r.right - r.left, r.bottom - r.top, f.place.Max}
	}
	if f.Memory != "" {
		b, _ := json.Marshal(f.place)
		os.MkdirAll(filepath.Dir(f.Memory), 0o700)
		os.WriteFile(f.Memory, b, 0o600)
	}
}

// SystemDark cho biết Windows đang đặt ứng dụng nền tối.
func SystemDark() bool {
	k, ok := openKey(syscall.HKEY_CURRENT_USER, `SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize`)
	if !ok {
		return false
	}
	defer k.close()
	kind, _ := k.raw("AppsUseLightTheme")
	return kind == syscall.REG_DWORD && k.number("AppsUseLightTheme") == 0
}
