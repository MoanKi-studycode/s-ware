package win

import (
	"fmt"
	"runtime"
	"slices"
	"strings"
	"syscall"
	"unsafe"

	"github.com/MoanKi-studycode/s-ware/internal/lang"
)

// Phần xem nhanh ở khay hệ thống: chữ khi rê chuột, con số ngay trên biểu tượng, và bảng nhỏ khi bấm vào. Tất cả vẽ
// bằng Win32 chứ không mở trang web, để hiện ra tức thì và không tốn thêm RAM.

var (
	procCreateFont   = gdi32.NewProc("CreateFontW")
	procTextColor    = gdi32.NewProc("SetTextColor")
	procBkMode       = gdi32.NewProc("SetBkMode")
	procSolidBrush   = gdi32.NewProc("CreateSolidBrush")
	procCompatBitmap = gdi32.NewProc("CreateCompatibleBitmap")
	procCreateBitmap = gdi32.NewProc("CreateBitmap")
	procBitBlt       = gdi32.NewProc("BitBlt")
	procDrawText     = user32.NewProc("DrawTextW")
	procFillRect     = user32.NewProc("FillRect")
	procBeginPaint   = user32.NewProc("BeginPaint")
	procEndPaint     = user32.NewProc("EndPaint")
	procInvalidate   = user32.NewProc("InvalidateRect")
	procIconIndirect = user32.NewProc("CreateIconIndirect")
	procCheckRadio   = user32.NewProc("CheckMenuRadioItem")
	procMonitorAt    = user32.NewProc("MonitorFromPoint")
	procTrackMouse   = user32.NewProc("TrackMouseEvent")
	procNotifyRect   = shell32.NewProc("Shell_NotifyIconGetRect")
)

// Glance là số liệu của một nhịp. Program đã được làm sạch, chỉ còn là chữ để vẽ.
type Glance struct {
	CPU, Mem, GPU, Disk float64 // phần trăm
	MemUsed, MemTotal   uint64
	Recv, Sent          float64 // byte mỗi giây
	Top                 []Program
	temp                float64
}

type Program struct {
	Name string
	CPU  float64
}

var (
	iconChoices  = []string{"logo", "cpu", "ram", "gpu"}
	panelChoices = []string{"cpu", "ram", "gpu", "temp", "disk", "net", "top"}
)

const (
	iconPref  = "tray.icon"
	panelPref = "tray.show"
	nothing   = "none"
)

// chosen là các mục đang được chọn cho bảng xem nhanh. Chưa chọn lần nào thì hiện hết.
func chosen(pref string) []string {
	if pref == "" {
		return panelChoices
	}
	return slices.DeleteFunc(slices.Clone(panelChoices), func(k string) bool { return !slices.Contains(strings.Fields(pref), k) })
}

// toggled bật hoặc tắt một mục và trả về giá trị để lưu.
func toggled(pref, key string) string {
	now := chosen(pref)
	if i := slices.Index(now, key); i >= 0 {
		now = slices.Delete(slices.Clone(now), i, i+1)
	} else {
		now = append(slices.Clone(now), key)
	}
	if len(now) == 0 {
		return nothing
	}
	return strings.Join(now, " ")
}

func percentText(v float64) string {
	if v > 0 && v < 9.95 {
		return strings.Replace(fmt.Sprintf("%.1f%%", v), ".", lang.Now().Decimal, 1)
	}
	return fmt.Sprintf("%.0f%%", v)
}

func sizeText(v uint64) string {
	return strings.Replace(fmt.Sprintf("%.1f GB", float64(v)/(1<<30)), ".", lang.Now().Decimal, 1)
}

func bitText(v float64) string {
	switch v *= 8; {
	case v >= 1e7:
		return fmt.Sprintf("%.0f Mbps", v/1e6)
	case v >= 1e6:
		return strings.Replace(fmt.Sprintf("%.1f Mbps", v/1e6), ".", lang.Now().Decimal, 1)
	}
	return fmt.Sprintf("%.0f Kbps", v/1e3)
}

// line là một dòng trong bảng. part nhỏ hơn 0 thì không có thanh.
type line struct {
	name, value string
	part        float64
	head        bool
}

func (g *Glance) lines(show []string) []line {
	words := lang.Now()
	var out []line
	for _, k := range show {
		name := words.Metrics[k]
		switch k {
		case "cpu":
			out = append(out, line{name, percentText(g.CPU), g.CPU, false})
		case "ram":
			out = append(out, line{name, fmt.Sprintf("%s / %s   %s", sizeText(g.MemUsed), sizeText(g.MemTotal), percentText(g.Mem)), g.Mem, false})
		case "gpu":
			out = append(out, line{name, percentText(g.GPU), g.GPU, false})
		case "temp":
			if g.temp > 0 { // nhiều máy không cho biết, khi đó bỏ dòng này thay vì hiện số 0
				out = append(out, line{name, fmt.Sprintf("%.0f °C", g.temp), -1, false})
			}
		case "disk":
			out = append(out, line{name, percentText(g.Disk), g.Disk, false})
		case "net":
			out = append(out, line{name, "↓ " + bitText(g.Recv) + "   ↑ " + bitText(g.Sent), -1, false})
		case "top":
			if len(g.Top) > 0 {
				out = append(out, line{words.Heaviest, "", -1, true})
			}
			for _, p := range g.Top {
				out = append(out, line{p.Name, percentText(p.CPU), -1, false})
			}
		}
	}
	return out
}

// tip là chữ hiện khi rê chuột lên biểu tượng. Windows chỉ cho 127 ký tự.
func (g *Glance) tip(show []string) string {
	words := lang.Now()
	var parts []string
	for _, k := range show {
		switch k {
		case "cpu":
			parts = append(parts, "CPU "+percentText(g.CPU))
		case "ram":
			parts = append(parts, "RAM "+percentText(g.Mem))
		case "gpu":
			parts = append(parts, "GPU "+percentText(g.GPU))
		case "disk":
			parts = append(parts, words.Metrics[k]+" "+percentText(g.Disk))
		case "net":
			parts = append(parts, words.Metrics[k]+" ↓ "+bitText(g.Recv)+" ↑ "+bitText(g.Sent))
		}
	}
	return strings.Join(append([]string{"S-ware"}, parts...), "\n")
}

// ---- Con số trên biểu tượng ----

type iconInfo struct { // ICONINFO
	icon        int32
	x, y        uint32
	mask, color uintptr
}

type mouseTrack struct { // TRACKMOUSEEVENT
	size, flags uint32
	hwnd        uintptr
	time        uint32
}

type trayPlace struct { // NOTIFYICONIDENTIFIER
	size uint32
	hwnd uintptr
	id   uint32
	guid [16]byte
}

// darkTaskbar cho biết thanh tác vụ đang nền tối. Lựa chọn này tách riêng với nền của ứng dụng.
func darkTaskbar() bool {
	k, ok := openKey(syscall.HKEY_CURRENT_USER, `SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize`)
	if !ok {
		return true
	}
	defer k.close()
	return k.number("SystemUsesLightTheme") == 0
}

// numberIcon vẽ con số vừa khít biểu tượng khay.
func numberIcon(v float64, dark bool) uintptr {
	const smallIcon, weight, noQuality = 49, 700, 4
	n, _, _ := procGetSystemMetrics.Call(smallIcon)
	size := int32(n)
	text := fmt.Sprintf("%.0f", min(max(v, 0), 100))
	height := map[int]int32{1: 100, 2: 88, 3: 62}[len(text)] * size / 100
	dc, _, _ := procCreateDC.Call(0)
	if dc == 0 || size <= 0 {
		return 0
	}
	defer procDeleteDC.Call(dc)
	head := bitmapInfo{size: 40, width: size, height: -size, planes: 1, bits: 32}
	var pixels unsafe.Pointer
	color, _, _ := procCreateDIB.Call(dc, uintptr(unsafe.Pointer(&head)), 0, uintptr(unsafe.Pointer(&pixels)), 0, 0)
	if color == 0 {
		return 0
	}
	defer procDeleteObject.Call(color)
	font, _, _ := procCreateFont.Call(uintptr(-height), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, noQuality, 0, uintptr(unsafe.Pointer(wide("Segoe UI"))))
	defer procDeleteObject.Call(font)
	oldBitmap, _, _ := procSelectObject.Call(dc, color)
	oldFont, _, _ := procSelectObject.Call(dc, font)
	procTextColor.Call(dc, 0xffffff)
	procBkMode.Call(dc, 1)
	r := rect{0, 0, size, size}
	const center, middle, single, noClip = 0x1, 0x4, 0x20, 0x100
	procDrawText.Call(dc, uintptr(unsafe.Pointer(wide(text))), ^uintptr(0), uintptr(unsafe.Pointer(&r)), center|middle|single|noClip)
	procGdiFlush.Call()
	procSelectObject.Call(dc, oldFont)
	procSelectObject.Call(dc, oldBitmap)
	// GDI không ghi độ trong suốt, nên lấy độ sáng của nét chữ làm độ đậm rồi tô lại bằng màu cần dùng.
	ink := uint32(0x000000)
	if dark {
		ink = 0xffffff
	}
	dots := unsafe.Slice((*uint32)(pixels), size*size)
	for i, p := range dots {
		dots[i] = max(p&0xff, p>>8&0xff, p>>16&0xff)<<24 | ink
	}
	mask, _, _ := procCreateBitmap.Call(uintptr(size), uintptr(size), 1, 1, 0)
	defer procDeleteObject.Call(mask)
	info := iconInfo{icon: 1, mask: mask, color: color}
	h, _, _ := procIconIndirect.Call(uintptr(unsafe.Pointer(&info)))
	return h
}

// ---- Bảng nhỏ ----

const (
	wmPaint      = 0x000F
	wmKeyDown    = 0x0100
	wmMouseMove  = 0x0200
	wmMouseLeave = 0x02A3
	wmDeactivate = 0x0006
	panelClass   = "SwarePanel"
)

// panel là cửa sổ nhỏ cạnh đồng hồ. Dùng chung luồng với khay hệ thống.
type panel struct {
	tray  *Tray
	hwnd  uintptr
	stop  func() // thôi lấy mẫu nhanh
	hover bool
	dpi   int32
	shut  uint32 // lúc vừa đóng, để bấm lần nữa vào biểu tượng là đóng chứ không phải mở lại
}

type palette struct{ back, ink, muted, track, fill, hover uint32 }

// Màu viết theo thứ tự xanh lam, xanh lá, đỏ của GDI.
var (
	lightPanel = palette{0xfbf9f9, 0x1b1b1b, 0x5d5d5d, 0xe2dedc, 0x756b0b, 0xeeeae8}
	darkPanel  = palette{0x2b2826, 0xf5f5f5, 0xb8b4b2, 0x45403d, 0xd3c85c, 0x3a3633}
)

func (p *panel) px(v int32) int32 { return v * p.dpi / 96 }

func (p *panel) register(inst uintptr) {
	const shadow = 0x20000
	wc := wndClass{style: shadow, proc: syscall.NewCallback(p.handle), instance: inst, className: wide(panelClass)}
	wc.cursor, _, _ = procLoadCursor.Call(0, 32512)
	wc.size = uint32(unsafe.Sizeof(wc))
	procRegisterClass.Call(uintptr(unsafe.Pointer(&wc)))
}

// Kích thước tính ở độ phóng 100%.
const panelWidth, panelPad, rowHeight, barRow, footHeight = 320, 16, 26, 34, 44

func (p *panel) height(list []line) int32 {
	h := int32(panelPad + footHeight)
	for _, l := range list {
		h += rowOf(l)
	}
	return h
}

func rowOf(l line) int32 {
	if l.part >= 0 {
		return barRow
	}
	return rowHeight
}

func (p *panel) toggle() {
	const popup, toolWindow, topmost, showNormal, roundCorners, round = 0x80000000, 0x80, 0x8, 1, 33, 2
	if p.hwnd != 0 {
		procDestroyWindow.Call(p.hwnd)
		return
	}
	if now, _, _ := procGetTickCount.Call(); uint32(now)-p.shut < 300 {
		return
	}
	at := p.tray.where()
	area := monitorArea(at)
	inst, _, _ := procGetModuleHandle.Call(0)
	h, _, _ := procCreateWindow.Call(toolWindow|topmost, uintptr(unsafe.Pointer(wide(panelClass))), uintptr(unsafe.Pointer(wide("S-ware"))), popup,
		uintptr(area.left), uintptr(area.top), 10, 10, p.tray.window, 0, inst, 0)
	if h == 0 {
		return
	}
	p.hwnd = h
	dpi, _, _ := procGetDpiForWindow.Call(h)
	p.dpi = int32(max(dpi, 96))
	kind := int32(round)
	procDwmSet.Call(h, roundCorners, uintptr(unsafe.Pointer(&kind)), 4)
	if p.tray.Watch != nil {
		p.stop = p.tray.Watch()
	}
	p.fit()
	procShowWindow.Call(h, showNormal)
	procSetForeground.Call(h)
}

// fit đặt bảng sát góc có thanh tác vụ, nằm trọn trong màn hình.
func (p *panel) fit() {
	const topmost, noActivate = ^uintptr(0), 0x10
	at := p.tray.where()
	area := monitorArea(at)
	w, h, gap := p.px(panelWidth), p.px(p.height(p.tray.lines())), p.px(12)
	x := min(max(at.x-w/2, area.left+gap), area.right-w-gap)
	y := area.bottom - h - gap
	if at.y < (area.top+area.bottom)/2 {
		y = area.top + gap
	}
	procSetWindowPos.Call(p.hwnd, topmost, uintptr(x), uintptr(y), uintptr(w), uintptr(h), noActivate)
}

func (p *panel) refresh() {
	if p.hwnd != 0 {
		p.fit() // số dòng có thể đổi
		procInvalidate.Call(p.hwnd, 0, 0)
	}
}

func (p *panel) handle(hwnd, msg, wparam, lparam uintptr) uintptr {
	open := func() {
		procDestroyWindow.Call(hwnd)
		go p.tray.Open()
	}
	switch uint32(msg) {
	case wmPaint:
		p.paint(hwnd)
		return 0
	case wmEraseBkgnd:
		return 1
	case wmDeactivate:
		if wparam&0xffff == 0 {
			procDestroyWindow.Call(hwnd)
		}
		return 0
	case wmKeyDown:
		switch wparam {
		case 0x1B: // Esc
			procDestroyWindow.Call(hwnd)
		case 0x0D, 0x20: // Enter, dấu cách
			open()
		}
		return 0
	case wmMouseMove:
		if over := p.onButton(lparam); over != p.hover {
			p.hover = over
			procInvalidate.Call(hwnd, 0, 0)
			track := mouseTrack{size: 24, flags: 2, hwnd: hwnd}
			procTrackMouse.Call(uintptr(unsafe.Pointer(&track)))
		}
		return 0
	case wmMouseLeave:
		p.hover = false
		procInvalidate.Call(hwnd, 0, 0)
		return 0
	case wmLButtonUp:
		if p.onButton(lparam) {
			open()
		}
		return 0
	case 0x0205: // WM_RBUTTONUP
		p.tray.menu()
		return 0
	case wmDestroy:
		if p.stop != nil {
			p.stop()
		}
		now, _, _ := procGetTickCount.Call()
		p.hwnd, p.stop, p.hover, p.shut = 0, nil, false, uint32(now)
		return 0
	}
	r, _, _ := procDefWindowProc.Call(hwnd, msg, wparam, lparam)
	return r
}

func (p *panel) onButton(lparam uintptr) bool {
	var r rect
	procGetClientRect.Call(p.hwnd, uintptr(unsafe.Pointer(&r)))
	x, y := int32(int16(lparam)), int32(int16(lparam>>16))
	return x >= 0 && x < r.right && y >= r.bottom-p.px(footHeight) && y < r.bottom
}

func (p *panel) paint(hwnd uintptr) {
	var ps [72]byte // PAINTSTRUCT
	screen, _, _ := procBeginPaint.Call(hwnd, uintptr(unsafe.Pointer(&ps[0])))
	defer procEndPaint.Call(hwnd, uintptr(unsafe.Pointer(&ps[0])))
	var all rect
	procGetClientRect.Call(hwnd, uintptr(unsafe.Pointer(&all)))
	dc, _, _ := procCreateDC.Call(screen)
	image, _, _ := procCompatBitmap.Call(screen, uintptr(all.right), uintptr(all.bottom))
	oldImage, _, _ := procSelectObject.Call(dc, image)
	defer func() {
		const copyPixels = 0x00CC0020
		procBitBlt.Call(screen, 0, 0, uintptr(all.right), uintptr(all.bottom), dc, 0, 0, copyPixels)
		procSelectObject.Call(dc, oldImage)
		procDeleteObject.Call(image)
		procDeleteDC.Call(dc)
	}()
	look := lightPanel
	if darkTaskbar() {
		look = darkPanel
	}
	box := func(r rect, color uint32) {
		b, _, _ := procSolidBrush.Call(uintptr(color))
		procFillRect.Call(dc, uintptr(unsafe.Pointer(&r)), b)
		procDeleteObject.Call(b)
	}
	font := func(weight uintptr) uintptr {
		const clearType = 5
		f, _, _ := procCreateFont.Call(uintptr(-p.px(13)), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, clearType, 0, uintptr(unsafe.Pointer(wide("Segoe UI"))))
		return f
	}
	plain, strong := font(400), font(600)
	defer procDeleteObject.Call(plain)
	defer procDeleteObject.Call(strong)
	const right, middle, single, noPrefix, dots, center = 0x2, 0x4, 0x20, 0x800, 0x8000, 0x1
	write := func(text string, r rect, f uintptr, color uint32, how uintptr) {
		old, _, _ := procSelectObject.Call(dc, f)
		procTextColor.Call(dc, uintptr(color))
		s := syscall.StringToUTF16(strings.ReplaceAll(text, "\x00", " "))
		procDrawText.Call(dc, uintptr(unsafe.Pointer(&s[0])), ^uintptr(0), uintptr(unsafe.Pointer(&r)), how|middle|single|noPrefix|dots)
		procSelectObject.Call(dc, old)
	}
	procBkMode.Call(dc, 1)
	box(all, look.back)
	y, pad := p.px(panelPad/2+2), p.px(panelPad)
	for _, l := range p.tray.lines() {
		r := rect{pad, y, all.right - pad, y + p.px(rowHeight)}
		if l.head {
			write(l.name, r, plain, look.muted, 0)
		} else {
			name := r
			name.right = r.right - p.px(70)
			if l.part >= 0 || len(l.value) > 12 {
				name.right = r.left + p.px(90)
			}
			write(l.name, name, plain, look.ink, 0)
			value := r
			value.left = name.right + p.px(6)
			write(l.value, value, strong, look.ink, right)
		}
		if l.part >= 0 {
			track := rect{pad, y + p.px(rowHeight), all.right - pad, y + p.px(rowHeight+3)}
			box(track, look.track)
			track.right = track.left + int32(float64(track.right-track.left)*min(l.part, 100)/100)
			box(track, look.fill)
		}
		y += p.px(rowOf(l))
	}
	foot := rect{0, all.bottom - p.px(footHeight), all.right, all.bottom}
	if p.hover {
		box(foot, look.hover)
	}
	box(rect{0, foot.top, all.right, foot.top + 1}, look.track)
	write(lang.Now().Open, foot, strong, look.ink, center)
	runtime.KeepAlive(ps)
}

func monitorArea(at point) rect {
	const nearest = 2
	m, _, _ := procMonitorAt.Call(uintptr(uint32(at.x))|uintptr(uint32(at.y))<<32, nearest)
	return workArea(m)
}
