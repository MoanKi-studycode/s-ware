package win

import (
	"context"
	"encoding/binary"
	"errors"
	"io/fs"
	"os"
	"path/filepath"
	"runtime"
	"slices"
	"strings"
	"syscall"
	"time"
	"unsafe"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// Phần này xóa file nên được viết theo hướng thà bỏ sót còn hơn xóa nhầm:
//   - chỉ đụng tới vài thư mục mà Windows và trình duyệt dùng để chứa đồ tạm, lấy đường dẫn từ Windows chứ không nhận từ trang;
//   - mở thư mục gốc bằng os.Root, nên liên kết trỏ ra ngoài không dẫn việc xóa đi chỗ khác được;
//   - một thư mục con chỉ bị xóa khi mọi thứ trong nó đều cũ và không file nào đang mở.

var (
	procBinQuery = shell32.NewProc("SHQueryRecycleBinW")
	procBinEmpty = shell32.NewProc("SHEmptyRecycleBinW")
	procFileOp   = shell32.NewProc("SHFileOperationW")

	folderLocalLow    = syscall.GUID{Data1: 0xA520A1A4, Data2: 0x1780, Data3: 0x4FF6, Data4: [8]byte{0xBD, 0x18, 0x16, 0x73, 0x43, 0xC5, 0xAF, 0x16}}
	folderDownloads   = syscall.GUID{Data1: 0x374DE290, Data2: 0x123F, Data3: 0x4565, Data4: [8]byte{0x91, 0x64, 0x39, 0xC4, 0x92, 0x5E, 0x46, 0x7B}}
	folderDesktop     = syscall.GUID{Data1: 0xB4BFCC3A, Data2: 0xDB2C, Data3: 0x424C, Data4: [8]byte{0xB0, 0x29, 0x7F, 0xE9, 0x9A, 0x87, 0xC6, 0x41}}
	folderPublic      = syscall.GUID{Data1: 0xDFDF76A2, Data2: 0xC82A, Data3: 0x4D63, Data4: [8]byte{0x90, 0x6A, 0x56, 0x44, 0xAC, 0x45, 0x73, 0x85}}
	folderProgramData = syscall.GUID{Data1: 0x62AB5D82, Data2: 0xFDC1, Data3: 0x4DC3, Data4: [8]byte{0xA9, 0xDD, 0x07, 0x0D, 0x1D, 0x49, 0x5D, 0x97}}
)

// binInfo là SHQUERYRBINFO.
type binInfo struct {
	size         uint32
	bytes, count int64
}

// fileOp là SHFILEOPSTRUCTW.
type fileOp struct {
	hwnd     uintptr
	do       uint32
	from, to *uint16
	flags    uint16
	aborted  int32
	names    uintptr
	title    *uint16
}

const (
	day      = 24 * time.Hour
	tempAge  = 7 * day // bằng Disk Cleanup của Windows
	cacheAge = 30 * day
)

// dump là một thư mục chứa đồ thừa.
type dump struct {
	kind, dir string
	age       time.Duration // phải cũ chừng này mới được xóa
	exe       string        // trình duyệt sở hữu; nó đang mở thì để yên
	name      string
}

// dumps liệt kê các chỗ chứa đồ thừa đang có trên máy.
func dumps(local, low string) []dump {
	if local == "" {
		return nil
	}
	out := []dump{
		{kind: "temp", dir: local + `\Temp`, age: tempAge},
		{kind: "crash", dir: local + `\CrashDumps`, age: tempAge},
		{kind: "crash", dir: local + `\Microsoft\Windows\WER\ReportArchive`, age: tempAge},
		{kind: "crash", dir: local + `\Microsoft\Windows\WER\ReportQueue`, age: tempAge},
	}
	for _, d := range []string{`\D3DSCache`, `\NVIDIA\DXCache`, `\NVIDIA\GLCache`, `\AMD\DxCache`, `\AMD\DxcCache`, `\AMD\VkCache`, `\AMD\GLCache`} {
		out = append(out, dump{kind: "shader", dir: local + d, age: cacheAge})
	}
	if low != "" {
		for _, d := range []string{`\NVIDIA\PerDriverVersion\DXCache`, `\Intel\ShaderCache`, `\AMD\DxCache`} {
			out = append(out, dump{kind: "shader", dir: low + d, age: cacheAge})
		}
	}
	for _, b := range []struct{ name, exe, dir string }{
		{"Google Chrome", "chrome.exe", `\Google\Chrome\User Data`}, {"Microsoft Edge", "msedge.exe", `\Microsoft\Edge\User Data`},
		{"Brave", "brave.exe", `\BraveSoftware\Brave-Browser\User Data`}, {"Cốc Cốc", "browser.exe", `\CocCoc\Browser\User Data`},
	} {
		profiles, _ := os.ReadDir(local + b.dir)
		for _, p := range profiles {
			if !p.IsDir() || odd(p) {
				continue
			}
			// Chỉ có bộ nhớ đệm. Cookie, mật khẩu, lịch sử và dữ liệu của trang web nằm ở thư mục khác.
			for _, c := range []string{`\Cache\Cache_Data`, `\Code Cache\js`, `\Code Cache\wasm`, `\GPUCache`} {
				out = append(out, dump{kind: "browser", dir: local + b.dir + `\` + p.Name() + c, exe: b.exe, name: b.name})
			}
		}
	}
	profiles, _ := os.ReadDir(local + `\Mozilla\Firefox\Profiles`)
	for _, p := range profiles {
		if p.IsDir() && !odd(p) {
			out = append(out, dump{kind: "browser", dir: local + `\Mozilla\Firefox\Profiles\` + p.Name() + `\cache2\entries`, exe: "firefox.exe", name: "Mozilla Firefox"})
		}
	}
	return out
}

// odd nhận ra liên kết, điểm nối thư mục và file chỉ có trên mạng.
func odd(d fs.DirEntry) bool { return d.Type()&(fs.ModeSymlink|fs.ModeIrregular) != 0 }

// heap là một file, hoặc một thư mục cùng mọi thứ bên trong, nằm ngay dưới dump. Xóa cả heap hoặc để nguyên cả heap, vì chương
// trình đang chạy từ thư mục tạm mà mất vài file thì hỏng.
type heap struct {
	files, dirs []string
	sizes       []uint64
	bytes       uint64
	newest      time.Time
	whole       bool // đã xem được hết và không có liên kết nào
}

func gatherHeap(ctx context.Context, root *os.Root, name string) heap {
	h := heap{whole: true}
	fs.WalkDir(root.FS(), name, func(path string, d fs.DirEntry, err error) error {
		if ctx.Err() != nil {
			h.whole = false
			return fs.SkipAll
		}
		if err != nil || odd(d) {
			h.whole = false
			return fs.SkipAll
		}
		st, err := d.Info()
		if err != nil {
			h.whole = false
			return fs.SkipAll
		}
		if t := st.ModTime(); t.After(h.newest) {
			h.newest = t
		}
		// Bộ cài giải nén ra file mang ngày sửa rất cũ, nên phải xét cả lúc file được tạo trên máy này.
		if a, ok := st.Sys().(*syscall.Win32FileAttributeData); ok {
			if t := time.Unix(0, a.CreationTime.Nanoseconds()); t.After(h.newest) {
				h.newest = t
			}
		}
		if d.IsDir() {
			h.dirs = append(h.dirs, path)
			return nil
		}
		h.files, h.sizes, h.bytes = append(h.files, path), append(h.sizes, uint64(st.Size())), h.bytes+uint64(st.Size())
		return nil
	})
	return h
}

// eachHeap mở một dump và duyệt từng heap. Bản thân dump là liên kết thì bỏ qua.
func eachHeap(ctx context.Context, d dump, do func(*os.Root, heap)) error {
	st, err := os.Lstat(d.dir)
	if err != nil || !st.IsDir() || st.Mode()&(fs.ModeSymlink|fs.ModeIrregular) != 0 {
		return nil
	}
	root, err := os.OpenRoot(d.dir)
	if err != nil {
		return nil
	}
	defer root.Close()
	list, err := os.ReadDir(d.dir)
	if err != nil {
		return nil
	}
	for _, e := range list {
		if err := ctx.Err(); err != nil {
			return err
		}
		if !odd(e) {
			do(root, gatherHeap(ctx, root, e.Name()))
		}
	}
	return nil
}

// running cho biết có tiến trình nào mang tên file này không.
func (m *Machine) running(exe string) bool {
	m.mu.Lock()
	defer m.mu.Unlock()
	for _, i := range m.known {
		if strings.EqualFold(i.name, exe) {
			return true
		}
	}
	return false
}

func (m *Machine) Junk(ctx context.Context, seen func(int)) ([]model.Junk, error) {
	low := belowNormal()
	defer low()
	kinds := []string{"temp", "crash", "shader", "browser", "bin"}
	out := make([]model.Junk, len(kinds))
	for i, k := range kinds {
		out[i].Kind = k
	}
	total := 0
	for _, d := range dumps(folder(folderLocal), folder(folderLocalLow)) {
		x := &out[slices.Index(kinds, d.kind)]
		open := d.exe != "" && m.running(d.exe)
		if open {
			if _, err := os.Lstat(d.dir); err == nil && !slices.Contains(x.Open, d.name) {
				x.Open = append(x.Open, d.name)
			}
			continue
		}
		err := eachHeap(ctx, d, func(_ *os.Root, h heap) {
			total += len(h.files)
			seen(total)
			if !h.whole || time.Since(h.newest) < d.age {
				x.Kept += h.bytes
				return
			}
			x.Bytes, x.Files = x.Bytes+h.bytes, x.Files+len(h.files)
		})
		if err != nil {
			return nil, err
		}
	}
	bin := &out[len(out)-1]
	bin.Bytes, bin.Files = binSize()
	return out, nil
}

func binSize() (uint64, int) {
	q := binInfo{}
	q.size = uint32(unsafe.Sizeof(q))
	if r, _, _ := procBinQuery.Call(0, uintptr(unsafe.Pointer(&q))); r != 0 {
		return 0, 0
	}
	return uint64(q.bytes), int(q.count)
}

func (m *Machine) Clean(ctx context.Context, kinds []string) (uint64, error) {
	low := belowNormal()
	defer low()
	freed := uint64(0)
	for _, d := range dumps(folder(folderLocal), folder(folderLocalLow)) {
		if !slices.Contains(kinds, d.kind) || d.exe != "" && m.running(d.exe) {
			continue
		}
		n, err := sweep(ctx, d)
		if freed += n; err != nil {
			return freed, err
		}
	}
	if slices.Contains(kinds, "bin") {
		const noConfirm, noProgress, noSound = 1, 2, 4
		before, _ := binSize()
		err := withCOM(func() error {
			r, _, _ := procBinEmpty.Call(0, 0, noConfirm|noProgress|noSound)
			return check(r)
		})
		after, _ := binSize()
		if after < before {
			freed += before - after
		} else if err != nil && before > 0 {
			return freed, err
		}
	}
	return freed, nil
}

// sweep xóa các heap đã đủ cũ trong một dump.
func sweep(ctx context.Context, d dump) (freed uint64, err error) {
	err = eachHeap(ctx, d, func(root *os.Root, h heap) {
		if !h.whole || time.Since(h.newest) < d.age {
			return
		}
		for _, f := range h.files {
			if inUse(filepath.Join(d.dir, filepath.FromSlash(f))) {
				return
			}
		}
		for i, f := range h.files {
			if root.Remove(f) == nil {
				freed += h.sizes[i]
			}
		}
		// Từ trong ra ngoài. Remove chỉ xóa được thư mục rỗng, nên file vừa được thêm vào không mất theo.
		for _, dir := range slices.Backward(h.dirs) {
			root.Remove(dir)
		}
	})
	return freed, err
}

// inUse thử mở file mà không cho ai dùng chung. Thư viện đang được nạp hoặc file đang mở ở bất kỳ đâu đều làm phép thử này hỏng.
func inUse(path string) bool {
	const remove = 0x00010000 // DELETE
	h, err := syscall.CreateFile(wide(`\\?\`+path), syscall.GENERIC_READ|syscall.GENERIC_WRITE|remove, 0, nil, syscall.OPEN_EXISTING, syscall.FILE_FLAG_OPEN_REPARSE_POINT, 0)
	if err == nil {
		syscall.CloseHandle(h)
		return false
	}
	return !errors.Is(err, syscall.ERROR_ACCESS_DENIED) // file chỉ đọc: không phải đang mở, bước xóa sẽ tự biết
}

// belowNormal hạ mức ưu tiên của luồng đang chạy, để quét ổ đĩa không làm khựng thứ người dùng đang mở.
func belowNormal() (restore func()) {
	const low, normal, currentThread = -1, 0, ^uintptr(1)
	runtime.LockOSThread()
	n := low
	procThreadPriority.Call(currentThread, uintptr(n))
	return func() {
		procThreadPriority.Call(currentThread, normal)
		runtime.UnlockOSThread()
	}
}

// ---- Truy quét ----

// spot là một thư mục mà người dùng thường ghi được, nơi mã độc hay đặt mình vào vì không cần quyền quản trị.
type spot struct {
	dir   string
	depth int
	lair  bool // phần mềm bình thường không đặt file chạy ngay tại đây
	docs  bool // có thể chứa file tải về, nên xem cả file đội lốt tài liệu
}

var (
	programs = map[string]bool{".exe": true, ".scr": true, ".com": true, ".pif": true, ".cpl": true}
	scripts  = map[string]bool{".bat": true, ".cmd": true, ".js": true, ".vbs": true}
	// Không có .tmp, .dat hay .log: nhiều bộ cài thật (như Inno Setup) chạy từ file .tmp.
	papers = map[string]bool{".pdf": true, ".doc": true, ".docx": true, ".xls": true, ".xlsx": true, ".jpg": true, ".jpeg": true, ".png": true, ".gif": true, ".txt": true, ".mp4": true, ".mp3": true, ".zip": true, ".rar": true}
)

func spots() []spot {
	local := folder(folderLocal)
	out := []spot{
		{local, 3, true, false}, {local + `\Temp`, 3, false, true}, {folder(folderRoaming), 3, true, false}, {folder(folderLocalLow), 3, true, false},
		{folder(folderProgramData), 3, true, false}, {folder(folderPublic), 4, true, true}, {folder(folderDownloads), 3, false, true},
		{folder(folderDesktop), 2, false, true}, {folder(folderProfile), 1, true, true}, {folder(folderStartup), 1, false, true}, {folder(folderCommonStartup), 1, false, true},
	}
	return slices.DeleteFunc(out, func(s spot) bool { return len(s.dir) < 4 || s.dir[1] != ':' })
}

func (m *Machine) Hunt(ctx context.Context, seen func(int)) ([]model.Stray, error) {
	low := belowNormal()
	defer low()
	p, total := newPaths(), 0
	var out []model.Stray
	done := map[string]bool{}
	for _, s := range spots() {
		if onNetwork(p.drv.nt(s.dir)) {
			continue
		}
		err := huntIn(ctx, s, func(x model.Stray) {
			key := strings.ToLower(x.Path)
			if done[key] { // Temp nằm trong Local nên một file có thể gặp hai lần
				return
			}
			done[key] = true
			nt := p.drv.nt(x.Path)
			if nt == "" {
				return
			}
			m.files.mu.Lock()
			var old *model.FileInfo
			if e := m.files.info[strings.ToLower(nt)]; e != nil {
				old = e.info
			}
			m.files.mu.Unlock()
			x.File = inspect(nt, old)
			out = append(out, x)
		}, func() { total++; seen(total) })
		if err != nil {
			return nil, err
		}
	}
	return out, nil
}

func huntIn(ctx context.Context, s spot, found func(model.Stray), saw func()) error {
	return filepath.WalkDir(s.dir, func(path string, d fs.DirEntry, err error) error {
		if ctx.Err() != nil {
			return ctx.Err()
		}
		if err != nil || path == s.dir {
			return nil
		}
		rel := strings.Count(path[len(s.dir):], `\`)
		if d.IsDir() || odd(d) {
			if d.IsDir() && (odd(d) || rel >= s.depth) {
				return fs.SkipDir
			}
			return nil
		}
		saw()
		ext := strings.ToLower(filepath.Ext(path))
		posing := false
		switch {
		case programs[ext]:
		case scripts[ext] && papers[strings.ToLower(filepath.Ext(strings.TrimRight(strings.TrimSuffix(path, filepath.Ext(path)), " ")))]:
		case s.docs && papers[ext]:
			posing = true
		default:
			return nil
		}
		st, err := d.Info()
		if err != nil {
			return nil
		}
		x := model.Stray{Path: path, Lair: s.lair && rel == 1, Posing: posing}
		if a, ok := st.Sys().(*syscall.Win32FileAttributeData); ok {
			const hidden, onlyOnline = 0x2, 0x1000 | 0x40000 | 0x400000
			if a.FileAttributes&onlyOnline != 0 {
				return nil // đọc file này là bắt OneDrive tải nó về
			}
			x.Hidden = a.FileAttributes&hidden != 0
		}
		if posing && !isProgram(path) {
			return nil
		}
		found(x)
		return nil
	})
}

// isProgram đọc phần đầu file. Chỉ hai chữ "MZ" thì chưa đủ, vì một file chữ cũng có thể bắt đầu như vậy.
func isProgram(path string) bool {
	f, err := os.Open(path)
	if err != nil {
		return false
	}
	defer f.Close()
	b := make([]byte, 64)
	if n, _ := f.ReadAt(b, 0); n < len(b) || b[0] != 'M' || b[1] != 'Z' {
		return false
	}
	at := int64(binary.LittleEndian.Uint32(b[60:]))
	n, _ := f.ReadAt(b[:4], at)
	return n == 4 && string(b[:4]) == "PE\x00\x00"
}

// Trash chuyển file vào Thùng rác.
func (m *Machine) Trash(x model.Stray) error {
	st, err := os.Lstat(x.Path)
	if err != nil || !st.Mode().IsRegular() {
		return model.ErrGone
	}
	if x.File == nil || st.Size() != x.File.Size || st.ModTime().UnixMilli() != x.File.Modified {
		return model.ErrChanged // không còn là file người dùng đã xem
	}
	m.mu.Lock()
	for _, i := range m.known {
		if strings.EqualFold(i.path, x.Path) {
			m.mu.Unlock()
			return model.ErrInUse // Windows vẫn chuyển được file đang chạy, nhưng chương trình thì chạy tiếp
		}
	}
	m.mu.Unlock()
	const del, silent, noConfirm, undo, noErrors, warnIfLost = 3, 0x4, 0x10, 0x40, 0x400, 0x4000
	from := append(syscall.StringToUTF16(x.Path), 0) // danh sách kết thúc bằng hai ký tự NUL
	op := fileOp{do: del, from: &from[0], flags: silent | noConfirm | undo | noErrors | warnIfLost}
	var code uintptr
	withCOM(func() error {
		code, _, _ = procFileOp.Call(uintptr(unsafe.Pointer(&op)))
		return nil
	})
	_, err = os.Lstat(x.Path)
	switch {
	case errors.Is(err, fs.ErrNotExist):
		return nil
	case op.aborted != 0:
		return model.ErrDeclined
	case code == 0x20:
		return model.ErrInUse
	}
	return model.ErrDenied
}

// Settings mở trang của Windows. Địa chỉ cố định trong mã nên không ai chèn thêm được gì.
func (m *Machine) Settings(page string) error {
	url := map[string]string{"storage": "ms-settings:storagesense", "defender": "windowsdefender://threat/"}[page]
	if url == "" {
		return model.ErrGone
	}
	const showNormal = 1
	if r, _, e := procShellExecute.Call(0, uintptr(unsafe.Pointer(wide("open"))), uintptr(unsafe.Pointer(wide(url))), 0, 0, showNormal); r <= 32 {
		return e
	}
	return nil
}
