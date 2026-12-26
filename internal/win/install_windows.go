package win

import (
	"encoding/binary"
	"errors"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strconv"
	"strings"
	"syscall"
	"time"
	"unsafe"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// S-ware được cài vào Program Files, nơi chỉ quản trị viên ghi được. Để trong thư mục của người dùng thì
// mã độc thường cũng thay được file, rồi chờ người dùng cấp quyền quản trị cho bản giả.

var (
	procRegDeleteTree = advapi32.NewProc("RegDeleteTreeW")
	procMoveFileEx    = kernel32.NewProc("MoveFileExW")

	clsidShellLink = syscall.GUID{Data1: 0x00021401, Data4: [8]byte{0xC0, 0, 0, 0, 0, 0, 0, 0x46}}
	iidShellLink   = syscall.GUID{Data1: 0x000214F9, Data4: [8]byte{0xC0, 0, 0, 0, 0, 0, 0, 0x46}}
	iidPersistFile = syscall.GUID{Data1: 0x0000010B, Data4: [8]byte{0xC0, 0, 0, 0, 0, 0, 0, 0x46}}

	folderCommonPrograms = syscall.GUID{Data1: 0x0139D44E, Data2: 0x6AFE, Data3: 0x49F2, Data4: [8]byte{0x86, 0x90, 0x3D, 0xAF, 0xCA, 0xE6, 0xFF, 0xB8}}
)

const (
	uninstallKey = `SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\S-ware`
	exeName      = "S-ware.exe"

	// Hai việc của tiến trình có quyền quản trị, đi qua cùng tham số với RunJob. Dấu gạch và chấm than
	// không có trong base64 nên không lẫn với danh sách thay đổi.
	jobInstall, jobUninstall = "!cai-dat", "!go-bo"

	// UninstallFlag là tham số mà Windows Settings dùng khi người dùng bấm gỡ cài đặt.
	UninstallFlag = "go-bo"
)

// InstallDir là nơi S-ware được cài. Lấy từ HKLM, không lấy từ biến môi trường.
func InstallDir() string {
	k, ok := openKey(syscall.HKEY_LOCAL_MACHINE, `SOFTWARE\Microsoft\Windows\CurrentVersion`)
	if !ok {
		return ""
	}
	defer k.close()
	dir := k.text("ProgramFilesDir")
	if !filepath.IsAbs(dir) {
		return ""
	}
	return filepath.Join(dir, "S-ware")
}

// Installed cho biết bản đang chạy có phải bản đã cài không.
func Installed() bool {
	exe, err := os.Executable()
	return err == nil && InstallDir() != "" && strings.EqualFold(filepath.Dir(exe), InstallDir())
}

// InstalledVersion trả về phiên bản đã cài, rỗng nếu chưa cài.
func InstalledVersion() string {
	k, ok := openKey(syscall.HKEY_LOCAL_MACHINE, uninstallKey)
	if !ok {
		return ""
	}
	defer k.close()
	return k.text("DisplayVersion")
}

// Install cài chính file đang chạy rồi mở bản vừa cài bằng quyền của người dùng.
func Install() error {
	if err := asAdmin(jobInstall); err != nil {
		return err
	}
	cmd := exec.Command(filepath.Join(InstallDir(), exeName))
	cmd.Dir = sysDir
	if err := cmd.Start(); err != nil {
		return err
	}
	return cmd.Process.Release()
}

// Uninstall gỡ bản đã cài. Dữ liệu trong DataDir được giữ, vì nhật ký ở đó là đường duy nhất để biết đã đổi gì.
func Uninstall() error { return asAdmin(jobUninstall) }

func asAdmin(job string) error {
	code, err := runElevated(job)
	if err != nil {
		return err
	}
	_, err = readExit(code, 0)
	return err
}

// closeOther bảo bản S-ware đang chạy tự thoát, vì Windows không cho ghi đè file đang chạy. Chỉ gọi sau khi
// người dùng đã cấp quyền: họ bấm từ chối thì bản đang chạy phải còn nguyên.
func closeOther() error {
	find := func() uintptr {
		h, _, _ := procFindWindow.Call(uintptr(unsafe.Pointer(wide(className))), 0)
		return h
	}
	h := find()
	if h == 0 {
		return nil
	}
	procPostMessage.Call(h, wmCommand, menuQuit, 0)
	for range 50 {
		if time.Sleep(100 * time.Millisecond); find() == 0 {
			return nil
		}
	}
	return model.ErrSlow
}

// runInstallJob chạy trong tiến trình có quyền quản trị.
func runInstallJob(job, version string) int {
	var err error
	switch dir := InstallDir(); {
	case !isElevated():
		err = model.ErrDenied
	case dir == "":
		err = model.ErrGone
	default:
		if err = closeOther(); err != nil {
			break
		}
		if job == jobInstall {
			err = install(dir, version)
		} else {
			err = uninstall(dir)
		}
	}
	return exitCode(0, failed(plain(err)))
}

// plain lấy mã lỗi Windows ra khỏi lỗi của gói os.
func plain(err error) error {
	var e syscall.Errno
	if errors.As(err, &e) {
		return e
	}
	return err
}

func install(dir, version string) error {
	src, err := os.Executable()
	if err != nil {
		return err
	}
	b, err := os.ReadFile(src)
	if err != nil {
		return err
	}
	if err := os.MkdirAll(dir, 0o755); err != nil {
		return err
	}
	exe := filepath.Join(dir, exeName)
	if err := os.WriteFile(exe+".new", b, 0o755); err != nil {
		return err
	}
	// Bản cũ vừa thoát có thể còn giữ file thêm một lúc.
	for i := 0; ; i++ {
		if err = os.Rename(exe+".new", exe); err == nil {
			break
		}
		if i == 50 {
			os.Remove(exe + ".new")
			return err
		}
		time.Sleep(100 * time.Millisecond)
	}
	if err := shortcut(shortcutPath(), exe, dir); err != nil {
		return err
	}
	size := make([]byte, 4)
	binary.LittleEndian.PutUint32(size, uint32(len(b)>>10))
	one := []byte{1, 0, 0, 0}
	k := slot{root: syscall.HKEY_LOCAL_MACHINE, path: uninstallKey}
	for name, v := range map[string]string{
		"DisplayName": "S-ware", "DisplayVersion": version, "Publisher": "MoanKi-studycode", "DisplayIcon": exe,
		"InstallLocation": dir, "UninstallString": `"` + exe + `" --` + UninstallFlag,
		"URLInfoAbout": "https://github.com/MoanKi-studycode/s-ware",
	} {
		if err := k.write(name, syscall.REG_SZ, utf16Bytes(v)); err != nil {
			return err
		}
	}
	for name, v := range map[string][]byte{"EstimatedSize": size, "NoModify": one, "NoRepair": one} {
		if err := k.write(name, syscall.REG_DWORD, v); err != nil {
			return err
		}
	}
	return nil
}

func (s slot) write(name string, kind uintptr, b []byte) error {
	const write = 0x20006 // KEY_WRITE
	var k syscall.Handle
	if r, _, _ := procRegCreateKey.Call(uintptr(s.root), uintptr(unsafe.Pointer(wide(s.path))), 0, 0, 0, write, 0, uintptr(unsafe.Pointer(&k)), 0); r != 0 {
		return failure(r)
	}
	defer syscall.RegCloseKey(k)
	r, _, _ := procRegSetValue.Call(uintptr(k), uintptr(unsafe.Pointer(wide(name))), 0, kind, uintptr(unsafe.Pointer(&b[0])), uintptr(len(b)))
	return failure(r)
}

func utf16Bytes(s string) []byte {
	var b []byte
	for _, c := range syscall.StringToUTF16(s) {
		b = binary.LittleEndian.AppendUint16(b, c)
	}
	return b
}

// uninstall chỉ xóa đúng những gì install đã tạo.
func uninstall(dir string) error {
	const (
		afterRestart = 4 // MOVEFILE_DELAY_UNTIL_REBOOT
		notFound     = 2
	)
	exe := filepath.Join(dir, exeName)
	if err := os.Remove(shortcutPath()); err != nil && !errors.Is(err, os.ErrNotExist) {
		return err
	}
	// Chương trình không xóa được chính nó khi đang chạy, nhưng dời chỗ thì được. Bản đã dời được Windows xóa
	// ở lần khởi động sau.
	old := filepath.Join(winDir(), "Temp", "S-ware-go-bo-"+strconv.Itoa(os.Getpid())+".exe")
	if err := os.Rename(exe, old); errors.Is(err, os.ErrNotExist) {
		old = ""
	} else if err != nil { // Program Files nằm ở ổ khác
		old = exe
	}
	if old != "" {
		procMoveFileEx.Call(uintptr(unsafe.Pointer(wide(old))), 0, afterRestart)
	}
	if os.Remove(dir) != nil { // còn file thì để lần khởi động sau, Windows chỉ xóa nếu thư mục trống
		procMoveFileEx.Call(uintptr(unsafe.Pointer(wide(dir))), 0, afterRestart)
	}
	r, _, _ := procRegDeleteTree.Call(uintptr(syscall.HKEY_LOCAL_MACHINE), uintptr(unsafe.Pointer(wide(uninstallKey))))
	if r == notFound {
		return nil
	}
	return failure(r)
}

func shortcutPath() string { return filepath.Join(folder(folderCommonPrograms), "S-ware.lnk") }

// shortcut tạo lối tắt trong menu Start.
func shortcut(link, exe, dir string) error {
	const (
		apartment                                = 2
		query, setDescription, setDir, setTarget = 0, 7, 9, 20
		save, remember                           = 6, 1
	)
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	if r, _, _ := procCoInit.Call(0, apartment); int32(r) >= 0 {
		defer procCoUninit.Call()
	}
	o, err := create(&clsidShellLink, &iidShellLink)
	if err != nil {
		return err
	}
	defer o.release()
	if err := o.call(setTarget, uintptr(unsafe.Pointer(wide(exe)))); err != nil {
		return err
	}
	if err := o.call(setDir, uintptr(unsafe.Pointer(wide(dir)))); err != nil {
		return err
	}
	if err := o.call(setDescription, uintptr(unsafe.Pointer(wide("S-ware")))); err != nil {
		return err
	}
	f, err := o.child(query, uintptr(unsafe.Pointer(&iidPersistFile)))
	if err != nil {
		return err
	}
	defer f.release()
	return f.call(save, uintptr(unsafe.Pointer(wide(link))), remember)
}
