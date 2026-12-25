package win

import (
	"encoding/binary"
	"os"
	"slices"
	"strings"
	"syscall"
	"time"
	"unsafe"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

var (
	procNtQueryMemory  = ntdll.NewProc("NtQueryVirtualMemory")
	procNtReadMemory   = ntdll.NewProc("NtReadVirtualMemory")
	procGetInformation = kernel32.NewProc("GetFileInformationByHandleEx")
)

// region là MEMORY_BASIC_INFORMATION bản 64 bit.
type region struct {
	base, allocation     uintptr
	protect0             uint32
	partition            uint16
	size                 uintptr
	state, protect, kind uint32
}

const (
	memImage   = 0x1000000 // vùng nhớ do Windows nạp từ một file chương trình
	memPrivate = 0x20000   // vùng nhớ do chính chương trình, hoặc chương trình khác, tự ghi vào

	accessInspect = 0x0400 | 0x0010 // PROCESS_QUERY_INFORMATION | PROCESS_VM_READ

	sideMost = 32 // đủ để giải thích, không để một chương trình làm đầy RAM của S-ware
)

// watchDeep soi từng tiến trình một lần khi nó đã chạy được vài giây, rồi thỉnh thoảng soi lại. Mỗi lượt chỉ
// làm vài tiến trình để máy không bị giật.
func (m *Machine) watchDeep() {
	for _, p := range []interface{ Find() error }{procNtQueryMemory, procNtReadMemory, procNtQueryProcess} {
		if p.Find() != nil {
			return
		}
	}
	type job struct {
		id model.ID
		nt string
	}
	const settle, again = 8 * time.Second, 15 * time.Minute
	for ; ; time.Sleep(2 * time.Second) {
		const batch = 12
		var jobs []job
		now := time.Now()
		m.mu.Lock()
		for id, i := range m.known {
			if i.locked || i.nt == "" || now.Before(i.look) || id.PID == uint32(os.Getpid()) {
				continue
			}
			if i.look.IsZero() {
				i.look = now.Add(settle)
				continue
			}
			i.look = now.Add(again)
			if jobs = append(jobs, job{id, i.nt}); len(jobs) == batch {
				break
			}
		}
		m.mu.Unlock()
		for _, j := range jobs {
			side, swapped := inspectProcess(j.id, j.nt)
			m.mu.Lock()
			if i := m.known[j.id]; i != nil {
				i.swapped = swapped
				i.side, i.sideNT = nil, side
				for _, nt := range side {
					i.side = append(i.side, model.Module{Path: m.dos(nt)})
				}
			}
			m.mu.Unlock()
		}
	}
}

// dos đổi đường dẫn để hiển thị. m.drv thuộc về luồng lấy mẫu nên không dùng chung được.
func (m *Machine) dos(nt string) string {
	d := drivesNow()
	return d.dos(nt)
}

// protected cho biết Windows có bảo vệ tiến trình này không (lsass.exe, phần mềm diệt virus, trò chơi có bản
// quyền). S-ware không đọc bộ nhớ của chúng. Không hỏi được thì coi như có.
func protected(h syscall.Handle) bool {
	const classProtection = 61
	var level uint8
	st, _, _ := procNtQueryProcess.Call(uintptr(h), classProtection, uintptr(unsafe.Pointer(&level)), 1, 0)
	return uint32(st) != 0 || level != 0
}

// inspectProcess liệt kê các DLL đáng xét và so phần đang chạy với file trên đĩa.
func inspectProcess(id model.ID, nt string) (side []string, swapped bool) {
	if strings.HasSuffix(strings.ToLower(nt), `\lsass.exe`) {
		return nil, false
	}
	// Hỏi mức bảo vệ trước, bằng quyền thấp nhất, rồi mới mở để đọc.
	h, err := openProcess(id, accessQuery)
	if err != nil {
		return nil, false
	}
	guarded := protected(h)
	syscall.CloseHandle(h)
	if guarded {
		return nil, false
	}
	if h, err = openProcess(id, accessInspect); err != nil {
		return nil, false
	}
	defer syscall.CloseHandle(h)
	if inUserFolder(nt) {
		side = sideModules(h, nt)
	}
	return side, replacedImage(h, id, nt)
}

// sideModules trả về các DLL nằm cùng thư mục với chương trình. Đó là chỗ kẻ xấu đặt DLL giả cạnh một ứng dụng
// có chữ ký, để ứng dụng nạp nhầm. Hỏi thẳng bản đồ bộ nhớ thay vì danh sách DLL, vì danh sách đó sửa được.
func sideModules(h syscall.Handle, nt string) []string {
	dir := strings.ToLower(folderOf(nt))
	var out []string
	name := make([]byte, 16+2*1024)
	last := uintptr(0)
	var r region
	for at := uintptr(0); ; at = r.base + r.size {
		if st, _, _ := procNtQueryMemory.Call(uintptr(h), at, 0, uintptr(unsafe.Pointer(&r)), unsafe.Sizeof(r), 0); uint32(st) != 0 || r.base+r.size <= at {
			return out
		}
		if r.kind != memImage || r.allocation == last {
			continue
		}
		last = r.allocation
		file := mappedFile(h, r.allocation, name)
		if file == "" || strings.EqualFold(file, nt) || strings.ToLower(folderOf(file)) != dir || slices.Contains(out, file) {
			continue
		}
		if out = append(out, file); len(out) == sideMost {
			return out
		}
	}
}

func folderOf(path string) string { return path[:strings.LastIndexByte(path, '\\')+1] }

// inUserFolder cho biết file có nằm ở nơi người dùng thường ghi được không.
func inUserFolder(nt string) bool {
	parts := strings.Split(strings.ToLower(nt), `\`) // "", "device", "harddiskvolume3", "users", ...
	return len(parts) > 4 && parts[1] == "device" && (parts[3] == "users" || parts[3] == "programdata")
}

// mappedFile trả về file mà vùng nhớ ở at được nạp từ đó, dạng đường dẫn thiết bị.
func mappedFile(h syscall.Handle, at uintptr, buf []byte) string {
	const classMappedName = 2
	st, _, _ := procNtQueryMemory.Call(uintptr(h), at, classMappedName, uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)), 0)
	n := int(binary.LittleEndian.Uint16(buf))
	if uint32(st) != 0 || 16+n > len(buf) {
		return ""
	}
	return decode(buf[16 : 16+n]) // tên nằm ngay sau UNICODE_STRING
}

func readMemory(h syscall.Handle, at uintptr, buf []byte) bool {
	var n uintptr
	st, _, _ := procNtReadMemory.Call(uintptr(h), at, uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)), uintptr(unsafe.Pointer(&n)))
	return uint32(st) == 0 && int(n) == len(buf)
}

// replacedImage nhận ra kiểu "rút ruột" tiến trình: mở một chương trình tử tế rồi thay mã của nó trong bộ nhớ.
// Chỉ kết luận khi chắc chắn; mọi trường hợp không đọc được hoặc file vừa đổi đều trả về false.
func replacedImage(h syscall.Handle, id model.ID, nt string) bool {
	image := imageBase(h)
	if image == 0 {
		return false
	}
	var r region
	if st, _, _ := procNtQueryMemory.Call(uintptr(h), image, 0, uintptr(unsafe.Pointer(&r)), unsafe.Sizeof(r), 0); uint32(st) != 0 {
		return false
	}
	head := make([]byte, 4096)
	if !readMemory(h, image, head) {
		return false
	}
	running, ok := buildStamp(head)
	if !ok {
		return false // vài phần mềm chống sao chép xóa phần đầu này sau khi chạy
	}
	if r.kind == memPrivate {
		return true // Windows luôn nạp chương trình từ file, không bao giờ vào vùng nhớ riêng
	}
	disk, changed, ok := diskStamp(nt)
	// File đổi sau khi chương trình đã chạy thì chỉ là vừa cập nhật.
	return ok && changed < id.Start && disk != running
}

// imageBase hỏi Windows xem chương trình chính nằm ở đâu trong bộ nhớ của nó.
func imageBase(h syscall.Handle) uintptr {
	const classBasic, offPEB, offImageBase = 0, 8, 16
	var basic [48]byte
	if st, _, _ := procNtQueryProcess.Call(uintptr(h), classBasic, uintptr(unsafe.Pointer(&basic[0])), uintptr(len(basic)), 0); uint32(st) != 0 {
		return 0
	}
	peb := uintptr(binary.LittleEndian.Uint64(basic[offPEB:]))
	var b [8]byte
	if peb == 0 || !readMemory(h, peb+offImageBase, b[:]) {
		return 0
	}
	return uintptr(binary.LittleEndian.Uint64(b[:]))
}

// buildStamp lấy các giá trị do trình biên dịch ghi vào phần đầu file chạy và Windows không sửa khi nạp.
func buildStamp(b []byte) (stamp [2]uint32, ok bool) {
	le := binary.LittleEndian
	if len(b) < 64 || b[0] != 'M' || b[1] != 'Z' {
		return
	}
	at := int(le.Uint32(b[60:]))
	if at < 0 || at+24 > len(b) || string(b[at:at+4]) != "PE\x00\x00" {
		return
	}
	return [2]uint32{le.Uint32(b[at+8:]), uint32(le.Uint16(b[at+6:]))}, true // thời điểm biên dịch, số phân đoạn
}

// diskStamp đọc phần đầu của file, kèm lần cuối file bị đổi theo bất kỳ cách nào, kể cả đổi tên.
func diskStamp(nt string) (stamp [2]uint32, changed uint64, ok bool) {
	if onNetwork(nt) {
		return
	}
	f, closeFile, err := openNT(nt)
	if err != nil {
		return
	}
	defer closeFile()
	var basic struct {
		created, accessed, written, changed int64
		attributes                          uint32
	}
	if r, _, _ := procGetInformation.Call(uintptr(f), 0, uintptr(unsafe.Pointer(&basic)), unsafe.Sizeof(basic)); r == 0 {
		return
	}
	head := make([]byte, 4096)
	n, err := syscall.Read(f, head)
	if err != nil {
		return
	}
	stamp, ok = buildStamp(head[:n])
	return stamp, uint64(max(basic.created, basic.written, basic.changed)), ok
}
