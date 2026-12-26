// Package win là phần chạm vào Windows thật.
package win

import (
	"context"
	"os/exec"
	"path/filepath"
	"strings"
	"syscall"
	"time"
	"unsafe"
)

// kernel32 đã được Windows nạp sẵn vào mọi tiến trình nên gọi bằng tên là an toàn.
// Các DLL khác phải nạp qua dll().
var (
	kernel32                  = syscall.NewLazyDLL("kernel32.dll")
	procGetSystemDirectory    = kernel32.NewProc("GetSystemDirectoryW")
	procSetDefaultDirectories = kernel32.NewProc("SetDefaultDllDirectories")
	procGetFinalPath          = kernel32.NewProc("GetFinalPathNameByHandleW")
	procGetLogicalDrives      = kernel32.NewProc("GetLogicalDrives")
	procQueryDosDevice        = kernel32.NewProc("QueryDosDeviceW")
	procOpenProcess           = kernel32.NewProc("OpenProcess")
	procIsProcessCritical     = kernel32.NewProc("IsProcessCritical")
	procGetSystemTimes        = kernel32.NewProc("GetSystemTimes")
	procGlobalMemory          = kernel32.NewProc("GlobalMemoryStatusEx")
	procCreateMutex           = kernel32.NewProc("CreateMutexW")
	procGetModuleHandle       = kernel32.NewProc("GetModuleHandleW")

	ntdll         = dll("ntdll.dll")
	procNtQuery   = ntdll.NewProc("NtQuerySystemInformation")
	procNtSuspend = ntdll.NewProc("NtSuspendProcess")
	procNtResume  = ntdll.NewProc("NtResumeProcess")
	sysDir        = systemDir()
	windowsNT     = ntWindowsDir()
)

// dll nạp thư viện bằng đường dẫn tuyệt đối trong System32, để DLL giả đặt cạnh S-ware.exe
// (thường là thư mục tải về) không được nạp thay.
func dll(name string) *syscall.LazyDLL { return syscall.NewLazyDLL(sysDir + `\` + name) }

// run chạy một công cụ có sẵn trong System32 và trả về những gì nó in ra. Dùng đường dẫn tuyệt đối và môi trường sạch, vì biến
// môi trường của người dùng có thể đã bị sửa để trỏ sang chỗ khác.
func run(limit time.Duration, name string, args ...string) ([]byte, error) {
	const noWindow = 0x08000000
	ctx, stop := context.WithTimeout(context.Background(), limit)
	defer stop()
	cmd := exec.CommandContext(ctx, sysDir+`\`+name, args...)
	cmd.Dir = sysDir
	cmd.Env = []string{"SystemRoot=" + filepath.Dir(sysDir), "PATH=" + sysDir, "WSL_UTF8=1"}
	cmd.SysProcAttr = &syscall.SysProcAttr{HideWindow: true, CreationFlags: noWindow}
	return cmd.Output()
}

func systemDir() string {
	buf := make([]uint16, 300)
	n, _, _ := procGetSystemDirectory.Call(uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)))
	if n == 0 || int(n) >= len(buf) {
		panic("không hỏi được thư mục hệ thống của Windows")
	}
	return syscall.UTF16ToString(buf[:n])
}

// Harden chặn các DLL mà Windows tự nạp kèm khỏi thư mục chứa S-ware.exe. Gọi đầu tiên trong main.
func Harden() {
	const searchSystem32 = 0x800
	if procSetDefaultDirectories.Find() == nil {
		procSetDefaultDirectories.Call(searchSystem32)
	}
}

// ntWindowsDir trả về thư mục Windows dạng \Device\HarddiskVolume3\Windows.
//
// Không dùng C:\Windows: người dùng thường gán lại được ổ C: trong phiên của mình, khi đó
// một thư mục giả sẽ hiện thành C:\Windows. Liên kết \SystemRoot do nhân tạo nên không sửa được.
func ntWindowsDir() string {
	const (
		backupSemantics = 0x02000000 // cần có để mở thư mục
		volumeNameNT    = 2
	)
	name, _ := syscall.UTF16PtrFromString(`\\?\GLOBALROOT\SystemRoot`)
	h, err := syscall.CreateFile(name, 0, syscall.FILE_SHARE_READ|syscall.FILE_SHARE_WRITE|syscall.FILE_SHARE_DELETE,
		nil, syscall.OPEN_EXISTING, backupSemantics, 0)
	if err != nil {
		return ""
	}
	defer syscall.CloseHandle(h)
	buf := make([]uint16, 600)
	n, _, _ := procGetFinalPath.Call(uintptr(h), uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)), volumeNameNT)
	if n == 0 || int(n) >= len(buf) {
		return ""
	}
	return syscall.UTF16ToString(buf[:n])
}

// Thư mục con của Windows mà người dùng thường không ghi được. Không lấy cả C:\Windows,
// vì bên trong có những chỗ ai cũng ghi được như Temp và Tasks.
var (
	exactDirs = []string{``, `\System32`, `\SysWOW64`, `\System32\wbem`, `\System32\oobe`, `\System32\OpenSSH`, `\SysWOW64\wbem`,
		`\servicing`, `\System32\spool\drivers\x64\3`, `\Microsoft.NET\Framework64\v3.0\WPF`, `\Microsoft.NET\Framework\v3.0\WPF`,
		`\Microsoft.NET\Framework64\v4.0.30319`, `\Microsoft.NET\Framework\v4.0.30319`}
	treeDirs = []string{`\SystemApps\`, `\ImmersiveControlPanel\`, `\WinSxS\`, `\System32\DriverStore\FileRepository\`}
)

// winDir là thư mục Windows. Windows trả về "system32" hay "System32" tùy máy, nên cắt theo dấu \.
func winDir() string { return filepath.Dir(sysDir) }

// inSystem cho biết file có nằm trong thư mục được Windows bảo vệ không. Không xác định được
// thư mục Windows thì trả về false: thà ghi thiếu còn hơn nhận nhầm file giả.
func inSystem(root, ntPath string) bool {
	if root == "" || len(ntPath) <= len(root) || !strings.EqualFold(ntPath[:len(root)], root) || ntPath[len(root)] != '\\' {
		return false
	}
	rest := ntPath[len(root):]
	dir := rest[:strings.LastIndexByte(rest, '\\')]
	for _, d := range exactDirs {
		if strings.EqualFold(dir, d) {
			return true
		}
	}
	for _, d := range treeDirs {
		if len(rest) > len(d) && strings.EqualFold(rest[:len(d)], d) {
			return true
		}
	}
	return false
}

// drives đổi đường dẫn thiết bị thành đường dẫn có tên ổ, chỉ để hiển thị.
type drives struct {
	letter map[string]string // thiết bị viết thường -> "C:"
	root   map[string]string // "C:" -> thiết bị
}

func (d *drives) load() {
	d.letter, d.root = map[string]string{}, map[string]string{}
	mask, _, _ := procGetLogicalDrives.Call()
	buf := make([]uint16, 1024)
	for i := range 26 {
		if mask&(1<<i) == 0 {
			continue
		}
		name := string(rune('A'+i)) + ":"
		p, _ := syscall.UTF16PtrFromString(name)
		n, _, _ := procQueryDosDevice.Call(uintptr(unsafe.Pointer(p)), uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)))
		if n == 0 {
			continue
		}
		d.add(name, syscall.UTF16ToString(buf[:n]))
	}
}

// add chỉ nhận ổ trỏ thẳng tới một thiết bị. Ổ do lệnh subst tạo ra trỏ vào giữa một thư mục
// và có thể dùng để dựng đường dẫn giả.
func (d *drives) add(letter, target string) {
	if rest, ok := strings.CutPrefix(target, `\Device\`); ok && rest != "" && !strings.Contains(rest, `\`) {
		d.letter[strings.ToLower(target)] = letter
		d.root[strings.ToUpper(letter)] = target
	}
}

func (d *drives) dos(ntPath string) string {
	const device, mup = `\Device\`, `\Device\Mup\`
	if rest, ok := strings.CutPrefix(ntPath, mup); ok {
		return `\\` + rest
	}
	rest, ok := strings.CutPrefix(ntPath, device)
	if !ok {
		return ntPath
	}
	cut := strings.IndexByte(rest, '\\')
	if cut < 0 {
		return ntPath
	}
	if l := d.letter[strings.ToLower(ntPath[:len(device)+cut])]; l != "" {
		return l + rest[cut:]
	}
	return ntPath
}
