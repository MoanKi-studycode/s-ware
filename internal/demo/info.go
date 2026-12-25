package demo

import (
	"errors"
	"strings"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// hardware điền phần cứng giả. Gọi khi đang giữ m.mu.
func (m *Machine) hardware(whole, busy time.Duration) {
	o := &m.out
	o.HW = model.Hardware{CPU: "CPU mô phỏng", MHz: 2800, Cores: Cores / 2, Threads: Cores}
	o.Uptime, o.Cached = o.At.Sub(m.born)+9000*time.Second, 5<<30
	o.Commit, o.CommitLimit, o.Paged, o.NonPaged = o.MemUsed+2<<30, 20<<30, 600*mb, 400*mb
	o.Threads, o.Handles = 0, 0
	for _, p := range o.Procs {
		o.Threads, o.Handles = o.Threads+p.Threads, o.Handles+p.Handles
	}
	if o.Cores == nil {
		o.Cores = make([]model.CoreTime, Cores)
		o.Disks = []model.Disk{{Name: "Ổ 0 (C: D:)", Model: "SSD mô phỏng", Size: 512e9}}
		o.Nets = []model.Net{{Name: "Wi-Fi", Model: "Card mạng mô phỏng", WiFi: true, Speed: 866e6}}
	}
	each := whole / Cores
	for i := range o.Cores {
		used := min(time.Duration(float64(busy)/Cores*(0.5+m.rng.Float64())), each)
		o.Cores[i].Total += each
		o.Cores[i].Idle += each - used
	}
	share := m.rng.Float64() * 0.3
	bytes := func(most float64) uint64 { return uint64(most * share * each.Seconds()) }
	d, n := &o.Disks[0], &o.Nets[0]
	d.Clock += int64(each)
	d.Idle += int64(float64(each) * (1 - share))
	d.Read, d.Write = d.Read+bytes(30e6), d.Write+bytes(12e6)
	n.Recv, n.Sent = n.Recv+bytes(4e6), n.Sent+bytes(600e3)
}

func fileOf(path string, system bool) *model.FileInfo {
	f := &model.FileInfo{Size: 1 << 20, Modified: 1_760_000_000_000, Sig: model.Signature{State: model.SigNone, Code: 0x800B0100}}
	signed := func(title, signer string, ms bool) *model.FileInfo {
		f.Title, f.Company, f.Version = title, signer, "1.0"
		f.Sig = model.Signature{State: model.SigValid, Signer: signer, Microsoft: ms}
		return f
	}
	switch low := strings.ToLower(path); {
	case system:
		return signed("", "Microsoft Windows", true)
	case strings.Contains(low, "chrome"):
		return signed("Google Chrome", "Google LLC", false)
	case strings.Contains(low, "zalo"):
		return signed("Zalo", "VNG Corporation", false)
	case strings.Contains(low, "vs code"):
		return signed("Visual Studio Code", "Microsoft Corporation", true)
	case strings.Contains(low, "defender"):
		return signed("Antimalware Service Executable", "Microsoft Windows Publisher", true)
	}
	return f
}

func (m *Machine) Detail(id model.ID) (*model.Detail, error) {
	m.mu.Lock()
	defer m.mu.Unlock()
	for _, a := range m.apps {
		if a.ID == id {
			return &model.Detail{CommandLine: `"` + a.Path + `"`, Priority: "normal", File: a.File, Conns: []model.Conn{}}, nil
		}
	}
	return nil, model.ErrGone
}

func (m *Machine) Services() ([]model.Service, error) {
	one := func(name, display, state, start, path string, system bool) model.Service {
		return model.Service{Name: name, Display: display, State: state, Start: start, User: "LocalSystem",
			Path: path, Command: path, System: system, File: fileOf(path, system)}
	}
	return []model.Service{
		one("Dnscache", "DNS Client", "running", "trigger", sys32+"dnsrslvr.dll", true),
		one("Spooler", "Print Spooler", "running", "auto", sys32+"spoolsv.exe", true),
		one("gupdate", "Google Update Service", "stopped", "delayed", `C:\Program Files\Google\Chrome\updater.exe`, false),
		one("WinUpdateHelper", "WinUpdateHelper", "running", "auto", home+`AppData\Roaming\WinUpdate\updater.exe`, false),
	}, nil
}

func (m *Machine) Startup() ([]model.Startup, error) {
	one := func(name, path, from string, on bool) model.Startup {
		return model.Startup{Name: name, Command: `"` + path + `"`, Path: path, From: from, Enabled: on, File: fileOf(path, false)}
	}
	return []model.Startup{
		one("Zalo", home+`AppData\Local\Programs\Zalo\Zalo.exe`, "user", true),
		one("UniKey", `C:\Program Files\UniKey\UniKeyNT.exe`, "machine", true),
		one("WinUpdate", home+`AppData\Roaming\WinUpdate\updater.exe`, "user", true),
	}, nil
}

func (m *Machine) Tasks() ([]model.Task, error) {
	one := func(path, when, program string, system bool) model.Task {
		return model.Task{Path: path, State: "ready", Enabled: true, Triggers: []string{when}, User: "SYSTEM",
			LastRun: m.born.UnixMilli(), Steps: []model.Step{{Command: program, Program: program, System: system, File: fileOf(program, system)}}}
	}
	hidden := one(`\WinUpdateHelper`, "logon", home+`AppData\Roaming\WinUpdate\updater.exe`, false)
	hidden.Hidden, hidden.User = true, "Demo"
	return []model.Task{
		one(`\Microsoft\Windows\Defrag\ScheduledDefrag`, "time", sys32+"defrag.exe", true),
		one(`\GoogleUpdateTaskMachine`, "time", `C:\Program Files\Google\Chrome\updater.exe`, false),
		hidden,
	}, nil
}

func (m *Machine) Icon(string) ([]byte, error) {
	return nil, errors.New("máy mô phỏng không có biểu tượng")
}

func (m *Machine) Reveal(string) error { return nil }
