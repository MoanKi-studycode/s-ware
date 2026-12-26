package win

import (
	"runtime"
	"syscall"
	"time"
	"unsafe"
)

var (
	procRegNotify    = advapi32.NewProc("RegNotifyChangeKeyValue")
	procCreateEvent  = kernel32.NewProc("CreateEventW")
	procWaitMany     = kernel32.NewProc("WaitForMultipleObjects")
	procFindChange   = kernel32.NewProc("FindFirstChangeNotificationW")
	procFindNextTime = kernel32.NewProc("FindNextChangeNotification")
)

// Autoruns trả về kênh báo loại mục tự chạy vừa đổi.
func (m *Machine) Autoruns() <-chan string { return m.changes }

// watchAutoruns nhờ Windows đánh thức khi có mục được thêm hoặc bớt, thay vì đọc lại hàng trăm dịch vụ và tác vụ liên tục.
func (m *Machine) watchAutoruns() {
	runtime.LockOSThread() // Windows gắn yêu cầu báo tin với luồng đã gọi
	const names, values, agnostic = 1, 4, 0x10000000
	type watch struct {
		kind    string
		event   uintptr
		key     key // 0 nếu là thư mục
		subtree uintptr
		filter  uintptr
	}
	var all []watch
	registry := func(kind string, root syscall.Handle, path string, subtree, filter uintptr) {
		k, ok := openKey(root, path)
		if !ok {
			return
		}
		e, _, _ := procCreateEvent.Call(0, 0, 0, 0)
		if e == 0 {
			k.close()
			return
		}
		all = append(all, watch{kind, e, k, subtree, filter | agnostic})
	}
	for _, root := range []syscall.Handle{syscall.HKEY_CURRENT_USER, syscall.HKEY_LOCAL_MACHINE} {
		for _, path := range []string{runKey, runKey32, runKey + "Once"} {
			registry("startup", root, path, 0, values)
		}
		registry("startup", root, approvedKey[:len(approvedKey)-1], 1, values)
	}
	registry("service", syscall.HKEY_LOCAL_MACHINE, `SYSTEM\CurrentControlSet\Services`, 0, names)
	registry("task", syscall.HKEY_LOCAL_MACHINE, taskTree, 1, names)
	for _, id := range []syscall.GUID{folderStartup, folderCommonStartup} {
		if dir := folder(id); dir != "" {
			if h, _, _ := procFindChange.Call(uintptr(unsafe.Pointer(wide(dir))), 0, names); h != uintptr(syscall.InvalidHandle) {
				all = append(all, watch{kind: "startup", event: h})
			}
		}
	}
	arm := func(w watch) bool {
		if w.key == 0 {
			r, _, _ := procFindNextTime.Call(w.event)
			return r != 0
		}
		r, _, _ := procRegNotify.Call(uintptr(w.key), w.subtree, w.filter, w.event, 1)
		return r == 0
	}
	ready := all[:0]
	for _, w := range all {
		if w.key == 0 || arm(w) { // thư mục đã được theo dõi ngay từ lúc mở
			ready = append(ready, w)
		}
	}
	for all = ready; len(all) > 0; {
		events := make([]uintptr, len(all))
		for i, w := range all {
			events[i] = w.event
		}
		const forever = 0xffffffff
		r, _, _ := procWaitMany.Call(uintptr(len(events)), uintptr(unsafe.Pointer(&events[0])), 0, forever)
		i := int(uint32(r))
		if i >= len(all) {
			return
		}
		select {
		case m.changes <- all[i].kind:
		default: // đã có tin đang chờ, bên nhận đọc lại cả danh sách nên không mất gì
		}
		time.Sleep(time.Second) // bộ cài ghi hàng chục khóa liền nhau
		if !arm(all[i]) {       // khóa vừa bị xóa
			all = append(all[:i], all[i+1:]...)
		}
	}
}
