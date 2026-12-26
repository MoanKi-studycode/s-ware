package win

import (
	"crypto/rand"
	"encoding/base64"
	"encoding/binary"
	"encoding/json"
	"errors"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strings"
	"syscall"
	"time"
	"unsafe"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// S-ware nằm trong một thư mục mà chỉ quản trị viên ghi được, dù người dùng chọn cài ở đâu. Nếu không thì mã độc
// thường cũng thay được file, rồi chờ người dùng cấp quyền quản trị cho bản giả.

var (
	procRegDeleteTree = advapi32.NewProc("RegDeleteTreeW")
	procSDFromText    = advapi32.NewProc("ConvertStringSecurityDescriptorToSecurityDescriptorW")
	procMoveFileEx    = kernel32.NewProc("MoveFileExW")
	procDriveType     = kernel32.NewProc("GetDriveTypeW")
	procVolumeInfo    = kernel32.NewProc("GetVolumeInformationW")
	procDiskFree      = kernel32.NewProc("GetDiskFreeSpaceExW")
	procForeground    = user32.NewProc("GetForegroundWindow")
	procShellItem     = shell32.NewProc("SHCreateItemFromParsingName")

	clsidShellLink = syscall.GUID{Data1: 0x00021401, Data4: [8]byte{0xC0, 0, 0, 0, 0, 0, 0, 0x46}}
	iidShellLink   = syscall.GUID{Data1: 0x000214F9, Data4: [8]byte{0xC0, 0, 0, 0, 0, 0, 0, 0x46}}
	iidPersistFile = syscall.GUID{Data1: 0x0000010B, Data4: [8]byte{0xC0, 0, 0, 0, 0, 0, 0, 0x46}}

	clsidFolderPicker = syscall.GUID{Data1: 0xDC1C5A9C, Data2: 0xE88A, Data3: 0x4DDE, Data4: [8]byte{0xA5, 0xA1, 0x60, 0xF8, 0x2A, 0x20, 0xAE, 0xF7}}
	iidFolderPicker   = syscall.GUID{Data1: 0xD57C7288, Data2: 0xD4AD, Data3: 0x4768, Data4: [8]byte{0xBE, 0x02, 0x9D, 0x96, 0x95, 0x32, 0xD9, 0x60}}
	iidShellItem      = syscall.GUID{Data1: 0x43826D1E, Data2: 0xE718, Data3: 0x42EE, Data4: [8]byte{0xBC, 0x55, 0xA1, 0xE2, 0x61, 0xC3, 0x7B, 0xFE}}

	folderPublicDesktop  = syscall.GUID{Data1: 0xC4AA340D, Data2: 0xF20F, Data3: 0x4863, Data4: [8]byte{0xAF, 0xEF, 0xF8, 0x7E, 0xF2, 0xE6, 0xBA, 0x25}}
	folderCommonPrograms = syscall.GUID{Data1: 0x0139D44E, Data2: 0x6AFE, Data3: 0x49F2, Data4: [8]byte{0x86, 0x90, 0x3D, 0xAF, 0xCA, 0xE6, 0xFF, 0xB8}}
)

const (
	uninstallKey = `SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\S-ware`
	exeName      = "S-ware.exe"

	// Việc của tiến trình có quyền quản trị, đi qua cùng tham số với RunJob. Dấu chấm than không có trong
	// base64 nên không lẫn với danh sách thay đổi. Sau dấu hai chấm là installJob.
	jobInstall, jobUninstall, jobClean = "!cai-dat:", "!go-bo:", "!don:"

	// UninstallFlag là tham số mà Windows Settings dùng khi người dùng bấm gỡ cài đặt.
	UninstallFlag = "go-bo"
)

type installJob struct {
	Dir     string
	Desktop bool `json:",omitempty"`
}

func (j installJob) arg(job string) string {
	b, _ := json.Marshal(j)
	return job + base64.RawURLEncoding.EncodeToString(b)
}

// InstalledDir là nơi S-ware đang được cài, rỗng nếu chưa cài. Đọc từ HKLM, nơi chỉ quản trị viên ghi được.
func InstalledDir() string { return uninstallInfo("InstallLocation") }

// InstalledVersion là phiên bản đã cài, rỗng nếu chưa cài.
func InstalledVersion() string { return uninstallInfo("DisplayVersion") }

func uninstallInfo(name string) string {
	k, ok := openKey(syscall.HKEY_LOCAL_MACHINE, uninstallKey)
	if !ok {
		return ""
	}
	defer k.close()
	return k.text(name)
}

// Installed cho biết bản đang chạy có phải bản đã cài không.
func Installed() bool {
	exe, err := os.Executable()
	return err == nil && InstalledDir() != "" && strings.EqualFold(filepath.Dir(exe), InstalledDir())
}

func programFiles() string {
	k, ok := openKey(syscall.HKEY_LOCAL_MACHINE, `SOFTWARE\Microsoft\Windows\CurrentVersion`)
	if !ok {
		return ""
	}
	defer k.close()
	return k.text("ProgramFilesDir")
}

// cleanTarget đổi chữ người dùng nhập thành thư mục của S-ware. Luôn là một thư mục riêng tên S-ware, vì bộ
// cài khóa quyền ghi của nó và gỡ cài đặt sẽ xóa nó.
func cleanTarget(text string) (dir string, ok bool) {
	text = strings.Trim(strings.TrimSpace(text), `"`)
	if len(text) < 3 || len(text) > 180 || !strings.ContainsAny(text[:1], "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz") ||
		text[1] != ':' || (text[2] != '\\' && text[2] != '/') || strings.ContainsAny(text[2:], `<>:"|?*`) {
		return "", false
	}
	for _, c := range text {
		if c < ' ' {
			return "", false
		}
	}
	dir = filepath.Clean(text)
	for _, part := range strings.Split(dir[3:], `\`) { // Windows tự bỏ dấu chấm và dấu cách ở cuối tên
		if strings.TrimRight(part, ". ") != part {
			return "", false
		}
	}
	if !strings.EqualFold(filepath.Base(dir), "S-ware") {
		dir = filepath.Join(dir, "S-ware")
	}
	return dir, true
}

func within(dir, parent string) bool {
	return parent != "" && len(dir) > len(parent) && strings.EqualFold(dir[:len(parent)], parent) && dir[len(parent)] == '\\'
}

// CheckTarget xét thư mục mà không thay đổi gì. Chữ rỗng thì lấy nơi đã cài, hoặc Program Files.
func CheckTarget(text string) model.InstallTarget {
	const fixed, keepsACL = 3, 0x8
	if text == "" {
		if text = InstalledDir(); text == "" {
			text = programFiles()
		}
	}
	dir, ok := cleanTarget(text)
	if !ok {
		return model.InstallTarget{Dir: text, Problem: "path"}
	}
	t := model.InstallTarget{Dir: dir, Weak: !within(dir, programFiles())}
	root := wide(dir[:3])
	kind, _, _ := procDriveType.Call(uintptr(unsafe.Pointer(root)))
	var flags uint32
	found, _, _ := procVolumeInfo.Call(uintptr(unsafe.Pointer(root)), 0, 0, 0, 0, uintptr(unsafe.Pointer(&flags)), 0, 0)
	procDiskFree.Call(uintptr(unsafe.Pointer(root)), uintptr(unsafe.Pointer(&t.Free)), 0, 0)
	switch {
	case kind != fixed || found == 0:
		t.Problem = "drive"
	case flags&keepsACL == 0:
		t.Problem = "format"
	case within(dir, winDir()):
		t.Problem = "windows"
	case t.Free < 50<<20:
		t.Problem = "space"
	case !vacant(dir, strings.EqualFold(dir, InstalledDir())):
		t.Problem = "taken"
	}
	return t
}

// vacant cho biết ở dir chưa có gì ngoài S-ware cũ, nếu ours. Thư mục còn file lạ thì không cài: Windows nạp DLL
// nằm cạnh chương trình, nên một DLL đặt sẵn ở đó sẽ chạy cùng S-ware.
func vacant(dir string, ours bool) bool {
	st, err := os.Lstat(dir)
	if errors.Is(err, os.ErrNotExist) {
		return true
	}
	if err != nil || !st.IsDir() {
		return false
	}
	list, err := os.ReadDir(dir)
	for _, e := range list {
		if !ours || !strings.EqualFold(e.Name(), exeName) {
			return false
		}
	}
	return err == nil
}

// Setup nối bộ cài với giao diện của nó.
type Setup struct{}

func (Setup) Check(dir string) model.InstallTarget     { return CheckTarget(dir) }
func (Setup) Pick(title, start string) (string, error) { return PickFolder(title, start) }
func (Setup) Install(dir string, desktop bool) error   { return Install(dir, desktop) }
func (Setup) Open() error                              { return OpenInstalled() }
func (Setup) Installed() (dir, version string, desktop bool) {
	_, err := os.Stat(desktopLink())
	return InstalledDir(), InstalledVersion(), err == nil
}

// Install cài chính file đang chạy vào dir.
func Install(dir string, desktop bool) error {
	return asAdmin(installJob{Dir: dir, Desktop: desktop}.arg(jobInstall))
}

// OpenInstalled mở bản đã cài bằng quyền của người dùng, không phải quyền quản trị.
func OpenInstalled() error {
	dir := InstalledDir()
	if dir == "" {
		return model.ErrGone
	}
	cmd := exec.Command(filepath.Join(dir, exeName))
	cmd.Dir = sysDir
	if err := cmd.Start(); err != nil {
		return err
	}
	return cmd.Process.Release()
}

// Uninstall gỡ bản đã cài. Dữ liệu trong DataDir được giữ, vì nhật ký ở đó là đường duy nhất để biết đã đổi gì.
func Uninstall() error { return asAdmin(installJob{}.arg(jobUninstall)) }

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
func runInstallJob(arg, version string) int {
	name, rest, _ := strings.Cut(arg, ":")
	var job installJob
	b, err := base64.RawURLEncoding.DecodeString(rest)
	if err != nil || json.Unmarshal(b, &job) != nil {
		return exitCode(0, model.ErrGone)
	}
	if !isElevated() {
		return exitCode(0, model.ErrDenied)
	}
	switch name + ":" {
	case jobInstall:
		if err = closeOther(); err == nil {
			err = install(job, version)
		}
	case jobUninstall:
		if err = closeOther(); err == nil {
			err = uninstall()
		}
	case jobClean:
		clean(job.Dir, 10*time.Minute)
	default:
		err = model.ErrGone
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

// lockedDir là quyền của thư mục S-ware: Windows và quản trị viên được sửa, người khác chỉ đọc và chạy. Không
// nhận quyền từ thư mục mẹ, vì ngoài Program Files thì thư mục mẹ thường cho mọi chương trình ghi vào.
const lockedDir = "O:BAD:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;BU)"

func makeLocked(dir string) error {
	const version = 1
	var sd uintptr
	if ok, _, e := procSDFromText.Call(uintptr(unsafe.Pointer(wide(lockedDir))), version, uintptr(unsafe.Pointer(&sd)), 0); ok == 0 {
		return e
	}
	defer syscall.LocalFree(syscall.Handle(sd))
	sa := syscall.SecurityAttributes{SecurityDescriptor: sd}
	sa.Length = uint32(unsafe.Sizeof(sa))
	return syscall.CreateDirectory(wide(dir), &sa)
}

func install(job installJob, version string) error {
	t := CheckTarget(job.Dir)
	if t.Problem != "" || !strings.EqualFold(t.Dir, job.Dir) {
		return model.ErrGone
	}
	dir, old := t.Dir, InstalledDir()
	src, err := os.Executable()
	if err != nil {
		return err
	}
	b, err := os.ReadFile(src)
	if err != nil {
		return err
	}
	exe := filepath.Join(dir, exeName)
	if err := os.MkdirAll(filepath.Dir(dir), 0o755); err != nil {
		return err
	}
	// Luôn tạo lại thư mục, kể cả khi cập nhật: thư mục có sẵn có thể do chương trình khác dựng lên để giữ
	// quyền ghi. Lệnh xóa thư mục chỉ làm được khi nó trống.
	if err := removeSoon(exe, 5*time.Second); err != nil {
		return err
	}
	if err := os.Remove(dir); err != nil && !errors.Is(err, os.ErrNotExist) {
		return err
	}
	if err := makeLocked(dir); err != nil {
		return err
	}
	if err := os.WriteFile(exe, b, 0o755); err != nil {
		return err
	}
	links := []string{menuLink()}
	if job.Desktop {
		links = append(links, desktopLink())
	} else if err := os.Remove(desktopLink()); err != nil && !errors.Is(err, os.ErrNotExist) {
		return err
	}
	for _, link := range links {
		if err := shortcut(link, exe, dir); err != nil {
			return err
		}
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
	if old != "" && !strings.EqualFold(old, dir) {
		clean(old, 5*time.Second)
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
func uninstall() error {
	const notFound = 2
	dir := InstalledDir()
	if dir == "" {
		return model.ErrGone
	}
	for _, link := range []string{menuLink(), desktopLink()} {
		if err := os.Remove(link); err != nil && !errors.Is(err, os.ErrNotExist) {
			return err
		}
	}
	r, _, _ := procRegDeleteTree.Call(uintptr(syscall.HKEY_LOCAL_MACHINE), uintptr(unsafe.Pointer(wide(uninstallKey))))
	if r != 0 && r != notFound {
		return failure(r)
	}
	if exe, _ := os.Executable(); !strings.EqualFold(filepath.Dir(exe), dir) {
		clean(dir, 5*time.Second)
		return nil
	}
	return cleanLater(dir)
}

// cleanLater nhờ một bản sao trong thư mục tạm của Windows xóa dir, vì chương trình không tự xóa được file mà nó
// đang chạy từ đó. Bản sao nằm trong thư mục bị khóa, để không ai thay được nó trước khi nó chạy.
func cleanLater(dir string) error {
	b, err := os.ReadFile(filepath.Join(dir, exeName))
	if err != nil {
		return err
	}
	temp := filepath.Join(winDir(), "Temp", "S-ware-"+rand.Text()[:10])
	if err := makeLocked(temp); err != nil {
		return err
	}
	exe := filepath.Join(temp, exeName)
	if err := os.WriteFile(exe, b, 0o755); err != nil {
		return err
	}
	deleteLater(exe)
	deleteLater(temp)
	cmd := exec.Command(exe, "--thuc-hien", installJob{Dir: dir}.arg(jobClean))
	cmd.Dir, cmd.Env = sysDir, []string{"SystemRoot=" + winDir()}
	if err := cmd.Start(); err != nil {
		return err
	}
	return cmd.Process.Release()
}

// clean xóa file của S-ware trong dir. Chỉ xóa thư mục khi đã trống.
func clean(dir string, patience time.Duration) {
	exe := filepath.Join(dir, exeName)
	if removeSoon(exe, patience) != nil {
		deleteLater(exe)
	}
	if err := os.Remove(dir); err != nil && !errors.Is(err, os.ErrNotExist) {
		deleteLater(dir)
	}
}

// removeSoon xóa file, chờ tối đa patience nếu bản vừa thoát còn giữ nó.
func removeSoon(path string, patience time.Duration) error {
	for end := time.Now().Add(patience); ; time.Sleep(200 * time.Millisecond) {
		err := os.Remove(path)
		if err == nil || errors.Is(err, os.ErrNotExist) {
			return nil
		}
		if time.Now().After(end) {
			return err
		}
	}
}

// deleteLater nhờ Windows xóa ở lần khởi động sau.
func deleteLater(path string) {
	const afterRestart = 4 // MOVEFILE_DELAY_UNTIL_REBOOT
	procMoveFileEx.Call(uintptr(unsafe.Pointer(wide(path))), 0, afterRestart)
}

func menuLink() string    { return filepath.Join(folder(folderCommonPrograms), "S-ware.lnk") }
func desktopLink() string { return filepath.Join(folder(folderPublicDesktop), "S-ware.lnk") }

// apartmentThread chuẩn bị luồng cho các thành phần giao diện của Windows, vốn không chạy được kiểu đa luồng.
func apartmentThread() (done func()) {
	const apartment = 2
	runtime.LockOSThread()
	r, _, _ := procCoInit.Call(0, apartment)
	return func() {
		if int32(r) >= 0 {
			procCoUninit.Call()
		}
		runtime.UnlockOSThread()
	}
}

// PickFolder mở hộp chọn thư mục của Windows, bắt đầu từ start hoặc thư mục mẹ gần nhất đang có. Trả về rỗng nếu
// người dùng bấm Hủy.
func PickFolder(title, start string) (string, error) {
	const (
		show, setOptions, setFolder, setTitle, result = 3, 9, 12, 17, 20
		pickFolders, fileSystem                       = 0x20, 0x40
		displayName, asPath                           = 5, 0x80058000
		cancelled                                     = hresult(0x800704C7)
	)
	defer apartmentThread()()
	d, err := create(&clsidFolderPicker, &iidFolderPicker)
	if err != nil {
		return "", err
	}
	defer d.release()
	if err := d.call(setOptions, pickFolders|fileSystem); err != nil {
		return "", err
	}
	d.call(setTitle, uintptr(unsafe.Pointer(wide(title))))
	for dir := start; len(dir) >= 3; dir = filepath.Dir(dir) {
		var item *object
		if r, _, _ := procShellItem.Call(uintptr(unsafe.Pointer(wide(dir))), 0, uintptr(unsafe.Pointer(&iidShellItem)), uintptr(unsafe.Pointer(&item))); r == 0 && item != nil {
			d.call(setFolder, uintptr(unsafe.Pointer(item)))
			item.release()
			break
		}
		if filepath.Dir(dir) == dir {
			break
		}
	}
	// Gắn vào cửa sổ người dùng vừa bấm, nếu không hộp thoại có thể nằm khuất phía sau.
	owner, _, _ := procForeground.Call()
	if err := d.call(show, owner); err == cancelled {
		return "", nil
	} else if err != nil {
		return "", err
	}
	item, err := d.child(result)
	if err != nil {
		return "", err
	}
	defer item.release()
	var p *uint16
	if err := item.call(displayName, asPath, uintptr(unsafe.Pointer(&p))); err != nil {
		return "", err
	}
	defer procCoTaskFree.Call(uintptr(unsafe.Pointer(p)))
	return syscall.UTF16ToString(unsafe.Slice(p, wcslen(p))), nil
}

// shortcut tạo lối tắt.
func shortcut(link, exe, dir string) error {
	const (
		query, setDescription, setDir, setTarget = 0, 7, 9, 20
		save, remember                           = 6, 1
	)
	defer apartmentThread()()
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
