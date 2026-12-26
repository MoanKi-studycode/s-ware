package win

import (
	"encoding/base64"
	"encoding/binary"
	"encoding/hex"
	"encoding/json"
	"errors"
	"os"
	"strconv"
	"strings"
	"syscall"
	"time"
	"unsafe"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// Mọi thay đổi là một bước chuyển từ trạng thái cũ sang trạng thái mới. Hoàn tác là đi ngược lại, và
// bước nào cũng bị từ chối nếu trạng thái hiện tại không đúng như lúc người dùng đồng ý.

var (
	procRegSetValue    = advapi32.NewProc("RegSetValueExW")
	procRegDeleteValue = advapi32.NewProc("RegDeleteValueW")
	procRegCreateKey   = advapi32.NewProc("RegCreateKeyExW")
	procChangeConfig   = advapi32.NewProc("ChangeServiceConfigW")
	procChangeConfig2  = advapi32.NewProc("ChangeServiceConfig2W")
	procStartService   = advapi32.NewProc("StartServiceW")
	procControlService = advapi32.NewProc("ControlService")
	procServiceStatus  = advapi32.NewProc("QueryServiceStatus")
	procDependents     = advapi32.NewProc("EnumDependentServicesW")

	procShellExecuteEx = shell32.NewProc("ShellExecuteExW")
)

const absent = "-" // giá trị registry chưa có

// ---- Mục khởi động ----

// slot là nơi Windows ghi một mục khởi động đang bật hay tắt.
type slot struct {
	root       syscall.Handle
	path, name string
	store      bool
}

func startupSlot(id string) (slot, error) {
	from, name, ok := strings.Cut(id, "|")
	if !ok || name == "" {
		return slot{}, model.ErrGone
	}
	const user, machine = syscall.HKEY_CURRENT_USER, syscall.HKEY_LOCAL_MACHINE
	switch from {
	case "user":
		return slot{user, approvedKey + "Run", name, false}, nil
	case "machine":
		return slot{machine, approvedKey + "Run", name, false}, nil
	case "machine32":
		return slot{machine, approvedKey + "Run32", name, false}, nil
	case "folder":
		return slot{user, approvedKey + "StartupFolder", name, false}, nil
	case "folderAll":
		return slot{machine, approvedKey + "StartupFolder", name, false}, nil
	case "store":
		pkg, task, ok := strings.Cut(name, "!")
		if !ok || strings.ContainsAny(name, `\/`) {
			return slot{}, model.ErrGone
		}
		return slot{user, storeKey + `\` + pkg + `\` + task, "State", true}, nil
	}
	return slot{}, model.ErrViewOnly
}

// get trả về nguyên các byte đang có, để hoàn tác trả lại đúng từng byte.
func (s slot) get() string {
	k, ok := openKey(s.root, s.path)
	if !ok {
		return absent
	}
	defer k.close()
	kind, b := k.raw(s.name)
	if len(b) < 2 || (kind != syscall.REG_BINARY && kind != syscall.REG_DWORD) {
		return absent
	}
	return hex.EncodeToString(b[:len(b)-2])
}

func (s slot) set(state string) error {
	const write, notDeleted = 0x20006, 2 // KEY_WRITE, ERROR_FILE_NOT_FOUND
	var k syscall.Handle
	var r uintptr
	if s.store {
		// Khóa của gói do Windows tạo. Thiếu khóa nghĩa là gói đã bị gỡ, không tự tạo lại.
		r = errno(syscall.RegOpenKeyEx(s.root, wide(s.path), 0, write, &k))
	} else {
		r, _, _ = procRegCreateKey.Call(uintptr(s.root), uintptr(unsafe.Pointer(wide(s.path))), 0, 0, 0, write, 0, uintptr(unsafe.Pointer(&k)), 0)
	}
	if r != 0 {
		return failure(r)
	}
	defer syscall.RegCloseKey(k)
	if state == absent {
		if r, _, _ := procRegDeleteValue.Call(uintptr(k), uintptr(unsafe.Pointer(wide(s.name)))); r != 0 && r != notDeleted {
			return failure(r)
		}
		return nil
	}
	b, err := hex.DecodeString(state)
	if err != nil || len(b) == 0 || (s.store && len(b) != 4) {
		return model.ErrGone
	}
	kind := uintptr(syscall.REG_BINARY)
	if s.store {
		kind = syscall.REG_DWORD
	}
	r, _, _ = procRegSetValue.Call(uintptr(k), uintptr(unsafe.Pointer(wide(s.name))), 0, kind, uintptr(unsafe.Pointer(&b[0])), uintptr(len(b)))
	return failure(r)
}

// want tính trạng thái mới khi bật hoặc tắt.
func (s slot) want(now string, on bool) (string, error) {
	b, _ := hex.DecodeString(now)
	if s.store {
		const off, enabled, offByPolicy, onByPolicy = 1, 2, 3, 4
		if len(b) != 4 {
			return "", model.ErrGone
		}
		switch v := binary.LittleEndian.Uint32(b); {
		case v == offByPolicy || v == onByPolicy:
			return "", model.ErrViewOnly // do người quản trị máy đặt
		case (v == enabled) == on:
			return "", model.ErrSame
		case on:
			return "02000000", nil
		}
		return hex.EncodeToString(binary.LittleEndian.AppendUint32(nil, off)), nil
	}
	if approved(b) == on {
		return "", model.ErrSame
	}
	// 12 byte như Task Manager ghi: bật hay tắt, rồi thời điểm tắt.
	out := make([]byte, 12)
	out[0] = 2
	if !on {
		out[0] = 3
		ft := syscall.NsecToFiletime(time.Now().UnixNano())
		binary.LittleEndian.PutUint32(out[4:], ft.LowDateTime)
		binary.LittleEndian.PutUint32(out[8:], ft.HighDateTime)
	}
	return hex.EncodeToString(out), nil
}

// ---- Tác vụ ----

func withTask(path string, do func(*object) error) error {
	return withTasks(func(service *object) error {
		root, name := newBSTR(`\`), newBSTR(path)
		defer root.free()
		defer name.free()
		top, err := service.child(taskGetFolder, root.arg())
		if err != nil {
			return err
		}
		defer top.release()
		t, err := top.child(folderTask, name.arg())
		if err != nil {
			return err
		}
		defer t.release()
		return do(t)
	})
}

func taskOn(path string) (state string, err error) {
	err = withTask(path, func(t *object) error {
		var on int16
		err := t.call(taskEnabled, uintptr(unsafe.Pointer(&on)))
		state = onOff(on != 0)
		return err
	})
	return state, failed(err)
}

func setTask(path, state string) error {
	return failed(withTask(path, func(t *object) error {
		const yes, no = 0xffff, 0 // VARIANT_BOOL
		if state == "on" {
			return t.call(taskSetEnabled, yes)
		}
		return t.call(taskSetEnabled, no)
	}))
}

func onOff(on bool) string {
	if on {
		return "on"
	}
	return "off"
}

// ---- Dịch vụ ----

const (
	svcQueryConfig, svcChangeConfig, svcQueryStatus, svcDependents, svcStart, svcStop = 1, 2, 4, 8, 0x10, 0x20
)

func withService(name string, access uintptr, do func(h uintptr) error) error {
	manager, err := openManager()
	if err != nil {
		return failed(err)
	}
	defer procCloseService.Call(manager)
	h, _, e := procOpenService.Call(manager, uintptr(unsafe.Pointer(wide(name))), access)
	if h == 0 {
		return failed(e)
	}
	defer procCloseService.Call(h)
	return do(h)
}

type serviceStatus struct{ kind, state, accepted, exit, serviceExit, checkpoint, wait uint32 }

func statusOf(h uintptr) (serviceStatus, error) {
	var st serviceStatus
	if ok, _, e := procServiceStatus.Call(h, uintptr(unsafe.Pointer(&st))); ok == 0 {
		return st, failed(e)
	}
	return st, nil
}

const svcStopped, svcRunning = 1, 4

func serviceRun(name string) (state string, err error) {
	err = withService(name, svcQueryStatus, func(h uintptr) error {
		st, err := statusOf(h)
		state = "running"
		if st.state == svcStopped {
			state = "stopped"
		}
		return err
	})
	return state, err
}

func setServiceRun(name, state string) error {
	const stop, notActive, alreadyRunning, patience = 1, 1062, 1056, 25 * time.Second
	run := state == "running"
	access, want := uintptr(svcQueryStatus|svcStop), uint32(svcStopped)
	if run {
		access, want = svcQueryStatus|svcStart, svcRunning
	}
	return withService(name, access, func(h uintptr) error {
		var ok uintptr
		var e error
		if run {
			ok, _, e = procStartService.Call(h, 0, 0)
		} else {
			var st serviceStatus
			ok, _, e = procControlService.Call(h, stop, uintptr(unsafe.Pointer(&st)))
		}
		if ok == 0 && e != syscall.Errno(notActive) && e != syscall.Errno(alreadyRunning) {
			return failed(e)
		}
		for end := time.Now().Add(patience); time.Now().Before(end); time.Sleep(200 * time.Millisecond) {
			st, err := statusOf(h)
			if err != nil {
				return err
			}
			if st.state == want {
				return nil
			}
			if run && st.state == svcStopped {
				return model.ErrRefused // dịch vụ tự thoát ngay sau khi chạy
			}
		}
		return model.ErrSlow
	})
}

var startCodes = map[string]uint32{"auto": 2, "delayed": 2, "manual": 3, "disabled": 4}

func serviceMode(name string) (mode string, err error) {
	err = withService(name, svcQueryConfig, func(h uintptr) error {
		buf := make([]byte, 8<<10)
		var need uint32
		if ok, _, e := procServiceConfig.Call(h, uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)), uintptr(unsafe.Pointer(&need))); ok == 0 {
			return failed(e)
		}
		start := binary.LittleEndian.Uint32(buf[4:])
		if start < 2 {
			return model.ErrViewOnly // driver nạp trước khi Windows chạy
		}
		const delayed = 3
		mode = serviceStarts[start]
		var late uint32
		if ok, _, _ := procServiceMore.Call(h, delayed, uintptr(unsafe.Pointer(&late)), 4, uintptr(unsafe.Pointer(&need))); ok != 0 && late != 0 && mode == "auto" {
			mode = "delayed"
		}
		return nil
	})
	return mode, err
}

func setServiceMode(name, mode string) error {
	const noChange, delayed = 0xffffffff, 3
	start, ok := startCodes[mode]
	if !ok {
		return model.ErrGone
	}
	before, err := serviceMode(name)
	if err != nil {
		return err
	}
	return withService(name, svcChangeConfig|svcQueryConfig, func(h uintptr) error {
		change := func(start uint32) error {
			if ok, _, e := procChangeConfig.Call(h, noChange, uintptr(start), noChange, 0, 0, 0, 0, 0, 0, 0); ok == 0 {
				return failed(e)
			}
			return nil
		}
		if err := change(start); err != nil || start != 2 {
			return err // cờ "trễ" chỉ có nghĩa với kiểu tự động, và Windows vẫn giữ nguyên nó
		}
		var late, now, need uint32
		if mode == "delayed" {
			late = 1
		}
		if ok, _, _ := procServiceMore.Call(h, delayed, uintptr(unsafe.Pointer(&now)), 4, uintptr(unsafe.Pointer(&need))); ok != 0 && (now != 0) == (late != 0) {
			return nil
		}
		if ok, _, e := procChangeConfig2.Call(h, delayed, uintptr(unsafe.Pointer(&late))); ok == 0 {
			change(startCodes[before]) // không để lại trạng thái đổi dở dang
			if e == syscall.Errno(87) {
				return model.ErrNoDelay // dịch vụ thuộc nhóm khởi động theo thứ tự
			}
			return failed(e)
		}
		return nil
	})
}

// dependents trả về các dịch vụ đang chạy mà cần tới name, theo đúng thứ tự phải dừng.
func dependents(name string) ([]string, error) {
	const active, entry, moreData = 1, 48, 234
	var out []string
	err := withService(name, svcDependents, func(h uintptr) error {
		buf := make([]byte, 64<<10)
		var need, count uint32
		if ok, _, e := procDependents.Call(h, active, uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)), uintptr(unsafe.Pointer(&need)), uintptr(unsafe.Pointer(&count))); ok == 0 {
			return failed(e)
		}
		b := blob{buf, uint64(uintptr(unsafe.Pointer(&buf[0])))}
		for i := range int(count) {
			out = append(out, b.text(binary.LittleEndian.Uint64(buf[i*entry:])))
		}
		return nil
	})
	return out, err
}

// ---- Lập kế hoạch và thực hiện ----

func current(c model.Change) (string, error) {
	switch c.Kind {
	case "startup":
		s, err := startupSlot(c.ID)
		if err != nil {
			return "", err
		}
		return s.get(), nil
	case "task":
		return taskOn(c.ID)
	case "run":
		return serviceRun(c.ID)
	case "mode":
		return serviceMode(c.ID)
	}
	return "", model.ErrGone
}

func set(c model.Change) error {
	switch c.Kind {
	case "startup":
		s, err := startupSlot(c.ID)
		if err != nil {
			return err
		}
		return s.set(c.To)
	case "task":
		return setTask(c.ID, c.To)
	case "run":
		return setServiceRun(c.ID, c.To)
	case "mode":
		return setServiceMode(c.ID, c.To)
	}
	return model.ErrGone
}

// Plan đọc trạng thái hiện tại và trả về các bước cần làm, chưa thay đổi gì.
func (m *Machine) Plan(kind, id, to string) ([]model.Change, error) {
	c := model.Change{Kind: kind, ID: id, To: to}
	var err error
	if c.From, err = current(c); err != nil {
		return nil, err
	}
	switch kind {
	case "startup":
		s, _ := startupSlot(id)
		if c.To, err = s.want(c.From, to == "on"); err != nil {
			return nil, err
		}
	case "mode":
		if startCodes[to] == 0 {
			return nil, model.ErrGone
		}
		// "CDPUserSvc_3a5f2" được tạo lại từ mẫu "CDPUserSvc" mỗi lần đăng nhập, đổi nó không có tác dụng.
		if i := strings.LastIndexByte(id, '_'); i > 0 {
			if k, ok := openKey(syscall.HKEY_LOCAL_MACHINE, servicesKey+id[:i]); ok {
				k.close()
				return nil, model.ErrViewOnly
			}
		}
	case "run":
		if to != "running" && to != "stopped" {
			return nil, model.ErrGone
		}
	case "task":
		if to != "on" && to != "off" {
			return nil, model.ErrGone
		}
	}
	if c.From == c.To {
		return nil, model.ErrSame
	}
	var out []model.Change
	if kind == "run" && to == "stopped" {
		list, err := dependents(id)
		if err != nil {
			return nil, err
		}
		for _, name := range list {
			out = append(out, model.Change{Kind: "run", ID: name, From: "running", To: "stopped"})
		}
	}
	return append(out, c), nil
}

// apply làm từng bước, trả về số bước đã xong.
func apply(list []model.Change) (done int, err error) {
	for _, c := range list {
		now, err := current(c)
		switch {
		case err != nil:
			return done, err
		case now == c.To: // đã ở trạng thái cần tới, ví dụ dịch vụ phụ thuộc tự dừng theo
			done++
			continue
		case now != c.From:
			return done, model.ErrChanged
		}
		if err := set(c); err != nil {
			return done, err
		}
		done++
	}
	return done, nil
}

// Apply làm bằng quyền hiện có trước. Chỉ khi Windows từ chối mới xin quyền quản trị, và chỉ cho đúng
// các bước còn lại.
func (m *Machine) Apply(list []model.Change) (int, error) {
	done, err := apply(list)
	if !errors.Is(err, model.ErrDenied) || isElevated() {
		return done, err
	}
	more, err := elevate(list[done:])
	return done + more, err
}

func isElevated() bool {
	var token syscall.Token
	p, _ := syscall.GetCurrentProcess()
	if syscall.OpenProcessToken(p, syscall.TOKEN_QUERY, &token) != nil {
		return false
	}
	defer token.Close()
	const tokenElevation = 20
	var on, n uint32
	return syscall.GetTokenInformation(token, tokenElevation, (*byte)(unsafe.Pointer(&on)), 4, &n) == nil && on != 0
}

// ---- Xin quyền quản trị ----

// jobErrors nối lỗi với mã thoát, vì tiến trình có quyền cao chỉ trả lời được bằng một con số.
// Số 1 là mã thoát khi tiến trình bị dừng ngang, nên mang nghĩa "không rõ kết quả".
var jobErrors = []error{nil, model.ErrSlow, errors.New("Windows báo lỗi khác"), model.ErrGone, model.ErrDenied, model.ErrViewOnly, model.ErrSame, model.ErrChanged,
	model.ErrRefused, model.ErrProtected, model.ErrOff, model.ErrNoDelay}

// shellExecuteInfo là SHELLEXECUTEINFOW.
type shellExecuteInfo struct {
	size, mask                    uint32
	hwnd                          uintptr
	verb, file, params, directory *uint16
	show                          int32
	instance, idList              uintptr
	class                         *uint16
	classKey                      uintptr
	hotKey                        uint32
	icon, process                 uintptr
}

// elevate chạy lại chính S-ware bằng quyền quản trị, chỉ để làm các bước trong list rồi thoát. Cửa sổ
// chính không bao giờ có quyền cao.
func elevate(list []model.Change) (done int, err error) {
	job, _ := json.Marshal(list)
	code, err := runElevated(base64.RawURLEncoding.EncodeToString(job))
	if err != nil {
		return 0, err
	}
	return readExit(code, len(list))
}

// runElevated chạy lại chính file này bằng quyền quản trị với một việc rồi chờ mã thoát.
func runElevated(job string) (code uint32, err error) {
	const keepProcess, noAsync, hidden, cancelled = 0x40, 0x100, 0, 1223
	exe, err := os.Executable()
	if err != nil {
		return 0, err
	}
	info := shellExecuteInfo{mask: keepProcess | noAsync, verb: wide("runas"), file: wide(exe),
		params: wide("--thuc-hien " + job), directory: wide(sysDir), show: hidden}
	info.size = uint32(unsafe.Sizeof(info))
	var failure error
	withCOM(func() error {
		if ok, _, e := procShellExecuteEx.Call(uintptr(unsafe.Pointer(&info))); ok == 0 {
			failure = e
		}
		return nil
	})
	if failure == syscall.Errno(cancelled) {
		return 0, model.ErrDeclined
	} else if failure != nil {
		return 0, failed(failure)
	}
	h := syscall.Handle(info.process)
	if h == 0 {
		return 0, model.ErrDenied
	}
	defer syscall.CloseHandle(h)
	const patience = 3 * 60 * 1000
	if r, _ := syscall.WaitForSingleObject(h, patience); r != syscall.WAIT_OBJECT_0 {
		return 0, model.ErrSlow
	}
	if err := syscall.GetExitCodeProcess(h, &code); err != nil {
		return 0, err
	}
	return code, nil
}

func exitCode(done int, err error) int {
	code := 2
	for i, e := range jobErrors {
		if errors.Is(err, e) {
			code = i
		}
	}
	return done<<8 | code
}

func readExit(code uint32, most int) (int, error) {
	done, kind := int(code>>8), int(code&0xff)
	if done > most || kind >= len(jobErrors) {
		return 0, model.ErrSlow
	}
	return done, jobErrors[kind]
}

// RunJob là phần việc của tiến trình có quyền quản trị. Trả về mã thoát.
func RunJob(arg, version string) int {
	if arg == jobInstall || arg == jobUninstall {
		return runInstallJob(arg, version)
	}
	b, err := base64.RawURLEncoding.DecodeString(arg)
	var list []model.Change
	if err != nil || json.Unmarshal(b, &list) != nil || len(list) == 0 || len(list) > 200 {
		return exitCode(0, model.ErrGone)
	}
	for _, c := range list {
		// Khi người dùng nhập tài khoản quản trị khác, phần "của bạn" ở đây là của tài khoản đó.
		if s, err := startupSlot(c.ID); c.Kind == "startup" && (err != nil || s.root != syscall.HKEY_LOCAL_MACHINE) {
			return exitCode(0, model.ErrGone)
		}
	}
	return exitCode(apply(list))
}

// ---- Lỗi ----

func errno(err error) uintptr {
	if e, ok := err.(syscall.Errno); ok {
		return uintptr(e)
	}
	return 0
}

func failure(code uintptr) error {
	if code == 0 {
		return nil
	}
	return failed(syscall.Errno(code))
}

// failed đổi lỗi của Windows thành lỗi mà giao diện giải thích được.
func failed(err error) error {
	var code uint32
	switch e := err.(type) {
	case nil:
		return nil
	case syscall.Errno:
		code = uint32(e)
	case hresult:
		if code = uint32(e); code>>16 == 0x8007 {
			code &= 0xffff
		}
	default:
		return err
	}
	switch code {
	case 5:
		return model.ErrDenied
	case 2, 3, 1060:
		return model.ErrGone
	case 1051, 1052, 1053, 1061, 1067, 1068, 1069:
		return model.ErrRefused
	case 1058:
		return model.ErrOff
	}
	return errors.New("Windows trả về lỗi " + strconv.FormatUint(uint64(code), 10))
}
