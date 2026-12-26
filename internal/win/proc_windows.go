package win

import (
	"encoding/binary"
	"fmt"
	"math"
	"os"
	"strings"
	"sync"
	"sync/atomic"
	"syscall"
	"time"
	"unicode/utf16"
	"unsafe"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

const (
	statusLengthMismatch = 0xC0000004

	classProcesses = 5
	classImageName = 88

	accessTerminate = 0x0001
	accessSuspend   = 0x0800
	accessQuery     = 0x1000 // PROCESS_QUERY_LIMITED_INFORMATION
	accessSync      = 0x00100000
)

// Vị trí các trường trong SYSTEM_PROCESS_INFORMATION và SYSTEM_THREAD_INFORMATION bản 64 bit.
// Đọc bằng vị trí thay vì ép kiểu, để kiểm tra được biên và test được bằng dữ liệu dựng sẵn.
const (
	procSize   = 256
	threadSize = 80

	offThreads    = 4
	offMemPrivate = 8
	offCreate     = 32
	offUser       = 40
	offKernel     = 48
	offNameLen    = 56
	offNamePtr    = 64
	offPID        = 80
	offParent     = 88
	offHandles    = 96
	offWorking    = 144
	offCommit     = 200
	offRead       = 232
	offWritten    = 240

	offThreadState = 68
	offThreadWait  = 72
	stateWaiting   = 5
	waitSuspended  = 5
)

type rawProc struct {
	pid, parent, threads, handles uint32
	create, user, kernel          uint64
	mem, working, commit          uint64
	read, written                 uint64
	name                          []byte // UTF-16, trỏ vào vùng nhớ dùng chung
	suspended                     bool
}

// parseProcs duyệt danh sách tiến trình trong buf. base là địa chỉ của buf lúc Windows ghi vào,
// cần để đổi con trỏ tên thành vị trí.
func parseProcs(buf []byte, base uint64, each func(rawProc)) error {
	le := binary.LittleEndian
	for at := 0; ; {
		if at < 0 || at+procSize > len(buf) {
			return fmt.Errorf("danh sách tiến trình bị cắt cụt ở byte %d", at)
		}
		b := buf[at:]
		p := rawProc{
			threads: le.Uint32(b[offThreads:]), mem: le.Uint64(b[offMemPrivate:]),
			create: le.Uint64(b[offCreate:]), user: le.Uint64(b[offUser:]), kernel: le.Uint64(b[offKernel:]),
			handles: le.Uint32(b[offHandles:]), working: le.Uint64(b[offWorking:]), commit: le.Uint64(b[offCommit:]),
			read: le.Uint64(b[offRead:]), written: le.Uint64(b[offWritten:]),
			pid: uint32(le.Uint64(b[offPID:])), parent: uint32(le.Uint64(b[offParent:])),
		}
		if ptr, n := le.Uint64(b[offNamePtr:]), uint64(le.Uint16(b[offNameLen:])); ptr >= base && ptr-base+n <= uint64(len(buf)) {
			p.name = buf[ptr-base : ptr-base+n]
		}
		if end := procSize + int(p.threads)*threadSize; p.threads > 0 && end <= len(b) {
			p.suspended = true
			for t := procSize; t < end; t += threadSize {
				if le.Uint32(b[t+offThreadState:]) != stateWaiting || le.Uint32(b[t+offThreadWait:]) != waitSuspended {
					p.suspended = false
					break
				}
			}
		}
		each(p)
		next := le.Uint32(b)
		if next == 0 {
			return nil
		}
		at += int(next)
	}
}

func decode(b []byte) string {
	u := make([]uint16, len(b)/2)
	for i := range u {
		u[i] = binary.LittleEndian.Uint16(b[2*i:])
	}
	return string(utf16.Decode(u))
}

// memoryStatus là MEMORYSTATUSEX.
type memoryStatus struct {
	length, load                                                uint32
	totalPhys, availPhys, totalPage, availPage, totalVirt, virt uint64
	extended                                                    uint64
}

// imageName là SYSTEM_PROCESS_ID_INFORMATION.
type imageName struct {
	pid              uintptr
	length, capacity uint16
	buffer           *uint16
}

// info là phần không đổi trong suốt đời một tiến trình, chỉ hỏi Windows một lần.
type info struct {
	name, path, nt string
	system, locked bool
	guard          bool
	sid, arch      string
	elevated       bool
	file           *model.FileInfo
	seen           uint64
	look           time.Time // lần soi bộ nhớ kế tiếp
	side           []model.Module
	sideNT         []string
	swapped        bool
	net            uint64
	noNet          bool // tài khoản này không hỏi được, khỏi thử lại mỗi nhịp
}

// Machine là máy Windows đang chạy. Sample chỉ gọi từ một luồng; các hàm khác gọi từ đâu cũng được.
type Machine struct {
	buf   []byte
	name  []uint16
	usage [512]byte
	cores []byte
	turn  uint64
	drv   drives
	hw    model.Hardware
	wins  map[uint32]window
	out   model.Sample
	files *files
	disks disks
	gpu   gpu
	sids  chan string
	slow  slowParts

	changes chan string // loại mục tự chạy vừa đổi

	// quiet là không có ai đang nhìn S-ware. Suy ra từ nhịp lấy mẫu: có người xem thì 2 giây một lần, không thì 5 giây.
	quiet atomic.Bool

	mu       sync.Mutex // giữ các trường bên dưới
	known    map[model.ID]*info
	names    map[string]string // mã tài khoản -> tên, trống khi đang hỏi
	services map[uint32]string
	guards   []string // thư mục của phần mềm diệt virus
}

func NewMachine() *Machine {
	m := &Machine{
		buf: make([]byte, 512<<10), name: make([]uint16, 32<<10), hw: hardware(), wins: map[uint32]window{},
		files: newFiles(), sids: make(chan string, 64), changes: make(chan string, 8), known: map[model.ID]*info{},
		names: map[string]string{"S-1-5-18": "SYSTEM", "S-1-5-19": "LOCAL SERVICE", "S-1-5-20": "NETWORK SERVICE"},
	}
	m.quiet.Store(true)
	go m.files.work(&m.quiet)
	m.drv.load()
	go m.accounts()
	go m.watchServices()
	go m.watchGuards()
	go m.disks.watch()
	go m.gpu.watch()
	go m.watchDeep()
	go m.watchAutoruns()
	return m
}

func (m *Machine) Sample() (*model.Sample, error) {
	n, err := m.query()
	if err != nil {
		return nil, err
	}
	m.turn++
	now := time.Now()
	m.quiet.Store(now.Sub(m.out.At) > 3500*time.Millisecond)
	m.out.At = now
	m.out.Procs = m.out.Procs[:0]
	windows(m.wins)
	m.mu.Lock()
	defer m.mu.Unlock()
	err = parseProcs(m.buf[:n], uint64(uintptr(unsafe.Pointer(&m.buf[0]))), func(p rawProc) {
		if p.pid == 0 {
			return // "System Idle Process" là thời gian rảnh, không phải chương trình
		}
		id := model.ID{PID: p.pid, Start: p.create}
		i := m.known[id]
		if i == nil {
			i = m.describe(p)
			m.known[id] = i
		}
		i.seen = m.turn
		if i.file == nil {
			i.file = m.files.get(i.nt)
		}
		for n := range i.side {
			if i.side[n].File == nil {
				i.side[n].File = m.files.get(i.sideNT[n])
			}
		}
		m.traffic(p.pid, i)
		w := m.wins[p.pid]
		m.out.Procs = append(m.out.Procs, model.Proc{
			ID: id, ParentPID: p.parent, Name: i.name, Path: i.path, System: i.system, Guard: i.guard, Locked: i.locked,
			CPUTime: ticks(p.user + p.kernel), GPU: m.gpu.of(p.pid), Mem: p.mem, Working: p.working, Commit: p.commit,
			Read: p.read, Written: p.written, Net: i.net, Threads: p.threads, Handles: p.handles, Suspended: p.suspended,
			User: m.userName(i.sid), Arch: i.arch, Elevated: i.elevated, Window: w.title, Hung: w.hung,
			Services: m.services[p.pid], File: i.file, Side: i.side, Swapped: i.swapped,
		})
	})
	if err != nil {
		return nil, err
	}
	for id, i := range m.known {
		if i.seen != m.turn {
			delete(m.known, id)
		}
	}

	// Thời gian "kernel" của GetSystemTimes đã gồm cả lúc rảnh.
	var idle, kernel, user syscall.Filetime
	if ok, _, e := procGetSystemTimes.Call(uintptr(unsafe.Pointer(&idle)), uintptr(unsafe.Pointer(&kernel)), uintptr(unsafe.Pointer(&user))); ok == 0 {
		return nil, fmt.Errorf("GetSystemTimes: %w", e)
	}
	m.out.CPUIdle = ticks(join(idle))
	m.out.CPUTotal = ticks(join(kernel) + join(user))

	var ms memoryStatus
	ms.length = uint32(unsafe.Sizeof(ms))
	if ok, _, e := procGlobalMemory.Call(uintptr(unsafe.Pointer(&ms))); ok == 0 {
		return nil, fmt.Errorf("GlobalMemoryStatusEx: %w", e)
	}
	m.out.MemTotal, m.out.MemUsed = ms.totalPhys, ms.totalPhys-ms.availPhys
	m.totals()
	return &m.out, nil
}

// traffic hỏi tổng số byte một tiến trình đã gửi và nhận. Windows giữ sẵn con số này để tính pin, và là cách
// duy nhất không cần quyền quản trị. Nó không tách riêng chiều gửi với chiều nhận.
func (m *Machine) traffic(pid uint32, i *info) {
	const classEnergy, offNetwork, offMobile = 76, 88, 96
	if i.noNet {
		return
	}
	h, _, _ := procOpenProcess.Call(accessQuery, 0, uintptr(pid))
	if h == 0 {
		i.noNet = true
		return
	}
	defer syscall.CloseHandle(syscall.Handle(h))
	var n uint32
	st, _, _ := procNtQueryProcess.Call(h, classEnergy, uintptr(unsafe.Pointer(&m.usage[0])), uintptr(len(m.usage)), uintptr(unsafe.Pointer(&n)))
	if uint32(st) != 0 || n < offMobile+8 {
		i.noNet = true
		return
	}
	i.net = binary.LittleEndian.Uint64(m.usage[offNetwork:]) + binary.LittleEndian.Uint64(m.usage[offMobile:])
}

// query lấy cả danh sách bằng một lời gọi, không phải mở từng tiến trình.
func (m *Machine) query() (int, error) {
	for range 8 {
		var n uint32
		st, _, _ := procNtQuery.Call(classProcesses, uintptr(unsafe.Pointer(&m.buf[0])), uintptr(len(m.buf)), uintptr(unsafe.Pointer(&n)))
		switch {
		case uint32(st) == 0:
			return min(int(n), len(m.buf)), nil
		case uint32(st) != statusLengthMismatch:
			return 0, fmt.Errorf("NtQuerySystemInformation: %#x", uint32(st))
		}
		// Chừa dư vì tiến trình mới có thể sinh ra trước lần gọi kế tiếp.
		m.buf = make([]byte, max(int(n), len(m.buf))+128<<10)
	}
	return 0, fmt.Errorf("danh sách tiến trình tăng quá nhanh")
}

// Tiến trình mà dừng hoặc treo sẽ làm hỏng phiên Windows. Chỉ xét khi file nằm đúng thư mục
// hệ thống, nếu không thì kẻ xấu chỉ cần đặt tên svchost.exe là không ai dừng được.
var coreNames = map[string]bool{
	"smss.exe": true, "csrss.exe": true, "wininit.exe": true, "winlogon.exe": true, "services.exe": true,
	"lsass.exe": true, "lsaiso.exe": true, "dwm.exe": true, "fontdrvhost.exe": true, "svchost.exe": true,
}

func (m *Machine) describe(p rawProc) *info {
	i := &info{name: decode(p.name)}
	nt := m.imagePath(p.pid)
	if strings.HasPrefix(nt, `\Device\`) {
		i.path = m.drv.dos(nt)
		if i.path == nt { // có thể vừa cắm thêm ổ
			m.drv.load()
			i.path = m.drv.dos(nt)
		}
		i.nt = nt
		m.files.recheck(nt)
	}
	i.system, i.guard = inSystem(windowsNT, nt), inGuard(m.guards, nt)
	switch {
	case p.pid == 4, p.parent == 4 && i.path == "": // nhân Windows, Registry, Memory Compression
		i.locked = true
	case p.pid == uint32(os.Getpid()):
		i.locked = true // thoát S-ware bằng khay hệ thống
	case i.system:
		i.locked = coreNames[strings.ToLower(i.name)]
	}
	i.identity(p.pid)
	return i
}

// imagePath hỏi đường dẫn từ nhân, dùng được cả với tiến trình mà tài khoản này không mở nổi.
func (m *Machine) imagePath(pid uint32) string {
	q := imageName{pid: uintptr(pid), capacity: uint16(min(2*len(m.name), math.MaxUint16-1)), buffer: &m.name[0]}
	st, _, _ := procNtQuery.Call(classImageName, uintptr(unsafe.Pointer(&q)), unsafe.Sizeof(q), 0)
	if uint32(st) != 0 || int(q.length)/2 > len(m.name) {
		return ""
	}
	return string(utf16.Decode(m.name[:q.length/2]))
}

func ticks(n uint64) time.Duration   { return time.Duration(n) * 100 }
func join(f syscall.Filetime) uint64 { return uint64(f.HighDateTime)<<32 | uint64(f.LowDateTime) }

// openProcess mở đúng tiến trình đã hiện cho người dùng. Khi đã giữ handle thì PID không bị cấp
// lại nữa, nên từ lúc kiểm tra tới lúc hành động không thể nhầm sang chương trình khác.
func openProcess(id model.ID, access uint32) (syscall.Handle, error) {
	r, _, e := procOpenProcess.Call(uintptr(access|accessQuery), 0, uintptr(id.PID))
	if r == 0 {
		switch e {
		case syscall.Errno(87): // ERROR_INVALID_PARAMETER: PID không còn
			return 0, model.ErrGone
		case syscall.ERROR_ACCESS_DENIED:
			return 0, model.ErrDenied
		}
		return 0, fmt.Errorf("OpenProcess: %w", e)
	}
	h := syscall.Handle(r)
	var created, exited, kernel, user syscall.Filetime
	if err := syscall.GetProcessTimes(h, &created, &exited, &kernel, &user); err != nil {
		syscall.CloseHandle(h)
		return 0, fmt.Errorf("GetProcessTimes: %w", err)
	}
	if join(created) != id.Start || join(exited) != 0 {
		syscall.CloseHandle(h)
		return 0, model.ErrGone
	}
	return h, nil
}

// openExact mở tiến trình để dừng hoặc tạm dừng, từ chối những tiến trình không được đụng tới.
func openExact(id model.ID, access uint32) (syscall.Handle, error) {
	h, err := openProcess(id, access)
	if err != nil {
		return 0, err
	}
	// Dừng tiến trình mà Windows đánh dấu "critical" sẽ gây màn hình xanh. Không hỏi được thì
	// coi như có, vì cái giá của việc đoán sai là mất dữ liệu.
	var critical int32
	if procIsProcessCritical.Find() == nil {
		if ok, _, _ := procIsProcessCritical.Call(uintptr(h), uintptr(unsafe.Pointer(&critical))); ok == 0 {
			critical = 1
		}
	}
	if critical != 0 || id.PID == uint32(os.Getpid()) {
		syscall.CloseHandle(h)
		return 0, model.ErrLocked
	}
	return h, nil
}

func (m *Machine) Stop(id model.ID) error {
	h, err := openExact(id, accessTerminate|accessSync)
	if err != nil {
		return err
	}
	defer syscall.CloseHandle(h)
	if err := syscall.TerminateProcess(h, 1); err != nil {
		if err == syscall.ERROR_ACCESS_DENIED {
			return model.ErrDenied
		}
		return fmt.Errorf("TerminateProcess: %w", err)
	}
	// TerminateProcess trả về trước khi tiến trình đóng hẳn; chờ để báo đúng kết quả.
	if ev, _ := syscall.WaitForSingleObject(h, 3000); ev != syscall.WAIT_OBJECT_0 {
		return fmt.Errorf("tiến trình chưa chịu đóng")
	}
	return nil
}

func (m *Machine) Suspend(id model.ID) error { return freeze(procNtSuspend, id) }
func (m *Machine) Resume(id model.ID) error  { return freeze(procNtResume, id) }

func freeze(call *syscall.LazyProc, id model.ID) error {
	h, err := openExact(id, accessSuspend)
	if err != nil {
		return err
	}
	defer syscall.CloseHandle(h)
	if err := call.Find(); err != nil {
		return err
	}
	if st, _, _ := call.Call(uintptr(h)); uint32(st) != 0 {
		return fmt.Errorf("%s: %#x", call.Name, uint32(st))
	}
	return nil
}
