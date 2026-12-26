package win

import (
	"errors"
	"os"
	"path/filepath"
	"runtime"
	"sync"
	"syscall"
	"unsafe"
)

// WebView2 là phần hiển thị trang web có sẵn trong Windows 11. S-ware gọi thẳng nó để có cửa sổ của riêng mình,
// không có thanh tiêu đề của trình duyệt.
//
// Microsoft chỉ ghi tài liệu cho WebView2Loader.dll, một file phải phát hành kèm. Hàm bên dưới là hàm mà loader đó
// gọi. Nó không có tài liệu nên có thể đổi; khi gọi không được thì giao diện mở bằng Edge như trước.

const webViewKey = `SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}`

var errNoWebView = errors.New("không có WebView2")

var (
	iidUnknown          = syscall.GUID{Data4: [8]byte{0xC0, 0, 0, 0, 0, 0, 0, 0x46}}
	iidEnvironmentDone  = syscall.GUID{Data1: 0x4E8A3389, Data2: 0xC9D8, Data3: 0x4BD2, Data4: [8]byte{0xB6, 0xB5, 0x12, 0x4F, 0xEE, 0x6C, 0xC1, 0x4D}}
	iidControllerDone   = syscall.GUID{Data1: 0x6C4819F3, Data2: 0xC9B7, Data3: 0x4260, Data4: [8]byte{0x81, 0x27, 0xC9, 0xF5, 0xBD, 0xE7, 0xF6, 0x8C}}
	iidController2      = syscall.GUID{Data1: 0xC979903E, Data2: 0xD4CA, Data3: 0x4228, Data4: [8]byte{0x92, 0xEB, 0x47, 0xEE, 0x3F, 0xA9, 0x6E, 0xAB}}
	iidWebView19        = syscall.GUID{Data1: 0x6921F954, Data2: 0x79B0, Data3: 0x437F, Data4: [8]byte{0xA9, 0x97, 0xC8, 0x58, 0x11, 0x89, 0x7C, 0x68}}
	iidWebViewSettings9 = syscall.GUID{Data1: 0x0528A73B, Data2: 0xE92D, Data3: 0x49F4, Data4: [8]byte{0x92, 0x7A, 0xE5, 0x47, 0xDD, 0xDA, 0xA3, 0x7D}}
	webViewLibrary      = sync.OnceValues(loadWebView)
	procLoadLibraryEx   = kernel32.NewProc("LoadLibraryExW")
	procGetProcAddress  = kernel32.NewProc("GetProcAddress")
)

// loadWebView nạp WebView2 từ nơi ghi trong HKLM, nơi chỉ quản trị viên sửa được.
func loadWebView() (create uintptr, err error) {
	const alteredSearch = 0x8
	k, ok := openKey(syscall.HKEY_LOCAL_MACHINE, webViewKey)
	if !ok {
		return 0, errNoWebView
	}
	defer k.close()
	path := filepath.Join(k.text("location"), k.text("pv"), `EBWebView\x64\EmbeddedBrowserWebView.dll`)
	if _, err := os.Stat(path); err != nil || !filepath.IsAbs(path) {
		return 0, errNoWebView
	}
	h, _, e := procLoadLibraryEx.Call(uintptr(unsafe.Pointer(wide(path))), 0, alteredSearch)
	if h == 0 {
		return 0, e
	}
	name := append([]byte("CreateWebViewEnvironmentWithOptionsInternal"), 0)
	create, _, _ = procGetProcAddress.Call(h, uintptr(unsafe.Pointer(&name[0])))
	if create == 0 {
		return 0, errNoWebView
	}
	return create, nil
}

// waiter là đối tượng COM nhận kết quả của một lời gọi không chờ. WebView2 giữ địa chỉ của nó, nên nó nằm trong
// waiters cho tới khi được trả lại.
type waiter struct {
	vtbl *[4]uintptr
	refs int32
	iid  *syscall.GUID
	done func(result, object uintptr)
}

var (
	waiters    = map[uintptr]*waiter{} // chỉ dùng trên luồng giao diện
	waiterVtbl = sync.OnceValue(func() *[4]uintptr {
		return &[4]uintptr{
			syscall.NewCallback(func(this uintptr, iid *syscall.GUID, out *uintptr) uintptr {
				const noInterface = 0x80004002
				w := waiters[this]
				if w == nil || *iid != iidUnknown && *iid != *w.iid {
					*out = 0
					return noInterface
				}
				w.refs++
				*out = this
				return 0
			}),
			syscall.NewCallback(func(this uintptr) uintptr {
				w := waiters[this]
				w.refs++
				return uintptr(w.refs)
			}),
			syscall.NewCallback(func(this uintptr) uintptr {
				w := waiters[this]
				if w.refs--; w.refs == 0 {
					delete(waiters, this)
				}
				return uintptr(w.refs)
			}),
			syscall.NewCallback(func(this, result, object uintptr) uintptr {
				if w := waiters[this]; w != nil {
					w.done(result, object)
				}
				return 0
			}),
		}
	})
)

func newWaiter(iid *syscall.GUID, done func(result, object uintptr)) uintptr {
	w := &waiter{vtbl: waiterVtbl(), refs: 1, iid: iid, done: done}
	at := uintptr(unsafe.Pointer(w))
	waiters[at] = w
	return at
}

func dropWaiter(at uintptr) { syscall.SyscallN(waiters[at].vtbl[2], at) }

// view là một trang web nằm trong cửa sổ.
type view struct {
	env, controller, page *object
	hidden                bool
}

type rect struct{ left, top, right, bottom int32 }

// openView gắn trang web vào hwnd rồi gọi ready. Phải gọi trên luồng giao diện.
func openView(hwnd uintptr, dir, url string, ready func(*view, error)) {
	create, err := webViewLibrary()
	if err != nil {
		ready(nil, err)
		return
	}
	finish := func(v *view, result uintptr) {
		if err := check(result); err != nil {
			ready(nil, err)
			return
		}
		ready(v, v.setup(url))
	}
	w := newWaiter(&iidEnvironmentDone, func(result, env uintptr) {
		if check(result) != nil || env == 0 {
			finish(nil, result|0x80004005)
			return
		}
		const createController = 3
		v := &view{env: retain(env)}
		c := newWaiter(&iidControllerDone, func(result, controller uintptr) {
			if check(result) != nil || controller == 0 {
				v.close()
				finish(nil, result|0x80004005)
				return
			}
			v.controller = retain(controller)
			finish(v, 0)
		})
		defer dropWaiter(c)
		if err := v.env.call(createController, hwnd, c); err != nil {
			v.close()
			ready(nil, err)
		}
	})
	defer dropWaiter(w)
	// WebView2 mặc định tự tải thành phần mới và dò máy chủ DNS của Google ở nền. Trang của S-ware chỉ cần 127.0.0.1, nên
	// mọi địa chỉ khác được trỏ vào một proxy không tồn tại. Riêng dữ liệu chẩn đoán mà WebView2 gửi cho Microsoft thì
	// không có tham số nào tắt được, xem docs/DESIGN-vi.md. Biến môi trường này cũng là chỗ chương trình khác có thể chèn
	// tham số vào, nên luôn ghi đè; xong thì xóa để tiến trình con không thừa hưởng.
	//
	// Trang chỉ có chữ và vài đường biểu đồ nên vẽ bằng CPU là đủ. Dùng card đồ họa tốn thêm khoảng 20 MB RAM và 130 MB bộ nhớ
	// xin trước, mà CPU không giảm.
	const arguments = "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"
	os.Setenv(arguments, "--disable-background-networking --disable-component-update --disable-domain-reliability --no-pings "+
		"--disable-gpu --proxy-server=http://127.0.0.1:9 --disable-features=AsyncDns,DnsOverHttpsUpgrade,msSmartScreenProtection")
	defer os.Unsetenv(arguments)
	const installed = 0
	r, _, _ := syscall.SyscallN(create, 1, installed, uintptr(unsafe.Pointer(wide(dir))), 0, w)
	if err := check(r); err != nil {
		ready(nil, err)
	}
}

func retain(at uintptr) *object {
	const addRef = 1
	o := *(**object)(unsafe.Pointer(&at))
	syscall.SyscallN(o.vtbl[addRef], at)
	return o
}

func (v *view) setup(url string) error {
	const (
		query, getPage, setBackground      = 0, 25, 27
		getSettings, navigate              = 3, 5
		statusBar, devTools, menus         = 10, 12, 14
		hostObjects, errorPage             = 16, 20
		browserKeys                        = 24 // F5, Ctrl+P, Ctrl+F của trình duyệt; phím sao chép vẫn dùng được
		savePassword, autofill, reputation = 26, 28, 36
		pinchZoom, swipe                   = 30, 32
		dragRegions                        = 38
	)
	var err error
	if v.page, err = v.controller.child(getPage); err != nil {
		return err
	}
	if c, err := v.controller.child(query, uintptr(unsafe.Pointer(&iidController2))); err == nil {
		c.call(setBackground, 0) // trong suốt, để thấy nền của cửa sổ
		c.release()
	}
	s, err := v.page.child(getSettings)
	if err != nil {
		return err
	}
	defer s.release()
	for _, off := range []int{statusBar, devTools, menus, hostObjects, errorPage} {
		s.call(off, 0)
	}
	// Có giao diện số 9 thì vùng kéo cửa sổ khai báo bằng CSS mới chạy, và các mục trước đó cũng có.
	s9, err := s.child(query, uintptr(unsafe.Pointer(&iidWebViewSettings9)))
	if err != nil {
		return err
	}
	defer s9.release()
	// Kiểm tra danh tiếng sẽ gửi địa chỉ trang cho Microsoft. S-ware không gửi gì ra ngoài.
	for _, off := range []int{browserKeys, savePassword, autofill, pinchZoom, swipe, reputation} {
		s9.call(off, 0)
	}
	if err := s9.call(dragRegions, 1); err != nil {
		return err
	}
	return v.page.call(navigate, uintptr(unsafe.Pointer(wide(url))))
}

// thrift bảo WebView2 trả bớt RAM. Bản WebView2 cũ không có lựa chọn này thì bỏ qua.
func (v *view) thrift(on bool) {
	const query, setMemoryTarget, normal, low = 0, 120, 0, 1
	level := uintptr(normal)
	if on {
		level = low
	}
	if p, err := v.page.child(query, uintptr(unsafe.Pointer(&iidWebView19))); err == nil {
		p.call(setMemoryTarget, level)
		p.release()
	}
}

// tidy nhắc trang trả phần RAM đã lâu không dùng rồi trở lại mức thường. WebView2 giữ mọi thứ từng cần, kể cả các tab đã rời đi,
// nên không nhắc thì con số chỉ có tăng. Làm thưa, vì mỗi lần đều tốn chút CPU.
func (v *view) tidy() {
	if v != nil && v.page != nil && !v.hidden {
		v.thrift(true)
		v.thrift(false)
	}
}

func (v *view) place(r rect) {
	const setBounds = 6
	if v != nil && v.controller != nil {
		var pin runtime.Pinner
		pin.Pin(&r)
		defer pin.Unpin()
		v.controller.call(setBounds, uintptr(unsafe.Pointer(&r)))
	}
}

// show báo trang là cửa sổ đang ẩn hay hiện. Khi ẩn, trang ngừng vẽ nên gần như không tốn CPU.
func (v *view) show(on bool) {
	const setVisible = 4
	if v != nil && v.controller != nil {
		visible := uintptr(0)
		if on {
			visible = 1
		}
		v.controller.call(setVisible, visible)
		if v.page != nil && v.hidden == on {
			v.hidden = !on
			v.thrift(!on)
		}
	}
}

func (v *view) moved() {
	const parentMoved = 23
	if v != nil && v.controller != nil {
		v.controller.call(parentMoved)
	}
}

func (v *view) focus() {
	const moveFocus = 12
	if v != nil && v.controller != nil {
		v.controller.call(moveFocus, 0)
	}
}

// close trả lại mọi thứ, để tiến trình trình duyệt thoát hẳn khi không còn cửa sổ nào.
func (v *view) close() {
	const closeController = 24
	if v == nil {
		return
	}
	if v.controller != nil {
		v.controller.call(closeController)
	}
	v.page.release()
	v.controller.release()
	v.env.release()
	*v = view{}
}
