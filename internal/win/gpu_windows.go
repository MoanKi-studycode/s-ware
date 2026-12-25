package win

import (
	"strconv"
	"strings"
	"sync"
	"time"
	"unsafe"
)

var (
	pdh              = dll("pdh.dll")
	procPdhOpen      = pdh.NewProc("PdhOpenQueryW")
	procPdhAdd       = pdh.NewProc("PdhAddEnglishCounterW")
	procPdhCollect   = pdh.NewProc("PdhCollectQueryData")
	procPdhFormatted = pdh.NewProc("PdhGetFormattedCounterArrayW")
)

// gpu giữ phần trăm card đồ họa của từng tiến trình. Bộ đếm của Windows trả lời chậm nên hỏi ở luồng nền.
type gpu struct {
	mu   sync.Mutex
	load map[uint32]float64
}

// counterItem là PDH_FMT_COUNTERVALUE_ITEM_W.
type counterItem struct {
	name   *uint16
	status uint32
	_      uint32
	value  float64
}

func (g *gpu) of(pid uint32) float64 {
	g.mu.Lock()
	defer g.mu.Unlock()
	return g.load[pid]
}

func (g *gpu) watch() {
	for _, p := range []interface{ Find() error }{procPdhOpen, procPdhAdd, procPdhCollect, procPdhFormatted} {
		if p.Find() != nil {
			return
		}
	}
	var query, counter uintptr
	if r, _, _ := procPdhOpen.Call(0, 0, uintptr(unsafe.Pointer(&query))); r != 0 {
		return
	}
	if r, _, _ := procPdhAdd.Call(query, uintptr(unsafe.Pointer(wide(`\GPU Engine(*)\Utilization Percentage`))), 0, uintptr(unsafe.Pointer(&counter))); r != 0 {
		return // máy không có card đồ họa hỗ trợ bộ đếm này
	}
	var buf []byte
	for ; ; time.Sleep(5 * time.Second) {
		if r, _, _ := procPdhCollect.Call(query); r != 0 {
			continue
		}
		const double, noCap, moreData = 0x200, 0x8000, 0x800007D2
		var size, count uint32
		r, _, _ := procPdhFormatted.Call(counter, double|noCap, uintptr(unsafe.Pointer(&size)), uintptr(unsafe.Pointer(&count)), 0)
		if uint32(r) != moreData || size == 0 {
			continue
		}
		if int(size) > len(buf) {
			buf = make([]byte, size+size/4)
		}
		size = uint32(len(buf))
		if r, _, _ = procPdhFormatted.Call(counter, double|noCap, uintptr(unsafe.Pointer(&size)), uintptr(unsafe.Pointer(&count)), uintptr(unsafe.Pointer(&buf[0]))); r != 0 {
			continue
		}
		b := blob{buf, uint64(uintptr(unsafe.Pointer(&buf[0])))}
		uses := map[string]float64{}
		for _, item := range unsafe.Slice((*counterItem)(unsafe.Pointer(&buf[0])), min(int(count), len(buf)/int(unsafe.Sizeof(counterItem{})))) {
			if item.status <= 1 && item.value > 0 {
				uses[b.text(uint64(uintptr(unsafe.Pointer(item.name))))] += item.value
			}
		}
		load := gpuLoads(uses)
		g.mu.Lock()
		g.load = load
		g.mu.Unlock()
	}
}

// gpuLoads cộng theo từng loại việc (3D, tính toán, video...) rồi lấy loại cao nhất, giống Task Manager.
// Tên có dạng "pid_1234_luid_0x..._phys_0_eng_3_engtype_3D".
func gpuLoads(uses map[string]float64) map[uint32]float64 {
	sums := map[string]float64{}
	for name, v := range uses {
		rest, ok := strings.CutPrefix(name, "pid_")
		if !ok {
			continue
		}
		pid, rest, _ := strings.Cut(rest, "_")
		_, kind, _ := strings.Cut(rest, "engtype_")
		sums[pid+"|"+kind] += v
	}
	out := map[uint32]float64{}
	for key, v := range sums {
		id, _, _ := strings.Cut(key, "|")
		pid, err := strconv.ParseUint(id, 10, 32)
		if err == nil {
			out[uint32(pid)] = max(out[uint32(pid)], min(v, 100))
		}
	}
	return out
}
