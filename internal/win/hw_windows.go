package win

import (
	"encoding/binary"
	"encoding/xml"
	"math"
	"strconv"
	"strings"
	"sync"
	"syscall"
	"time"
	"unsafe"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

var (
	procFirmwareTable = kernel32.NewProc("GetSystemFirmwareTable")

	procEnumAdapters  = gdi32.NewProc("D3DKMTEnumAdapters2")
	procQueryAdapter  = gdi32.NewProc("D3DKMTQueryAdapterInfo")
	procCloseAdapter  = gdi32.NewProc("D3DKMTCloseAdapter")
	cfgmgr32          = dll("cfgmgr32.dll")
	procInterfaceSize = cfgmgr32.NewProc("CM_Get_Device_Interface_List_SizeW")
	procInterfaceList = cfgmgr32.NewProc("CM_Get_Device_Interface_ListW")

	wevtapi       = dll("wevtapi.dll")
	procEvtQuery  = wevtapi.NewProc("EvtQuery")
	procEvtNext   = wevtapi.NewProc("EvtNext")
	procEvtRender = wevtapi.NewProc("EvtRender")
	procEvtClose  = wevtapi.NewProc("EvtClose")
)

// slowParts là phần ít đổi mà đọc lâu: nhật ký lỗi và đánh giá của Windows về ổ đĩa.
type slowParts struct {
	mu     sync.Mutex
	at     time.Time
	faults []model.Part
	blind  []string
	states map[string]driveState
}

type driveState struct{ media, state string }

// Health đọc tình trạng phần cứng. Chỉ đọc, và chỉ dùng những gì tài khoản thường được xem.
func (m *Machine) Health() (*model.Health, error) {
	m.slow.mu.Lock()
	defer m.slow.mu.Unlock()
	if time.Since(m.slow.at) > 5*time.Minute {
		m.slow.blind = nil
		m.slow.states = driveStates()
		if faults, ok := readFaults(); ok {
			m.slow.faults = faults
		} else {
			m.slow.faults, m.slow.blind = nil, []string{"events"}
		}
		m.slow.at = time.Now()
	}
	out := &model.Health{Blind: append([]string{}, m.slow.blind...)}
	out.Parts = append(out.Parts, drivesHealth(m.slow.states)...)
	out.Parts = append(out.Parts, batteries()...)
	out.Parts = append(out.Parts, memorySticks()...)
	out.Parts = append(out.Parts, graphics()...)
	out.Parts = append(out.Parts, m.slow.faults...)
	return out, nil
}

// ---- Ổ đĩa ----

const queryProperty = 0x2D1400 // IOCTL_STORAGE_QUERY_PROPERTY

func drivesHealth(states map[string]driveState) []model.Part {
	var out []model.Part
	for _, d := range findDisks() {
		number, _, _ := strings.Cut(d.info.Name, " ")
		p := model.Part{Kind: "disk", ID: "disk" + number, Name: d.info.Name, Model: d.info.Model, Size: d.info.Size}
		p.Media, p.Reported = states[number].media, states[number].state
		if log := nvmeLog(d.h); log != nil {
			parseNVMe(log, &p)
		} else {
			p.Temp = driveTemperature(d.h)
		}
		syscall.CloseHandle(d.h)
		out = append(out, p)
	}
	return out
}

// nvmeLog hỏi trang "SMART / Health" của ổ NVMe. Trả về nil nếu ổ dùng chuẩn khác.
func nvmeLog(h syscall.Handle) []byte {
	const (
		protocolProperty = 50
		protocolNVMe     = 3
		logPage, health  = 2, 2
		head, spec, size = 8, 40, 512
	)
	in := make([]byte, head+spec+size)
	le := binary.LittleEndian
	le.PutUint32(in, protocolProperty)
	le.PutUint32(in[8:], protocolNVMe)
	le.PutUint32(in[12:], logPage)
	le.PutUint32(in[16:], health)
	le.PutUint32(in[24:], spec)
	le.PutUint32(in[28:], size)
	out := make([]byte, len(in))
	if control(h, queryProperty, in, out) < len(out) {
		return nil
	}
	return out[head+spec:]
}

// parseNVMe đọc trang nhật ký 02h của chuẩn NVMe.
func parseNVMe(b []byte, p *model.Part) {
	if len(b) < 176 {
		return
	}
	le := binary.LittleEndian
	number := func(at int) uint64 { // số 128 bit; phần cao luôn bằng 0 ở ổ thật
		if le.Uint64(b[at+8:]) != 0 {
			return math.MaxInt64
		}
		return min(le.Uint64(b[at:]), math.MaxInt64)
	}
	if k := int(le.Uint16(b[1:])); k > 0 {
		p.Temp = float64(k - 273)
	}
	const unit = 512_000
	data := func(at int) uint64 { return min(number(at), math.MaxInt64/unit) * unit }
	wear, spare, least := int(b[5]), int(b[3]), int(b[4])
	p.Bus, p.Critical = "nvme", b[0]
	p.Wear, p.Spare, p.SpareMin = &wear, &spare, least
	p.Read, p.Written = data(32), data(48)
	p.Hours, p.Unsafe, p.Errors = number(128), number(144), number(160)
}

func driveTemperature(h syscall.Handle) float64 {
	const temperatureProperty, offCount, offTemp = 52, 12, 26
	in, out := make([]byte, 12), make([]byte, 256)
	binary.LittleEndian.PutUint32(in, temperatureProperty)
	if control(h, queryProperty, in, out) < offTemp+2 || binary.LittleEndian.Uint16(out[offCount:]) == 0 {
		return 0
	}
	if t := int16(binary.LittleEndian.Uint16(out[offTemp:])); t > 0 && t < 150 {
		return float64(t)
	}
	return 0
}

// driveStates lấy đánh giá của chính Windows. Ổ SATA chỉ cho quản trị viên đọc số liệu chi tiết, nên với
// tài khoản thường đây là nguồn duy nhất.
func driveStates() map[string]driveState {
	out := map[string]driveState{}
	withCOM(func() error {
		list, err := wmi(`root\Microsoft\Windows\Storage`, "SELECT * FROM MSFT_PhysicalDisk", "DeviceId", "HealthStatus", "MediaType")
		for _, r := range list {
			health, known := r["HealthStatus"].(int64)
			s := driveState{media: map[int64]string{3: "hdd", 4: "ssd"}[r.number("MediaType")]}
			if known {
				s.state = map[int64]string{0: "good", 1: "warn", 2: "bad"}[health]
			}
			out[r.text("DeviceId")] = s
		}
		return err
	})
	return out
}

// ---- Pin ----

func batteries() []model.Part {
	id := syscall.GUID{Data1: 0x72631e54, Data2: 0x78a4, Data3: 0x11d0, Data4: [8]byte{0xbc, 0xf7, 0, 0xaa, 0, 0xb7, 0xb3, 0x2a}}
	var out []model.Part
	for _, path := range interfaces(&id) {
		h, err := syscall.CreateFile(wide(path), syscall.GENERIC_READ, syscall.FILE_SHARE_READ|syscall.FILE_SHARE_WRITE, nil, syscall.OPEN_EXISTING, 0, 0)
		if err != nil {
			continue
		}
		if p, ok := battery(h); ok {
			p.ID = "battery" + strconv.Itoa(len(out))
			out = append(out, p)
		}
		syscall.CloseHandle(h)
	}
	return out
}

func interfaces(class *syscall.GUID) []string {
	if procInterfaceSize.Find() != nil || procInterfaceList.Find() != nil {
		return nil
	}
	var n uint32
	if r, _, _ := procInterfaceSize.Call(uintptr(unsafe.Pointer(&n)), uintptr(unsafe.Pointer(class)), 0, 0); r != 0 || n < 2 {
		return nil
	}
	buf := make([]uint16, n)
	if r, _, _ := procInterfaceList.Call(uintptr(unsafe.Pointer(class)), 0, uintptr(unsafe.Pointer(&buf[0])), uintptr(n), 0); r != 0 {
		return nil
	}
	var out []string
	for len(buf) > 0 && buf[0] != 0 {
		s := syscall.UTF16ToString(buf)
		out = append(out, s)
		buf = buf[min(len(syscall.StringToUTF16(s)), len(buf)):]
	}
	return out
}

func battery(h syscall.Handle) (model.Part, bool) {
	const queryTag, queryInfo, queryStatus = 0x294040, 0x294044, 0x29404C
	const infoLevel, nameLevel = 0, 4
	wait, tag := make([]byte, 4), make([]byte, 4)
	if control(h, queryTag, wait, tag) != 4 || binary.LittleEndian.Uint32(tag) == 0 {
		return model.Part{}, false // khe pin trống
	}
	ask := func(level uint32) []byte {
		in := append(append([]byte{}, tag...), make([]byte, 8)...)
		binary.LittleEndian.PutUint32(in[4:], level)
		out := make([]byte, 512)
		return out[:control(h, queryInfo, in, out)]
	}
	status := make([]byte, 16)
	in := append(append([]byte{}, tag...), make([]byte, 16)...) // BATTERY_WAIT_STATUS, không chờ
	status = status[:control(h, queryStatus, in, status)]
	p, ok := parseBattery(ask(infoLevel), status)
	p.Name = textZ(append(ask(nameLevel), 0, 0))
	return p, ok
}

// parseBattery đọc BATTERY_INFORMATION và BATTERY_STATUS.
func parseBattery(info, status []byte) (p model.Part, ok bool) {
	const system, relative = 0x80000000, 0x40000000
	if len(info) < 36 {
		return p, false
	}
	le := binary.LittleEndian
	caps := le.Uint32(info)
	if caps&system == 0 { // pin của chuột, tai nghe, bộ lưu điện
		return p, false
	}
	p.Kind, p.Cycles = "battery", le.Uint32(info[32:])
	if caps&relative == 0 { // có loại chỉ báo phần trăm, không báo dung lượng thật
		p.Design, p.Full = le.Uint32(info[12:]), le.Uint32(info[16:])
	}
	if len(status) >= 8 {
		const plugged, charging = 1, 4
		state, left := le.Uint32(status), le.Uint32(status[4:])
		if full := le.Uint32(info[16:]); full > 0 && left <= full*2 {
			charge := int(min(100*uint64(left)/uint64(full), 100))
			p.Charge = &charge
		}
		switch {
		case state&charging != 0:
			p.Power = "charging"
		case state&plugged != 0:
			p.Power = "plugged"
		default:
			p.Power = "using"
		}
	}
	return p, true
}

// ---- RAM ----

func memorySticks() []model.Part {
	const rawSMBIOS = 0x52534D42 // "RSMB"
	n, _, _ := procFirmwareTable.Call(rawSMBIOS, 0, 0, 0)
	if n == 0 || n > 1<<20 {
		return nil
	}
	buf := make([]byte, n)
	if got, _, _ := procFirmwareTable.Call(rawSMBIOS, 0, uintptr(unsafe.Pointer(&buf[0])), n); got == 0 || got > n {
		return nil
	}
	return parseSMBIOS(buf)
}

var ramTypes = map[byte]string{24: "DDR3", 26: "DDR4", 27: "LPDDR", 28: "LPDDR2", 29: "LPDDR3", 30: "LPDDR4", 34: "DDR5", 35: "LPDDR5"}

// parseSMBIOS lấy các thanh RAM (loại 17) từ bảng do nhà sản xuất mainboard ghi.
func parseSMBIOS(raw []byte) []model.Part {
	if len(raw) < 8 {
		return nil
	}
	var out []model.Part
	le := binary.LittleEndian
	for b := raw[8:]; len(b) >= 4; {
		kind, size := b[0], int(b[1])
		if size < 4 || size > len(b) {
			break
		}
		// Sau phần cố định là các chuỗi, kết thúc bằng hai số 0 liền nhau.
		var texts []string
		rest := b[size:]
		for len(rest) > 0 && rest[0] != 0 {
			end := strings.IndexByte(string(rest), 0)
			if end < 0 {
				return out
			}
			texts = append(texts, strings.TrimSpace(string(rest[:end])))
			rest = rest[end+1:]
		}
		text := func(at int) string {
			if at >= size || b[at] == 0 || int(b[at]) > len(texts) {
				return ""
			}
			return texts[b[at]-1]
		}
		if kind == 17 && size >= 0x15 {
			bytes := uint64(le.Uint16(b[0x0C:]))
			switch {
			case bytes == 0x7FFF && size >= 0x20:
				bytes = uint64(le.Uint32(b[0x1C:])&0x7FFFFFFF) << 20
			case bytes == 0xFFFF: // không rõ
				bytes = 0
			case bytes&0x8000 != 0:
				bytes = (bytes & 0x7FFF) << 10
			default:
				bytes <<= 20
			}
			if bytes > 0 { // khe trống thì bỏ qua
				p := model.Part{Kind: "ram", ID: "ram" + strconv.Itoa(len(out)), Size: bytes, Slot: text(0x10), Media: ramTypes[b[0x12]]}
				if size >= 0x1B {
					p.Rated, p.Maker, p.Model = uint32(le.Uint16(b[0x15:])), text(0x17), text(0x1A)
				}
				if strings.HasPrefix(p.Maker, "0x") { // có hãng chỉ ghi mã số, người dùng không đọc được
					p.Maker = ""
				}
				if size >= 0x22 {
					p.Speed = uint32(le.Uint16(b[0x20:]))
				}
				out = append(out, p)
			}
		}
		if kind == 127 {
			break
		}
		if len(texts) == 0 {
			rest = rest[min(1, len(rest)):]
		}
		b = rest[min(1, len(rest)):]
	}
	return out
}

// ---- Card đồ họa ----

// adapterInfo là D3DKMT_ADAPTERINFO.
type adapterInfo struct {
	handle  uint32
	luid    [2]uint32
	sources uint32
	present int32
}

// adapterPerf là D3DKMT_ADAPTER_PERFDATA.
type adapterPerf struct {
	index                                            uint32
	clock, maxClock, maxClockOC, bandwidth, pcieRate uint64
	fan, power, temperature                          uint32
	override                                         uint8
}

// adapterQuery là D3DKMT_QUERYADAPTERINFO.
type adapterQuery struct {
	handle, kind uint32
	data         unsafe.Pointer
	size         uint32
}

// askAdapter hỏi driver của card đồ họa một loại thông tin.
type askAdapter func(kind uint32, data unsafe.Pointer, size uintptr) bool

// adapters gọi do cho từng card đồ họa thật.
func adapters(do func(askAdapter)) {
	for _, p := range []interface{ Find() error }{procEnumAdapters, procQueryAdapter, procCloseAdapter} {
		if p.Find() != nil {
			return
		}
	}
	list := make([]adapterInfo, 32)
	arg := struct {
		count uint32
		list  unsafe.Pointer
	}{uint32(len(list)), unsafe.Pointer(&list[0])}
	if st, _, _ := procEnumAdapters.Call(uintptr(unsafe.Pointer(&arg))); uint32(st) != 0 {
		return
	}
	for _, a := range list[:min(int(arg.count), len(list))] {
		ask := func(kind uint32, data unsafe.Pointer, size uintptr) bool {
			q := adapterQuery{handle: a.handle, kind: kind, data: data, size: uint32(size)}
			st, _, _ := procQueryAdapter.Call(uintptr(unsafe.Pointer(&q)))
			return uint32(st) == 0
		}
		const adapterType, software, paravirtual = 15, 1 << 2, 1 << 6
		var kind uint32
		if ask(adapterType, unsafe.Pointer(&kind), 4) && kind&(software|paravirtual) == 0 {
			do(ask)
		}
		closing := a.handle
		procCloseAdapter.Call(uintptr(unsafe.Pointer(&closing)))
	}
}

// performance trả về nhiệt độ bằng 0 khi driver không cho biết.
func (ask askAdapter) performance() (temperature float64, fan uint32) {
	const perfData = 62
	var perf adapterPerf
	if !ask(perfData, unsafe.Pointer(&perf), unsafe.Sizeof(perf)) {
		return 0, 0
	}
	if t := float64(perf.temperature) / 10; t > 0 && t < 150 {
		temperature = t
	}
	return temperature, perf.fan
}

// gpuTemperature là nhiệt độ của card đồ họa nóng nhất.
func gpuTemperature() (hottest float64) {
	adapters(func(ask askAdapter) {
		t, _ := ask.performance()
		hottest = max(hottest, t)
	})
	return hottest
}

func graphics() []model.Part {
	drivers := displayDrivers()
	var out []model.Part
	seen := map[string]bool{}
	adapters(func(ask askAdapter) {
		const segmentSize, registryInfo = 3, 8
		var names [4][260]uint16
		if ask(registryInfo, unsafe.Pointer(&names), unsafe.Sizeof(names)) {
			p := model.Part{Kind: "gpu", Name: syscall.UTF16ToString(names[0][:])}
			d := drivers[p.Name]
			p.Driver, p.DriverDate, p.Maker = d.version, d.date, d.maker
			var memory struct{ video, system, shared uint64 }
			if ask(segmentSize, unsafe.Pointer(&memory), unsafe.Sizeof(memory)) {
				p.Size = memory.video
			}
			p.Temp, p.Fan = ask.performance()
			// Một card có thể hiện nhiều lần, mỗi lần cho một loại việc.
			if p.Name != "" && !seen[p.Name] {
				seen[p.Name] = true
				p.ID = "gpu" + strconv.Itoa(len(out))
				out = append(out, p)
			}
		}
	})
	return out
}

type displayDriver struct{ version, date, maker string }

func displayDrivers() map[string]displayDriver {
	const class = `SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}`
	out := map[string]displayDriver{}
	root, ok := openKey(syscall.HKEY_LOCAL_MACHINE, class)
	if !ok {
		return out
	}
	defer root.close()
	for _, name := range root.keys() {
		k, ok := openKey(syscall.Handle(root), name)
		if !ok {
			continue
		}
		if desc := k.text("DriverDesc"); desc != "" {
			d := displayDriver{version: k.text("DriverVersion"), maker: k.text("ProviderName")}
			if at, err := time.Parse("1-2-2006", k.text("DriverDate")); err == nil {
				d.date = at.Format("2006-01-02")
			}
			out[desc] = d
		}
		k.close()
	}
	return out
}

// ---- Lỗi phần cứng Windows đã ghi lại ----

// readFaults đếm lỗi trong 30 ngày. ok là false khi không đọc được nhật ký.
func readFaults() (out []model.Part, ok bool) {
	const recent = `TimeCreated[timediff(@SystemTime) <= 2592000000]`
	for _, k := range []struct{ id, filter string }{
		{"whea", `Provider[@Name='Microsoft-Windows-WHEA-Logger'] and (Level=1 or Level=2 or Level=3) and EventID!=46 and EventID!=47`},
		{"memory", `Provider[@Name='Microsoft-Windows-WHEA-Logger'] and (EventID=46 or EventID=47)`},
		{"storage", `Provider[@Name='disk'] and (EventID=7 or EventID=52)`},
		{"display", `Provider[@Name='Display'] and EventID=4101`},
	} {
		count, last, good := countEvents(`*[System[` + k.filter + ` and ` + recent + `]]`)
		if !good {
			return nil, false
		}
		out = append(out, model.Part{Kind: "faults", ID: k.id, Count: count, Last: last})
	}
	return out, true
}

func countEvents(query string) (count int, last int64, ok bool) {
	const channel, newestFirst, most = 1, 0x200, 1000
	if procEvtQuery.Find() != nil {
		return
	}
	q, _, _ := procEvtQuery.Call(0, uintptr(unsafe.Pointer(wide("System"))), uintptr(unsafe.Pointer(wide(query))), channel|newestFirst)
	if q == 0 {
		return
	}
	defer procEvtClose.Call(q)
	for count < most {
		var list [32]uintptr
		var n uint32
		r, _, _ := procEvtNext.Call(q, uintptr(len(list)), uintptr(unsafe.Pointer(&list[0])), 2000, 0, uintptr(unsafe.Pointer(&n)))
		if r == 0 || n == 0 {
			break
		}
		for _, h := range list[:min(int(n), len(list))] {
			if count == 0 {
				last = eventTime(h)
			}
			count++
			procEvtClose.Call(h)
		}
	}
	return count, last, true
}

func eventTime(h uintptr) int64 {
	const asXML = 1
	buf := make([]byte, 64<<10)
	var used, props uint32
	if r, _, _ := procEvtRender.Call(0, h, asXML, uintptr(len(buf)), uintptr(unsafe.Pointer(&buf[0])), uintptr(unsafe.Pointer(&used)), uintptr(unsafe.Pointer(&props))); r == 0 {
		return 0
	}
	var e struct {
		System struct {
			TimeCreated struct {
				SystemTime string `xml:",attr"`
			}
		}
	}
	if xml.Unmarshal([]byte(textZ(buf[:min(int(used), len(buf))])), &e) != nil {
		return 0
	}
	at, err := time.Parse(time.RFC3339Nano, e.System.TimeCreated.SystemTime)
	if err != nil {
		return 0
	}
	return at.UnixMilli()
}
