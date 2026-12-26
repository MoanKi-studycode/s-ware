package engine

import (
	"testing"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

const second = uint64(time.Second / 100)

// tree dựng máy có màn hình nền mở lúc giây 100.
type tree struct{ procs []model.Proc }

func (t *tree) add(pid, parent uint32, at uint64, name string, edit func(*model.Proc)) *tree {
	p := model.Proc{ID: model.ID{PID: pid, Start: at * second}, ParentPID: parent, Name: name, Path: `C:\Program Files\` + name + `\` + name,
		File: &model.FileInfo{Sig: model.Signature{State: model.SigValid, Signer: name}}}
	if starters[name] {
		p.System, p.Path = true, `C:\Windows\`+name
	}
	if edit != nil {
		edit(&p)
	}
	t.procs = append(t.procs, p)
	return t
}

func desktop() *tree {
	return (&tree{}).add(850, 1, 10, "services.exe", nil).add(1000, 850, 11, "svchost.exe", func(p *model.Proc) { p.Services = "Schedule, Themes" }).
		add(1040, 850, 12, "svchost.exe", func(p *model.Proc) { p.Services = "DcomLaunch" }).add(3100, 1, 100, "explorer.exe", nil)
}

func feed(e *Engine, n int, list []model.Proc) map[uint32]model.Row {
	out := map[uint32]model.Row{}
	for _, r := range e.Feed(sample(n, 0, list...)).Rows {
		out[r.ID.PID] = r
	}
	return out
}

func TestFamilyFollowsWhoOpenedIt(t *testing.T) {
	d := desktop().add(10, 3100, 110, "chat.exe", nil).add(11, 10, 111, "helper.exe", nil).add(12, 11, 900, "powershell.exe", nil).
		add(20, 3100, 5000, "editor.exe", nil).add(30, 850, 13, "database.exe", nil).add(40, 1000, 200, "updater.exe", nil).add(50, 1040, 200, "store.exe", nil).
		add(60, 9999, 300, "orphan.exe", nil)
	got := feed(New(), 100, d.procs)
	for pid, want := range map[uint32][2]string{
		10: {"10-", ByLogon}, 11: {"10-", ByLogon}, 12: {"10-", ByLogon}, 20: {"20-", ByYou}, 30: {"30-", ByService}, 40: {"40-", ByTask}, 50: {"50-", ByWindows}, 60: {"60-", ByGone},
	} {
		if r := got[pid]; len(r.Root) < 3 || r.Root[:3] != want[0] || r.By != want[1] {
			t.Errorf("PID %d thuộc nhóm %q do %q mở, muốn %v", pid, r.Root, r.By, want)
		}
	}
}

func TestFamilySurvivesItsLauncher(t *testing.T) {
	e, d := New(), desktop().add(10, 3100, 500, "launcher.exe", nil).add(11, 10, 501, "game.exe", nil).add(12, 11, 502, "overlay.exe", nil)
	root := feed(e, 100, d.procs)[12].Root
	d.procs = append(d.procs[:4], d.procs[5:]...) // trình khởi chạy thoát
	got := feed(e, 102, d.procs)
	if got[11].Root != root || got[12].Root != root || got[12].By != ByYou {
		t.Fatalf("nhóm phải còn nguyên khi trình khởi chạy đã thoát: %+v", got[12])
	}
}

func TestFakeExplorerOwnsWhatItOpens(t *testing.T) {
	d := desktop().add(10, 3100, 500, "explorer.exe", func(p *model.Proc) { p.System, p.Path = false, `C:\Users\An\explorer.exe` }).add(11, 10, 501, "miner.exe", nil)
	if got := feed(New(), 100, d.procs); got[11].Root != got[10].Root {
		t.Fatal("file giả tên explorer.exe phải đứng chung nhóm với thứ nó mở")
	}
}

func TestReusedParentIsNotFamily(t *testing.T) {
	d := desktop().add(10, 3100, 900, "new.exe", nil).add(11, 10, 200, "old.exe", nil)
	if got := feed(New(), 100, d.procs); got[11].Root == got[10].Root {
		t.Fatal("chương trình sinh ra sau không thể là chủ của chương trình có trước")
	}
}

func TestSameProgramJoinsButHostsDoNot(t *testing.T) {
	same := func(path string) func(*model.Proc) { return func(p *model.Proc) { p.Path = path } }
	d := desktop().add(10, 3100, 500, "notes.exe", nil).add(11, 3100, 800, "notes.exe", nil).
		add(20, 3100, 500, "cmd.exe", nil).add(21, 3100, 800, "cmd.exe", nil).
		add(30, 3100, 500, "suite.exe", func(p *model.Proc) { p.File.Sig.Signer = "Hãng A" }).
		add(31, 9999, 501, "suite.exe", func(p *model.Proc) {
			p.File.Sig.Signer, p.Name, p.Path = "Hãng A", "sync.exe", `C:\Program Files\suite.exe\sub\sync.exe`
		}).
		add(32, 9999, 501, "evil.exe", func(p *model.Proc) { p.File.Sig.State, p.Path = model.SigNone, `C:\Program Files\suite.exe\evil.exe` }).
		add(40, 9999, 600, "a.exe", same(`C:\x.exe`)).add(41, 9999, 600, "b.exe", same(`C:\y.exe`))
	got := feed(New(), 100, d.procs)
	joined := func(a, b uint32) bool { return got[a].Root == got[b].Root }
	if !joined(10, 11) || joined(20, 21) || !joined(30, 31) || joined(30, 32) || joined(40, 41) {
		t.Fatalf("gom sai: cùng file %v, cửa sổ dòng lệnh %v, phần phụ %v, file không ký %v, cạnh gốc ổ %v",
			joined(10, 11), joined(20, 21), joined(30, 31), joined(30, 32), joined(40, 41))
	}
}

func TestTaskHostIsRecognisedLate(t *testing.T) {
	e, d := New(), desktop().add(40, 1000, 200, "updater.exe", nil)
	names := d.procs[1].Services
	d.procs[1].Services = "" // tên dịch vụ bên trong được đọc ở luồng nền
	feed(e, 100, d.procs)
	d.procs[1].Services = names
	if by := feed(e, 102, d.procs)[40].By; by != ByTask {
		t.Fatalf("muốn %q, được %q", ByTask, by)
	}
}
