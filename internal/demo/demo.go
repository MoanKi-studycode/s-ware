// Package demo là máy mô phỏng, dùng để xem giao diện và thử chức năng mà không chạm vào máy thật.
package demo

import (
	"math"
	"math/rand/v2"
	"slices"
	"sync"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

const (
	Cores    = 8
	memTotal = 16 << 30
	mb       = 1 << 20
	sys32    = `C:\Windows\System32\`
	home     = `C:\Users\An\`
)

// newAfter là lúc một chương trình tự thêm mình vào mục khởi động, để xem được phần báo mục mới.
const newAfter = 45 * time.Second

type app struct {
	model.Proc
	load  float64 // phần trăm toàn máy
	wave  float64 // độ dao động quanh load
	after time.Duration
	gpu   float64 // phần trăm card đồ họa trên mỗi phần trăm CPU
	net   float64 // byte mỗi giây
}

// Machine là một máy giả. An toàn khi gọi từ nhiều luồng.
type Machine struct {
	mu     sync.Mutex
	rng    *rand.Rand
	born   time.Time
	last   time.Time
	now    func() time.Time
	apps   []*app
	total  time.Duration
	idle   time.Duration
	out    model.Sample
	odd    bool              // có chương trình lạ
	late   bool              // một mục khởi động vừa tự thêm mình vào
	states map[string]string // trạng thái người dùng đã đổi
	gone   map[string]bool   // file thừa và file lạ đã dọn

	changes chan string
}

// New tạo máy giả. strange thêm vài chương trình có dấu hiệu lạ.
func New(strange bool) *Machine { return newAt(strange, time.Now) }

func newAt(strange bool, now func() time.Time) *Machine {
	m := &Machine{rng: rand.New(rand.NewPCG(1, 2)), now: now, born: now(), last: now(), states: map[string]string{}, gone: map[string]bool{}, changes: make(chan string, 4)}
	m.windows()
	m.user()
	if m.odd = strange; strange {
		m.strange()
		time.AfterFunc(newAfter, func() {
			m.mu.Lock()
			m.late = true
			m.mu.Unlock()
			m.changes <- "startup"
		})
	}
	return m
}

func (m *Machine) add(pid, parent uint32, name, path string, load, wave float64, mem uint64, threads uint32) *app {
	age := time.Duration(9000-min(int(pid), 8900)) * time.Second
	a := &app{load: load, wave: wave}
	a.Proc = model.Proc{
		ID: model.ID{PID: pid, Start: filetime(m.born.Add(-age))}, ParentPID: parent,
		Name: name, Path: path, Mem: mem, Working: mem + mem/3, Commit: mem + mem/5,
		Threads: threads, Handles: threads * 21, User: "An", Arch: "x64",
	}
	m.apps = append(m.apps, a)
	return a
}

func (m *Machine) windows() {
	core := func(pid, parent uint32, name string, load float64, mem uint64, threads uint32) {
		a := m.add(pid, parent, name, sys32+name, load, load/3, mem, threads)
		a.System, a.Locked = true, true
	}
	s := m.add(4, 0, "System", "", 0.4, 0.2, 1*mb, 210)
	s.Locked = true
	core(520, 4, "smss.exe", 0, 1*mb, 2)
	core(700, 520, "csrss.exe", 0.1, 2*mb, 14)
	core(780, 520, "wininit.exe", 0, 1*mb, 2)
	core(850, 780, "services.exe", 0.1, 7*mb, 9)
	core(870, 780, "lsass.exe", 0.1, 11*mb, 12)
	core(960, 520, "winlogon.exe", 0, 3*mb, 5)
	core(1300, 960, "dwm.exe", 1.2, 96*mb, 22)
	for i, mem := range []uint64{14, 9, 22, 6, 31, 4, 12, 5, 8, 17, 3, 7} {
		core(uint32(1000+i*40), 850, "svchost.exe", 0.1, mem*mb, uint32(4+i))
	}
	open := func(pid, parent uint32, name, path string, load float64, mem uint64, threads uint32) {
		m.add(pid, parent, name, path+name, load, load/2, mem, threads).System = true
	}
	open(3100, 960, "explorer.exe", `C:\Windows\`, 0.6, 118*mb, 74)
	open(3300, 1000, "RuntimeBroker.exe", sys32, 0, 9*mb, 3)
	open(3340, 1000, "SearchHost.exe", `C:\Windows\SystemApps\MicrosoftWindows.Client.CBS_cw5n1h2txyewy\`, 0, 84*mb, 40)
	open(3380, 1000, "StartMenuExperienceHost.exe", `C:\Windows\SystemApps\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\`, 0, 28*mb, 14)
	open(2100, 850, "spoolsv.exe", sys32, 0, 6*mb, 8)
	open(3420, 3100, "Taskmgr.exe", sys32, 0.8, 46*mb, 18)
}

func (m *Machine) user() {
	chrome := `C:\Program Files\Google\Chrome\Application\chrome.exe`
	m.add(5200, 3100, "chrome.exe", chrome, 1.8, 1.2, 212*mb, 42).net = 900e3
	for i, mem := range []uint64{388, 241, 176, 133, 92, 71} {
		m.add(uint32(5240+i*20), 5200, "chrome.exe", chrome, 0.6, 0.6, mem*mb, 16)
	}
	m.add(5600, 3100, "Zalo.exe", home+`AppData\Local\Programs\Zalo\Zalo.exe`, 0.5, 0.4, 184*mb, 38).net = 12e3
	m.add(5640, 5600, "Zalo.exe", home+`AppData\Local\Programs\Zalo\Zalo.exe`, 0.2, 0.2, 96*mb, 20)
	m.add(5900, 3100, "Code.exe", home+`AppData\Local\Programs\Microsoft VS Code\Code.exe`, 1.4, 1, 326*mb, 34)
	m.add(6100, 3100, "UniKeyNT.exe", `C:\Program Files\UniKey\UniKeyNT.exe`, 0, 0, 3*mb, 2)
	m.add(2400, 850, "MsMpEng.exe", `C:\ProgramData\Microsoft\Windows Defender\Platform\4.18.26110.6-0\MsMpEng.exe`, 0.9, 0.9, 204*mb, 36).Locked = true
	vm := m.add(6400, 850, "vmmemWSL", "", 0.3, 0.2, 4800*mb, 26)
	vm.System, vm.Locked = true, true
	m.add(6300, 3100, "EVKey64.exe", `D:\Tien ich\EVKey\EVKey64.exe`, 0, 0, 4*mb, 3).Suspended = true
}

// strange dựng các tình huống mà bản sau phải nhận ra. Bản này chỉ cần hiển thị đúng, không phán xét.
func (m *Machine) strange() {
	m.add(7100, 3100, "svchost.exe", home+`AppData\Local\Temp\svchost.exe`, 34, 3, 412*mb, 9).gpu = 2
	m.add(7200, 3100, "hoadon\u202efdp.exe", home+`Downloads\hoadon`+"\u202e"+`fdp.exe`, 0.1, 0.1, 18*mb, 4)
	zalo := m.add(7300, 3100, "ZaloCall.exe", home+`AppData\Local\Programs\Zalo\ZaloCall.exe`, 0.2, 0.1, 40*mb, 6)
	dll := home + `AppData\Local\Programs\Zalo\version.dll`
	zalo.Side = []model.Module{{Path: dll, File: &model.FileInfo{Size: 90 << 10, Sig: model.Signature{State: model.SigNone}}}}
	m.add(7400, 3100, "OneDrive.exe", home+`AppData\Local\Microsoft\OneDrive\OneDrive.exe`, 0.3, 0.2, 52*mb, 9).Swapped = true
	m.add(7500, 3100, "EarnApp.exe", `C:\Program Files (x86)\EarnApp\EarnApp.exe`, 0.6, 0.4, 88*mb, 21).net = 300e3
	late := m.add(8800, 7100, "updater.exe", home+`AppData\Roaming\WinUpdate\updater.exe`, 6, 2, 64*mb, 6)
	late.after = 12 * time.Second
	late.ID.Start = filetime(m.born.Add(late.after))
}

func (m *Machine) Sample() (*model.Sample, error) {
	m.mu.Lock()
	defer m.mu.Unlock()
	now := m.now()
	whole := now.Sub(m.last) * Cores
	seconds := now.Sub(m.last).Seconds()
	m.last = now
	m.total += whole

	var busy time.Duration
	used := uint64(3 << 30) // phần nhân và bộ nhớ dùng chung
	m.out.Procs = m.out.Procs[:0]
	for _, a := range m.apps {
		if now.Sub(m.born) < a.after {
			continue
		}
		if a.File == nil && a.Path != "" {
			a.File = fileOf(a.Path, a.System)
		}
		if !a.Suspended {
			a.Read += uint64(a.load * 40_000 * m.rng.Float64())
			a.Written += uint64(a.load * 20_000 * m.rng.Float64())
			pct := math.Max(0, a.load+a.wave*(2*m.rng.Float64()-1))
			spent := time.Duration(float64(whole) * pct / 100)
			a.CPUTime += spent
			busy += spent
			a.GPU = pct * a.gpu
			a.Net += uint64(a.net * seconds * 2 * m.rng.Float64())
		}
		used += a.Mem
		m.out.Procs = append(m.out.Procs, a.Proc)
	}
	m.idle += whole - min(busy, whole)
	m.out.At, m.out.CPUIdle, m.out.CPUTotal = now, m.idle, m.total
	m.out.MemUsed, m.out.MemTotal = used, memTotal
	m.hardware(whole, busy)
	return &m.out, nil
}

func (m *Machine) with(id model.ID, do func(i int, a *app)) error {
	m.mu.Lock()
	defer m.mu.Unlock()
	for i, a := range m.apps {
		if a.ID != id {
			continue
		}
		if a.Locked {
			return model.ErrLocked
		}
		do(i, a)
		return nil
	}
	return model.ErrGone
}

func (m *Machine) Stop(id model.ID) error {
	return m.with(id, func(i int, _ *app) { m.apps = append(m.apps[:i], m.apps[i+1:]...) })
}

// Linux và StopLinux giả một bản Ubuntu đang chạy.
func (m *Machine) Linux() ([]string, error) {
	m.mu.Lock()
	defer m.mu.Unlock()
	if slices.ContainsFunc(m.apps, isVM) {
		return []string{"Ubuntu"}, nil
	}
	return []string{}, nil
}

func (m *Machine) StopLinux() error {
	m.mu.Lock()
	defer m.mu.Unlock()
	m.apps = slices.DeleteFunc(m.apps, isVM)
	return nil
}

func isVM(a *app) bool { return a.Name == "vmmemWSL" }

func (m *Machine) Suspend(id model.ID) error {
	return m.with(id, func(_ int, a *app) { a.Suspended = true })
}

func (m *Machine) Resume(id model.ID) error {
	return m.with(id, func(_ int, a *app) { a.Suspended = false })
}

// filetime đổi sang gốc thời gian 1601 của Windows, để máy giả dùng chung đường tính với máy thật.
func filetime(t time.Time) uint64 { return uint64(t.UnixNano()/100) + 116444736000000000 }
