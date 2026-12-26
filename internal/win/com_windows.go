package win

import (
	"fmt"
	"runtime"
	"syscall"
	"unsafe"
)

// Bộ lập lịch tác vụ và WMI chỉ có giao diện COM. File này gọi thẳng bảng hàm của COM, vì thư viện
// chuẩn không có sẵn và dự án không dùng thư viện ngoài.

var (
	oleaut32         = dll("oleaut32.dll")
	procSysAlloc     = oleaut32.NewProc("SysAllocString")
	procSysFree      = oleaut32.NewProc("SysFreeString")
	procVariantClear = oleaut32.NewProc("VariantClear")

	procCoCreate     = ole32.NewProc("CoCreateInstance")
	procCoSetProxy   = ole32.NewProc("CoSetProxyBlanket")
	clsidTaskService = syscall.GUID{Data1: 0x0f87369f, Data2: 0xa4e5, Data3: 0x4cfc, Data4: [8]byte{0xbd, 0x3e, 0x73, 0xe6, 0x15, 0x45, 0x72, 0xdd}}
	iidTaskService   = syscall.GUID{Data1: 0x2faba4c7, Data2: 0x4da9, Data3: 0x4013, Data4: [8]byte{0x96, 0x97, 0x20, 0xcc, 0x3f, 0xd4, 0x0f, 0x85}}
	clsidWbemLocator = syscall.GUID{Data1: 0x4590f811, Data2: 0x1d3a, Data3: 0x11d0, Data4: [8]byte{0x89, 0x1f, 0x00, 0xaa, 0x00, 0x4b, 0x2e, 0x24}}
	iidWbemLocator   = syscall.GUID{Data1: 0xdc12a687, Data2: 0x737f, Data3: 0x11cf, Data4: [8]byte{0x88, 0x4d, 0x00, 0xaa, 0x00, 0x4b, 0x2e, 0x24}}
)

type hresult uint32

func (h hresult) Error() string { return fmt.Sprintf("COM 0x%08X", uint32(h)) }

func check(r uintptr) error {
	if int32(r) < 0 {
		return hresult(uint32(r))
	}
	return nil
}

// withCOM chạy do trên một luồng đã sẵn sàng cho COM.
func withCOM(do func() error) error {
	const multiThreaded = 0
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	// Luồng đã được mở theo kiểu khác thì vẫn dùng được, chỉ không được đóng hộ.
	if r, _, _ := procCoInit.Call(0, multiThreaded); int32(r) >= 0 {
		defer procCoUninit.Call()
	}
	return do()
}

// object là con trỏ tới một đối tượng COM.
type object struct{ vtbl *[128]uintptr }

// Tham số có thể là địa chỉ biến của Go. Chỉ thị bên dưới giữ các biến đó đứng yên tới khi gọi xong,
// nhưng chỉ có tác dụng khi phép đổi sang uintptr nằm ngay trong lời gọi.
//
//go:uintptrescapes
func (o *object) call(method int, args ...uintptr) error {
	r, _, _ := syscall.SyscallN(o.vtbl[method], append([]uintptr{uintptr(unsafe.Pointer(o))}, args...)...)
	return check(r)
}

func (o *object) release() {
	if o != nil {
		syscall.SyscallN(o.vtbl[2], uintptr(unsafe.Pointer(o)))
	}
}

func create(class, iid *syscall.GUID) (*object, error) {
	const inproc = 1
	var o *object
	r, _, _ := procCoCreate.Call(uintptr(unsafe.Pointer(class)), 0, inproc, uintptr(unsafe.Pointer(iid)), uintptr(unsafe.Pointer(&o)))
	return o, check(r)
}

// child gọi hàm trả về một đối tượng khác qua tham số cuối.
//
//go:uintptrescapes
func (o *object) child(method int, args ...uintptr) (*object, error) {
	var out *object
	var pin runtime.Pinner
	pin.Pin(&out)
	defer pin.Unpin()
	err := o.call(method, append(args, uintptr(unsafe.Pointer(&out)))...)
	if err == nil && out == nil {
		err = hresult(0x80004003)
	}
	return out, err
}

// bstr là chuỗi của COM, phải tự trả lại.
type bstr struct{ p *uint16 }

func newBSTR(s string) bstr {
	r, _, _ := procSysAlloc.Call(uintptr(unsafe.Pointer(wide(s))))
	return bstr{(*uint16)(unsafe.Pointer(r))}
}
func (b bstr) arg() uintptr { return uintptr(unsafe.Pointer(b.p)) }
func (b bstr) free()        { procSysFree.Call(b.arg()) }

// text gọi hàm trả về chuỗi.
func (o *object) text(method int) string {
	var b bstr
	if o.call(method, uintptr(unsafe.Pointer(&b.p))) != nil || b.p == nil {
		return ""
	}
	defer b.free()
	return syscall.UTF16ToString(unsafe.Slice(b.p, wcslen(b.p)))
}

func (o *object) number(method int) int32 {
	var n int32
	o.call(method, uintptr(unsafe.Pointer(&n)))
	return n
}

// variant là VARIANT. Trên máy 64 bit, tham số kiểu này được truyền bằng địa chỉ.
type variant struct {
	kind uint16
	_    [6]byte
	val  uint64
	_    uint64
}

func (v *variant) clear() { procVariantClear.Call(uintptr(unsafe.Pointer(v))) }

func (v *variant) any() any {
	switch v.kind {
	case 8: // VT_BSTR
		p := *(**uint16)(unsafe.Pointer(&v.val))
		if p == nil {
			return ""
		}
		return syscall.UTF16ToString(unsafe.Slice(p, wcslen(p)))
	case 11: // VT_BOOL
		return uint16(v.val) != 0
	case 2, 3, 16, 22: // số có dấu, WMI đưa về 32 bit
		return int64(int32(v.val))
	case 17, 18, 19, 23:
		return int64(uint32(v.val))
	case 8 | 0x2000: // mảng chuỗi
		return stringArray(*(*unsafe.Pointer)(unsafe.Pointer(&v.val)))
	}
	return nil
}

// stringArray đọc SAFEARRAY một chiều chứa BSTR.
func stringArray(p unsafe.Pointer) []string {
	type safeArray struct {
		dims, features uint16
		each, locks    uint32
		data           unsafe.Pointer
		count          uint32
		low            int32
	}
	a := (*safeArray)(p)
	if a == nil || a.dims != 1 || a.each != 8 || a.data == nil {
		return nil
	}
	var out []string
	for _, s := range unsafe.Slice((**uint16)(a.data), a.count) {
		if s != nil {
			out = append(out, syscall.UTF16ToString(unsafe.Slice(s, wcslen(s))))
		}
	}
	return out
}

// record là một dòng WMI trả về.
type record map[string]any

func (r record) text(name string) string { s, _ := r[name].(string); return s }
func (r record) number(name string) int64 {
	n, _ := r[name].(int64)
	return n
}
func (r record) list(name string) []string { l, _ := r[name].([]string); return l }

// wmi chạy một câu hỏi WMI chỉ đọc và lấy các cột trong names. Phải gọi bên trong withCOM.
func wmi(space, query string, names ...string) ([]record, error) {
	const (
		connectMaxWait = 0x80 // không treo vô hạn khi dịch vụ WMI hỏng
		forwardOnly    = 0x20
		returnNow      = 0x10
		waitMS         = 10000
		authnWinNT     = 10
		authnCall      = 3
		impersonate    = 3
		connectServer  = 3
		execQuery      = 20
		nextObject     = 4
		getValue       = 4
		mostRows       = 5000
	)
	locator, err := create(&clsidWbemLocator, &iidWbemLocator)
	if err != nil {
		return nil, err
	}
	defer locator.release()
	ns := newBSTR(space)
	defer ns.free()
	svc, err := locator.child(connectServer, ns.arg(), 0, 0, 0, connectMaxWait, 0, 0)
	if err != nil {
		return nil, err
	}
	defer svc.release()
	procCoSetProxy.Call(uintptr(unsafe.Pointer(svc)), authnWinNT, 0, 0, authnCall, impersonate, 0, 0)
	lang, text := newBSTR("WQL"), newBSTR(query)
	defer lang.free()
	defer text.free()
	rows, err := svc.child(execQuery, lang.arg(), text.arg(), forwardOnly|returnNow, 0)
	if err != nil {
		return nil, err
	}
	defer rows.release()
	procCoSetProxy.Call(uintptr(unsafe.Pointer(rows)), authnWinNT, 0, 0, authnCall, impersonate, 0, 0)

	var out []record
	for len(out) < mostRows {
		var o *object
		var n uint32
		if err := rows.call(nextObject, waitMS, 1, uintptr(unsafe.Pointer(&o)), uintptr(unsafe.Pointer(&n))); err != nil {
			return out, err
		}
		if n == 0 || o == nil {
			break
		}
		r := record{}
		for _, name := range names {
			var v variant
			if o.call(getValue, uintptr(unsafe.Pointer(wide(name))), 0, uintptr(unsafe.Pointer(&v)), 0, 0) == nil {
				r[name] = v.any()
				v.clear()
			}
		}
		o.release()
		out = append(out, r)
	}
	return out, nil
}
