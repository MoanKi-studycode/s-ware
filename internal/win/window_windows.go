package win

import (
	"bytes"
	"errors"
	"image"
	"image/png"
	"runtime"
	"syscall"
	"unsafe"
)

var (
	procEnumWindows   = user32.NewProc("EnumWindows")
	procIsVisible     = user32.NewProc("IsWindowVisible")
	procGetWindow     = user32.NewProc("GetWindow")
	procGetStyle      = user32.NewProc("GetWindowLongPtrW")
	procGetText       = user32.NewProc("GetWindowTextW")
	procGetClass      = user32.NewProc("GetClassNameW")
	procFindChild     = user32.NewProc("FindWindowExW")
	procWindowProcess = user32.NewProc("GetWindowThreadProcessId")
	procIsHung        = user32.NewProc("IsHungAppWindow")
	procExtractIcons  = user32.NewProc("PrivateExtractIconsW")
	procDrawIcon      = user32.NewProc("DrawIconEx")
	procDestroyIcon   = user32.NewProc("DestroyIcon")

	dwmapi      = dll("dwmapi.dll")
	procDwmAttr = dwmapi.NewProc("DwmGetWindowAttribute")

	gdi32            = dll("gdi32.dll")
	procCreateDC     = gdi32.NewProc("CreateCompatibleDC")
	procDeleteDC     = gdi32.NewProc("DeleteDC")
	procCreateDIB    = gdi32.NewProc("CreateDIBSection")
	procSelectObject = gdi32.NewProc("SelectObject")
	procDeleteObject = gdi32.NewProc("DeleteObject")
	procGdiFlush     = gdi32.NewProc("GdiFlush")
)

type window struct {
	title string
	hung  bool
}

// Windows gọi ngược lại hàm này cho từng cửa sổ. Chỉ tạo một lần vì Go không giải phóng được
// các hàm loại này, và chỉ dùng trong luồng lấy mẫu.
var (
	foundWindows []uintptr
	onWindow     = syscall.NewCallback(func(h, _ uintptr) uintptr {
		foundWindows = append(foundWindows, h)
		return 1
	})
)

// windows trả về cửa sổ chính của từng tiến trình, theo cách Alt+Tab chọn cửa sổ để hiện.
func windows(out map[uint32]window) {
	clear(out)
	foundWindows = foundWindows[:0]
	procEnumWindows.Call(onWindow, 0)
	buf := make([]uint16, 256)
	for _, h := range foundWindows {
		const owner, exStyle, toolWindow, cloaked = 4, ^uintptr(19), 0x80, 14
		if v, _, _ := procIsVisible.Call(h); v == 0 {
			continue
		}
		if o, _, _ := procGetWindow.Call(h, owner); o != 0 {
			continue
		}
		if s, _, _ := procGetStyle.Call(h, exStyle); s&toolWindow != 0 {
			continue
		}
		var hidden uint32 // cửa sổ ở màn hình nền ảo khác, hoặc ứng dụng Store đang ngủ
		procDwmAttr.Call(h, cloaked, uintptr(unsafe.Pointer(&hidden)), 4)
		if hidden != 0 {
			continue
		}
		// Tiêu đề lấy từ nhân, không phải hỏi chương trình kia, nên chương trình bị treo cũng không làm S-ware chờ.
		n, _, _ := procGetText.Call(h, uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)))
		if n == 0 {
			continue
		}
		title := syscall.UTF16ToString(buf[:n])
		n, _, _ = procGetClass.Call(h, uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)))
		class := syscall.UTF16ToString(buf[:n])
		if class == "Progman" { // màn hình nền
			continue
		}
		at := h
		if class == "ApplicationFrameWindow" { // khung chung của ứng dụng Store, chương trình thật nằm bên trong
			if c, _, _ := procFindChild.Call(h, 0, uintptr(unsafe.Pointer(wide("Windows.UI.Core.CoreWindow"))), 0); c != 0 {
				at = c
			}
		}
		var pid uint32
		procWindowProcess.Call(at, uintptr(unsafe.Pointer(&pid)))
		if _, seen := out[pid]; pid == 0 || seen {
			continue // cửa sổ đứng trước là cửa sổ dùng gần nhất
		}
		hung, _, _ := procIsHung.Call(h)
		out[pid] = window{title, hung != 0}
	}
}

type bitmapInfo struct {
	size                   uint32
	width, height          int32
	planes, bits           uint16
	compression, imageSize uint32
	xppm, yppm             int32
	used, important        uint32
	colors                 [4]byte
}

const iconSize = 32

// icon trả về biểu tượng của file dưới dạng PNG.
func icon(path string) ([]byte, error) {
	runtime.LockOSThread() // đối tượng GDI gắn với luồng tạo ra nó
	defer runtime.UnlockOSThread()
	var h uintptr
	var id uint32
	n, _, _ := procExtractIcons.Call(uintptr(unsafe.Pointer(wide(path))), 0, iconSize, iconSize,
		uintptr(unsafe.Pointer(&h)), uintptr(unsafe.Pointer(&id)), 1, 0)
	if n == 0 || int32(n) < 0 || h == 0 {
		return nil, errors.New("file không có biểu tượng")
	}
	defer procDestroyIcon.Call(h)

	dc, _, _ := procCreateDC.Call(0)
	if dc == 0 {
		return nil, errors.New("CreateCompatibleDC")
	}
	defer procDeleteDC.Call(dc)
	bi := bitmapInfo{size: 40, width: iconSize, height: -iconSize, planes: 1, bits: 32}
	var bits unsafe.Pointer
	bmp, _, _ := procCreateDIB.Call(dc, uintptr(unsafe.Pointer(&bi)), 0, uintptr(unsafe.Pointer(&bits)), 0, 0)
	if bmp == 0 || bits == nil {
		return nil, errors.New("CreateDIBSection")
	}
	defer procDeleteObject.Call(bmp)
	prev, _, _ := procSelectObject.Call(dc, bmp)
	defer procSelectObject.Call(dc, prev)

	pix := unsafe.Slice((*byte)(bits), iconSize*iconSize*4)
	draw := func(background byte) []byte {
		for i := range pix {
			pix[i] = background
		}
		const normal = 3
		procDrawIcon.Call(dc, 0, 0, h, iconSize, iconSize, 0, 0, normal)
		procGdiFlush.Call()
		return bytes.Clone(pix)
	}
	black := draw(0)
	var white []byte
	if !hasAlpha(black) {
		white = draw(255)
	}
	return encodeIcon(black, white)
}

func hasAlpha(bgra []byte) bool {
	for i := 3; i < len(bgra); i += 4 {
		if bgra[i] != 0 {
			return true
		}
	}
	return false
}

// encodeIcon đổi điểm ảnh của Windows thành PNG. Biểu tượng kiểu cũ không có độ trong suốt;
// khi đó vẽ trên nền đen và nền trắng rồi so, chỗ nào giống nhau là chỗ có hình.
func encodeIcon(black, white []byte) ([]byte, error) {
	im := image.NewRGBA(image.Rect(0, 0, iconSize, iconSize))
	for i := 0; i+3 < len(black); i += 4 {
		b, g, r, a := black[i], black[i+1], black[i+2], black[i+3]
		if white != nil {
			a = 0
			if white[i] == b && white[i+1] == g && white[i+2] == r {
				a = 255
			} else {
				b, g, r = 0, 0, 0
			}
		}
		im.Pix[i], im.Pix[i+1], im.Pix[i+2], im.Pix[i+3] = r, g, b, a
	}
	var out bytes.Buffer
	if err := png.Encode(&out, im); err != nil {
		return nil, err
	}
	return out.Bytes(), nil
}
