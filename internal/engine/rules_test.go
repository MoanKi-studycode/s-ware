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
	for _, c := range []struct {
		name, path string
		system     bool
		file       *model.FileInfo
		want       string
	}{
		{"file hệ thống thật", sys + "svchost.exe", true, file(model.SigValid, "Microsoft Windows", true), CatWindows},
		{"tự đặt tên Microsoft", sys + "svchost.exe", true, file(model.SigValid, "Microsoft Windows", false), CatApp},
		{"file Microsoft bị chép ra ngoài", `C:\Temp\svchost.exe`, false, file(model.SigValid, "Microsoft Windows", true), CatApp},
		{"nằm trong System32 nhưng không ký", sys + "x.exe", true, file(model.SigNone, "", false), CatUnknown},
		{"chữ ký hỏng", sys + "x.exe", true, file(model.SigBroken, "Microsoft Windows", false), CatUnknown},
		{"chưa kiểm tra xong", sys + "x.exe", true, nil, CatPending},
		{"điều khiển từ xa", `C:\Program Files\TeamViewer\TeamViewer_Service.exe`, false, file(model.SigValid, "TeamViewer Germany GmbH", false), CatRemote},
		{"giả tên phần mềm điều khiển", `C:\Temp\AnyDesk.exe`, false, file(model.SigNone, "", false), CatUnknown},
		{"driver", sys + `DriverStore\FileRepository\nv\nv.exe`, false, file(model.SigValid, "NVIDIA", false), CatDriver},
	} {
		if got := Category(c.path, c.system, c.file); got != c.want {
			t.Errorf("%s: muốn %s, được %s", c.name, c.want, got)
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
