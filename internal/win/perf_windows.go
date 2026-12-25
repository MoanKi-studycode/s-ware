package win

import (
	"encoding/binary"
	"strconv"
	"strings"
	"sync"
	"syscall"
	"time"
	"unsafe"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

var (
	procPerfInfo     = kernel32.NewProc("K32GetPerformanceInfo")
	procTickCount    = kernel32.NewProc("GetTickCount64")
	procLogicalCores = kernel32.NewProc("GetLogicalProcessorInformation")

	iphlpapi     = dll("iphlpapi.dll")
	procIfTable  = iphlpapi.NewProc("GetIfTable2")
	procFreeMib  = iphlpapi.NewProc("FreeMibTable")
	procTCPTable = iphlpapi.NewProc("GetExtendedTcpTable")
	procUDPTable = iphlpapi.NewProc("GetExtendedUdpTable")
)

// perfInfo là PERFORMANCE_INFORMATION; các trường bộ nhớ tính bằng trang.
type perfInfo struct {
	size                               uint32
	commit, commitLimit, commitPeak    uintptr
	physTotal, physAvail, cache        uintptr
	kernelTotal, paged, nonPaged, page uintptr
	handles, procs, threads            uint32
}

// diskPerf là DISK_PERFORMANCE.
type diskPerf struct {
	read, written, readTime, writeTime, idle int64
	reads, writes, queue, split              uint32
	clock                                    int64
	number                                   uint32
	manager                                  [8]uint16
}

func hardware() model.Hardware {
	var hw model.Hardware
	if k, ok := openKey(syscall.HKEY_LOCAL_MACHINE, `HARDWARE\DESCRIPTION\System\CentralProcessor\0`); ok {
		hw.CPU = strings.Join(strings.Fields(k.text("ProcessorNameString")), " ")
		hw.MHz = k.number("~MHz")
		k.close()
	}
	const entry = 32 // SYSTEM_LOGICAL_PROCESSOR_INFORMATION bản 64 bit
	n := uint32(64 * 1024)
	buf := make([]byte, n)
	if ok, _, _ := procLogicalCores.Call(uintptr(unsafe.Pointer(&buf[0])), uintptr(unsafe.Pointer(&n))); ok != 0 {
		for at := 0; at+entry <= int(n); at += entry {
			if binary.LittleEndian.Uint32(buf[at+8:]) == 0 { // RelationProcessorCore
				hw.Cores++
			}
		}
	}
	return hw
}

// totals điền số liệu chung của máy.
func (m *Machine) totals() {
	var p perfInfo
	p.size = uint32(unsafe.Sizeof(p))
	if ok, _, _ := procPerfInfo.Call(uintptr(unsafe.Pointer(&p)), uintptr(p.size)); ok != 0 {
		page := uint64(p.page)
		m.out.Commit, m.out.CommitLimit = uint64(p.commit)*page, uint64(p.commitLimit)*page
		m.out.Cached = uint64(p.cache) * page
		m.out.Paged, m.out.NonPaged = uint64(p.paged)*page, uint64(p.nonPaged)*page
		m.out.Handles, m.out.Threads = p.handles, p.threads
	}
	ms, _, _ := procTickCount.Call()
	m.out.Uptime = time.Duration(ms) * time.Millisecond

	// SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION: rảnh, nhân, người dùng, rồi các trường khác.
	const classCores, entry = 8, 48
	if m.cores == nil {
		m.cores = make([]byte, 256*entry)
	}
	var n uint32
	st, _, _ := procNtQuery.Call(classCores, uintptr(unsafe.Pointer(&m.cores[0])), uintptr(len(m.cores)), uintptr(unsafe.Pointer(&n)))
	m.out.Cores = m.out.Cores[:0]
	if uint32(st) == 0 {
		le := binary.LittleEndian
		for at := 0; at+entry <= min(int(n), len(m.cores)); at += entry {
			b := m.cores[at:]
			m.out.Cores = append(m.out.Cores, model.CoreTime{
				Idle: ticks(le.Uint64(b)), Total: ticks(le.Uint64(b[8:]) + le.Uint64(b[16:])),
			})
		}
	}
	m.out.HW = m.hw
	m.out.HW.Threads = len(m.out.Cores)
	m.out.Disks = m.disks.read(m.out.Disks[:0])
	m.out.Nets = readNets(m.out.Nets[:0])
}

// disks giữ sẵn handle của các ổ. Việc dò ổ chạy ở luồng nền vì ổ ngoài có thể đang ngủ.
type disks struct {
	mu   sync.Mutex
	open []openDisk
}

type openDisk struct {
	h    syscall.Handle
	info model.Disk
}

func (d *disks) watch() {
	for {
		found := findDisks()
		d.mu.Lock()
		old := d.open
		d.open = found
		d.mu.Unlock()
		for _, o := range old {
			syscall.CloseHandle(o.h)
		}
		time.Sleep(time.Minute)
	}
}

func openDevice(name string) (syscall.Handle, bool) {
	// Quyền truy cập 0: chỉ hỏi thông số, không đọc được dữ liệu và không cần quyền quản trị.
	h, err := syscall.CreateFile(wide(name), 0, syscall.FILE_SHARE_READ|syscall.FILE_SHARE_WRITE, nil, syscall.OPEN_EXISTING, 0, 0)
	return h, err == nil
}

func control(h syscall.Handle, code uint32, in, out []byte) int {
	var n uint32
	var inPtr *byte
	if len(in) > 0 {
		inPtr = &in[0]
	}
	if syscall.DeviceIoControl(h, code, inPtr, uint32(len(in)), &out[0], uint32(len(out)), &n, nil) != nil {
		return 0
	}
	return int(n)
}

func findDisks() []openDisk {
	const getNumber, getGeometry, getProperty = 0x2D1080, 0x700A0, 0x2D1400
	letters := map[uint32][]string{}
	mask, _, _ := procGetLogicalDrives.Call()
	buf := make([]byte, 1024)
	for i := range 26 {
		if mask&(1<<i) == 0 {
			continue
		}
		name := string(rune('A'+i)) + ":"
		if h, ok := openDevice(`\\.\` + name); ok {
			// STORAGE_DEVICE_NUMBER: loại thiết bị, số ổ, số phân vùng. Loại 7 là ổ đĩa.
			if control(h, getNumber, nil, buf) >= 12 && binary.LittleEndian.Uint32(buf) == 7 {
				n := binary.LittleEndian.Uint32(buf[4:])
				letters[n] = append(letters[n], name)
			}
			syscall.CloseHandle(h)
		}
	}
	var out []openDisk
	for n := range uint32(32) {
		h, ok := openDevice(`\\.\PhysicalDrive` + strconv.Itoa(int(n)))
		if !ok {
			continue
		}
		d := model.Disk{Name: strconv.Itoa(int(n))} // giao diện tự thêm chữ "Ổ"
		if l := letters[n]; len(l) > 0 {
			d.Name += " (" + strings.Join(l, " ") + ")"
		}
		if control(h, getGeometry, nil, buf) >= 32 {
			d.Size = binary.LittleEndian.Uint64(buf[24:])
		}
		clear(buf)
		if got := control(h, getProperty, make([]byte, 12), buf); got >= 28 {
			d.Model = strings.TrimSpace(asciiAt(buf[:got], 12) + " " + asciiAt(buf[:got], 16))
		}
		out = append(out, openDisk{h, d})
	}
	return out
}

// asciiAt đọc chuỗi mà vị trí của nó được ghi tại byte thứ field.
func asciiAt(b []byte, field int) string {
	at := int(binary.LittleEndian.Uint32(b[field:]))
	if at == 0 || at >= len(b) {
		return ""
	}
	s := b[at:]
	for i, c := range s {
		if c == 0 {
			return strings.TrimSpace(string(s[:i]))
		}
	}
	return ""
}

func (d *disks) read(out []model.Disk) []model.Disk {
	const performance = 0x70020
	d.mu.Lock()
	defer d.mu.Unlock()
	for _, o := range d.open {
		var p diskPerf
		if control(o.h, performance, nil, unsafe.Slice((*byte)(unsafe.Pointer(&p)), unsafe.Sizeof(p))) == 0 {
			continue
		}
		i := o.info
		i.Read, i.Write, i.Idle, i.Clock = uint64(p.read), uint64(p.written), p.idle, p.clock
		out = append(out, i)
	}
	return out
}

// Vị trí các trường trong MIB_IF_ROW2 bản 64 bit.
const (
	ifRow       = 1352
	ifAlias     = 28
	ifDesc      = 542
	ifType      = 1128
	ifFlags     = 1152
	ifStatus    = 1156
	ifSpeed     = 1200
	ifRecv      = 1208
	ifSent      = 1280
	ifNameBytes = 514
)

func readNets(out []model.Net) []model.Net {
	var table unsafe.Pointer
	if r, _, _ := procIfTable.Call(uintptr(unsafe.Pointer(&table))); r != 0 || table == nil {
		return out
	}
	defer procFreeMib.Call(uintptr(table))
	n := int(*(*uint32)(table))
	return parseNets(unsafe.Slice((*byte)(unsafe.Add(table, 8)), n*ifRow), out)
}

// parseNets chỉ lấy card mạng thật đang có kết nối, bỏ các lớp ảo của Windows.
func parseNets(b []byte, out []model.Net) []model.Net {
	le := binary.LittleEndian
	for ; len(b) >= ifRow; b = b[ifRow:] {
		const hardware, filter, up, wifi = 1, 2, 1, 71
		if b[ifFlags]&hardware == 0 || b[ifFlags]&filter != 0 || le.Uint32(b[ifStatus:]) != up {
			continue
		}
		out = append(out, model.Net{
			Name: textZ(b[ifAlias : ifAlias+ifNameBytes]), Model: textZ(b[ifDesc : ifDesc+ifNameBytes]),
			WiFi: le.Uint32(b[ifType:]) == wifi, Speed: le.Uint64(b[ifSpeed:]),
			Recv: le.Uint64(b[ifRecv:]), Sent: le.Uint64(b[ifSent:]),
		})
	}
	return out
}
