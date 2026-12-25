package engine

import (
	"testing"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

func file(state, signer string, ms bool) *model.FileInfo {
	return &model.FileInfo{Title: "Tên tự khai", Sig: model.Signature{State: state, Signer: signer, Microsoft: ms}}
}

func TestCategory(t *testing.T) {
	const sys = `C:\Windows\System32\`
	ms, fake, other := file(model.SigValid, "Microsoft Windows", true), file(model.SigValid, "Microsoft Windows", false), file(model.SigValid, "Hãng khác", false)
	none, broken := file(model.SigNone, "", false), file(model.SigBroken, "Microsoft Windows", false)
	for _, c := range []struct {
		name string
		in   thing
		want string
	}{
		{"file lõi thật", thing{path: sys + "svchost.exe", system: true, core: true, file: ms}, CatCore},
		{"file Windows thường", thing{path: sys + "notepad.exe", system: true, file: ms}, CatWindows},
		{"tự đặt tên Microsoft", thing{path: sys + "svchost.exe", system: true, core: true, file: fake}, CatApp},
		{"file Microsoft bị chép ra ngoài", thing{path: `C:\Temp\svchost.exe`, core: true, file: ms}, CatApp},
		{"nằm trong System32 nhưng không ký", thing{path: sys + "x.exe", system: true, core: true, file: none}, CatUnknown},
		{"chữ ký hỏng", thing{path: sys + "x.exe", system: true, file: broken}, CatUnknown},
		{"chưa kiểm tra xong", thing{path: sys + "x.exe", system: true}, CatPending},
		{"lệnh viết thẳng cho powershell", thing{path: sys + `WindowsPowerShell\v1.0\powershell.exe`, system: true, core: true, inline: true, file: ms}, CatUnknown},
		{"phần mềm diệt virus", thing{path: `C:\Program Files\AV\av.exe`, guard: true, file: other}, CatSecurity},
		{"file không ký trong thư mục diệt virus", thing{path: `C:\Program Files\AV\x.exe`, guard: true, file: none}, CatUnknown},
		{"driver", thing{path: sys + `DriverStore\FileRepository\nv\nv.exe`, system: true, file: other}, CatSecurity},
		{"thư mục giả tên DriverStore", thing{path: `C:\Temp\DriverStore\FileRepository\nv.exe`, file: other}, CatApp},
		{"điều khiển từ xa", thing{path: `C:\Program Files\TeamViewer\TeamViewer_Service.exe`, file: other}, CatRemote},
		{"Quick Assist của Windows", thing{path: sys + "QuickAssist.exe", system: true, file: ms}, CatRemote},
		{"giả tên phần mềm điều khiển", thing{path: `C:\Temp\AnyDesk.exe`, file: none}, CatUnknown},
		{"trình cập nhật", thing{path: `C:\Program Files\X\XUpdater.exe`, file: other}, CatBackground},
		{"trình cập nhật không ký", thing{path: `C:\Users\a\updater.exe`, file: none}, CatUnknown},
		{"ứng dụng thường", thing{path: `C:\Program Files\X\x.exe`, file: other}, CatApp},
	} {
		if got := c.in.category(); got != c.want {
			t.Errorf("%s: muốn %s, được %s", c.name, c.want, got)
		}
	}
}

func TestServiceGroups(t *testing.T) {
	ms := file(model.SigValid, "Microsoft Windows", true)
	for _, c := range []struct {
		name, path string
		system     bool
		file       *model.FileInfo
		want       string
	}{
		{"RpcSs", `C:\Windows\System32\rpcss.dll`, true, ms, CatCore},
		{"TextInputManagementService_3a5f2", `C:\Windows\System32\t.dll`, true, ms, CatCore},
		{"wscsvc", `C:\Windows\System32\wscsvc.dll`, true, ms, CatSecurity},
		{"Spooler", `C:\Windows\System32\spoolsv.exe`, true, ms, CatWindows},
		// Mã độc chiếm tên dịch vụ quen thuộc: không được khóa lại thành "chỉ xem".
		{"RpcSs", `C:\ProgramData\x.dll`, false, file(model.SigValid, "Microsoft Windows", false), CatApp},
		{"wscsvc", `C:\ProgramData\x.dll`, false, file(model.SigNone, "", false), CatUnknown},
	} {
		s := model.Service{Name: c.name, Path: c.path, System: c.system, File: c.file}
		if Service(&s); s.Category != c.want || s.Locked != (c.want == CatCore) {
			t.Errorf("%s %s: muốn %s, được %s, khóa %v", c.name, c.path, c.want, s.Category, s.Locked)
		}
	}
}

func TestTaskGroups(t *testing.T) {
	ms, none := file(model.SigValid, "Microsoft Windows", true), file(model.SigNone, "", false)
	const sys, scan, defrag = `C:\Windows\System32\`, `\Microsoft\Windows\UpdateOrchestrator\Scan`, `\Microsoft\Windows\Defrag\ScheduledDefrag`
	windows := func(name string) model.Step {
		return model.Step{Command: name, Program: sys + name, System: true, File: ms}
	}
	hidden := model.Step{Command: "ẩn", Program: `C:\Users\a\x.exe`, File: none}
	inline := windows("powershell.exe")
	inline.Inline = true
	for _, c := range []struct {
		name, path string
		steps      []model.Step
		want       string
	}{
		{"cập nhật Windows", scan, []model.Step{windows("usoclient.exe")}, CatCore},
		{"chống phân mảnh", defrag, []model.Step{windows("defrag.exe")}, CatWindows},
		{"nhiều lệnh của Windows", defrag, []model.Step{windows("a.exe"), windows("b.exe")}, CatWindows},
		{"núp trong thư mục của Windows", scan, []model.Step{hidden}, CatUnknown},
		{"núp sau powershell", scan, []model.Step{inline}, CatUnknown},
		{"giấu lệnh thứ hai", scan, []model.Step{windows("usoclient.exe"), hidden}, CatUnknown},
		{"không có lệnh nào", scan, nil, CatUnknown},
	} {
		got := model.Task{Path: c.path, Steps: c.steps}
		if Task(&got); got.Category != c.want || got.Locked != (c.want == CatCore) {
			t.Errorf("%s: muốn %s, được %s", c.name, c.want, got.Category)
		}
		if c.name == "giấu lệnh thứ hai" && (got.Program != hidden.Program || len(got.Also) != 1) {
			t.Errorf("phải nêu đúng lệnh đáng ngờ: %+v", got)
		}
	}
}

func TestTitleNeedsSignature(t *testing.T) {
	for state, want := range map[string]string{model.SigValid: "Tên tự khai", model.SigNone: "", model.SigBroken: "", model.SigUntrusted: "", model.SigUnknown: ""} {
		p := proc(1, 1, 0)
		p.File = file(state, "x", false)
		if got := New().Feed(sample(1, 0, p)).Rows[0]; got.Title != want || got.Sig != state {
			t.Errorf("%s: %+v", state, got)
		}
	}
}

func TestRates(t *testing.T) {
	e := New()
	at := func(n int, read, disk, idle uint64) *model.State {
		p := proc(1, 1, 0)
		p.Read = read
		s := sample(n, time.Second, p)
		s.MemUsed, s.MemTotal = 1, 4
		s.Cores = []model.CoreTime{{Idle: time.Duration(idle), Total: time.Duration(n * 100)}}
		s.Disks = []model.Disk{{Name: "Ổ 0", Read: disk, Idle: int64(idle), Clock: int64(n * 100)}}
		s.Nets = []model.Net{{Name: "Wi-Fi", Recv: disk, Sent: disk / 2}}
		return e.Feed(s)
	}
	at(1, 5<<20, 9000, 100)
	st := at(3, 7<<20, 13000, 250)
	if r := st.Rows[0]; r.Read != 1<<20 {
		t.Errorf("đọc 2 MB trong 2 giây phải là 1 MB/s, được %d", r.Read)
	}
	p := st.Now
	if p.Mem != 25 || p.Cores[0] != 25 || p.Disks[0] != [3]float64{25, 2000, 0} || p.Nets[0] != [2]float64{2000, 1000} {
		t.Errorf("sai số liệu máy: %+v", p)
	}
	if len(st.History) != 1 {
		t.Fatalf("lần chụp đầu chưa có gì để vẽ: %d điểm", len(st.History))
	}
	// Bộ đếm về 0 khi card mạng khởi động lại: không được thành con số khổng lồ.
	if st = at(4, 0, 0, 300); st.Rows[0].Read > 1<<20 || st.Now.Nets[0][0] != 0 {
		t.Errorf("bộ đếm lùi phải cho tốc độ 0: %+v", st.Now)
	}
}

func TestHistory(t *testing.T) {
	e := New()
	var kept *model.State
	for n := 1; n <= historySize+20; n++ {
		s := sample(n, 0)
		s.Disks = []model.Disk{{Name: "Ổ 0"}}
		st := e.Feed(s)
		if n == 50 {
			kept = st
		}
		if len(st.History) > historySize {
			t.Fatalf("giữ quá nhiều điểm: %d", len(st.History))
		}
	}
	if len(kept.History) != 49 || kept.History[48].At != kept.Now.At {
		t.Fatal("trạng thái đã trả ra không được đổi về sau")
	}
	s := sample(historySize+21, 0)
	s.Disks = []model.Disk{{Name: "Ổ 1"}}
	if st := e.Feed(s); len(st.History) != 0 {
		t.Fatal("đổi ổ đĩa thì phải vẽ lại từ đầu")
	}
}
