package engine

import (
	"slices"
	"testing"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// state dựng trạng thái đã đo đủ lâu, mỗi dòng là một nhóm riêng nếu không ghi Root.
func state(rows ...model.Row) *model.State {
	st := &model.State{Machine: model.Machine{MemTotal: 16 << 30}}
	for i, r := range rows {
		if r.ID.PID == 0 {
			r.ID = model.ID{PID: uint32(100 + i), Start: uint64(i + 1)}
		}
		if r.Root == "" {
			r.Root = r.ID.String()
		}
		st.Rows = append(st.Rows, r)
		st.Usage = append(st.Usage, model.Usage{CPU: r.CPU, GPU: r.GPU, Span: usageOver})
	}
	return st
}

func TestHeavyIsJudgedByGroupAndAverage(t *testing.T) {
	st := state(
		model.Row{ID: model.ID{PID: 1, Start: 1}, Name: "web.exe", CPU: 3, Category: CatApp, Window: "Trang chủ"},
		model.Row{ID: model.ID{PID: 2, Start: 2}, Name: "web.exe", CPU: 3, Category: CatApp, Root: "1-1"},
		model.Row{Name: "light.exe", CPU: 4, Category: CatApp},
		model.Row{Name: "sync.exe", Mem: 3 << 30, Category: CatBackground},
		model.Row{Name: "dwm.exe", CPU: 9, Category: CatCore, Locked: true},
		model.Row{Name: "odd.exe", Path: "x", CPU: 30, Category: CatUnknown, Window: "Cửa sổ"},
		model.Row{Name: "vmmemWSL", Mem: 4 << 30, Category: CatUnknown}, // vmwp.exe đã thoát nhưng RAM chưa được trả lại
		model.Row{Name: "la.exe", Mem: 4 << 30, Category: CatUnknown},
	)
	got := map[string]string{}
	for _, h := range Check(st, nil, nil).Heavy {
		got[h.Root] = h.Say
	}
	want := map[string]string{"1-1": "yours", "103-4": "idle", "104-5": "core", "105-6": "unknown", "106-7": "wsl", "107-8": "blank"}
	if len(got) != len(want) {
		t.Fatalf("muốn %v, được %v", want, got)
	}
	for k, v := range want {
		if got[k] != v {
			t.Errorf("%s: muốn %q, được %q", k, v, got[k])
		}
	}
	for i := range st.Usage {
		st.Usage[i].Span = 5 * time.Second
	}
	if n := len(Check(st, nil, nil).Heavy); n != 0 {
		t.Fatalf("mới đo 5 giây thì chưa được kết luận, có %d mục", n)
	}
}

func TestSpareNeverSuggestsWhatProtectsTheMachine(t *testing.T) {
	file := func(signer string) *model.FileInfo {
		return &model.FileInfo{Sig: model.Signature{State: model.SigValid, Signer: signer}}
	}
	st := state(model.Row{ID: model.ID{PID: 9, Start: 1}, Name: "db.exe", Mem: 900 << 20, CPU: 2, Category: CatApp, Services: "Database"},
		model.Row{ID: model.ID{PID: 10, Start: 1}, Name: "svchost.exe", Mem: 50 << 20, Category: CatCore, Locked: true, Services: "DiagTrack, Themes, Dhcp"})
	run := func(name, cat string, pid uint32) model.Service {
		return model.Service{Name: name, Display: name, State: "running", Start: "auto", Category: cat, PID: pid, File: file("x")}
	}
	stopped, protected, odd := run("Stopped", CatApp, 0), run("Guarded", CatApp, 0), run("Odd", CatApp, 0)
	stopped.State, protected.Protected, odd.Risk = "stopped", true, &model.Risk{Level: "warn"}
	got := Check(st, []model.Service{run("Database", CatApp, 9), run("DiagTrack", CatWindows, 10), run("Themes", CatWindows, 10), run("Dhcp", CatCore, 10),
		run("Antivirus", CatSecurity, 0), run("Mystery", CatUnknown, 0), run("AnyDesk", CatRemote, 0), run("New", CatPending, 0), stopped, protected, odd}, nil).Spare
	var names []string
	for _, x := range got {
		names = append(names, x.Name)
	}
	if !slices.Equal(names, []string{"Database", "DiagTrack"}) {
		t.Fatalf("chỉ được gợi ý Database rồi DiagTrack, được %v", names)
	}
	if got[0].Mem != 900<<20 || got[1].Shared != 2 || got[1].Mem != 0 {
		t.Fatalf("dịch vụ nằm chung tiến trình không được nhận hết RAM của tiến trình đó: %+v", got)
	}
}

func TestSpareStartupFindsTheRealApp(t *testing.T) {
	dir := `C:\Users\An\AppData\Local\Chat\`
	file := &model.FileInfo{Title: "Chat", Sig: model.Signature{State: model.SigValid, Signer: "Hãng C"}}
	st := state(model.Row{Name: "Chat.exe", Path: dir + `app-1\Chat.exe`, Signer: "Hãng C", Mem: 400 << 20, Category: CatApp},
		model.Row{Name: "Chat.exe", Path: dir + `app-1\Fake.exe`, Mem: 1 << 30, Category: CatUnknown},
		model.Row{Name: "S-ware.exe", Path: `E:\S-ware\S-ware.exe`, Category: CatApp, Locked: true})
	item := func(id, path string) model.Startup {
		return model.Startup{ID: id, Name: id, Path: path, From: "user", Enabled: true, Category: CatApp, File: file}
	}
	off := item("tắt", dir+"Update.exe")
	off.Enabled = false
	got := Check(st, nil, []model.Startup{item("chat", dir+"Update.exe"), item("không chạy", `C:\Program Files\Khac\k.exe`), item("chính mình", `E:\S-ware\S-ware.exe`), off}).Spare
	if len(got) != 1 || got[0].ID != "chat" || got[0].Mem != 400<<20 || got[0].Root != "100-1" {
		t.Fatalf("chỉ được gợi ý ứng dụng đang chạy, tính đúng RAM của nó: %+v", got)
	}
}

func TestUsageForgetsSlowlyButNotForever(t *testing.T) {
	var u usage
	u.add(2*time.Second, 100, 0, 0, 0)
	for range 4 {
		u.add(2*time.Second, 0, 0, 0, 0)
	}
	if !near(u.cpu, 20) {
		t.Fatalf("mới đo 10 giây thì phải là trung bình cộng, được %v", u.cpu)
	}
	for range 600 {
		u.add(2*time.Second, 0, 0, 0, 0)
	}
	if u.cpu > 0.1 {
		t.Fatalf("nghỉ 20 phút phải về gần 0, còn %v", u.cpu)
	}
}

func TestSpareServiceCountsOnlyWhatItWouldFree(t *testing.T) {
	run := func(name, cat, path string, pid uint32) model.Service {
		return model.Service{Name: name, Display: name, State: "running", Start: "auto", Category: cat, PID: pid, Path: path,
			File: &model.FileInfo{Sig: model.Signature{State: model.SigValid, Signer: "Hãng G"}}}
	}
	st := state(
		model.Row{ID: model.ID{PID: 1, Start: 1}, Name: "gsvc.exe", Mem: 60 << 20, Category: CatApp, Services: "Game"},
		model.Row{ID: model.ID{PID: 2, Start: 2}, Name: "gnet.exe", Mem: 20 << 20, Category: CatApp, Services: "GameNet", Root: "1-1"},
		model.Row{ID: model.ID{PID: 3, Start: 3}, Name: "tiny.exe", Mem: 1 << 20, Category: CatApp, Services: "Tiny"},
		model.Row{ID: model.ID{PID: 4, Start: 4}, Name: "chat-svc.exe", Mem: 30 << 20, Category: CatApp, Services: "Chat"},
		model.Row{ID: model.ID{PID: 5, Start: 5}, Name: "chat.exe", Mem: 1 << 30, Category: CatApp, Window: "Trò chuyện", Root: "4-4"},
	)
	got := Check(st, []model.Service{run("Game", CatApp, "", 1), run("GameNet", CatApp, "", 2), run("Tiny", CatApp, "", 3), run("Chat", CatApp, "", 4)}, nil).Spare
	if len(got) != 2 || got[0].ID != "Game" || got[0].Mem != 60<<20 || got[1].Mem != 20<<20 {
		t.Fatalf("mỗi dịch vụ chỉ nhận phần của nó, bỏ mục quá nhỏ và ứng dụng đang mở: %+v", got)
	}
}

// Tiến trình không có file thì không bao giờ có chữ ký, nên không được để người dùng chờ mãi.
func TestNoFileIsNotPending(t *testing.T) {
	if got := ofProc(&model.Proc{Name: "vmmemWSL"}); got != CatUnknown {
		t.Errorf("được %q", got)
	}
	if got := ofProc(&model.Proc{Name: "a.exe", Path: `C:\a.exe`}); got != CatPending {
		t.Errorf("có file mà chưa xét xong: %q", got)
	}
	if got := ofProc(&model.Proc{Name: "System", Locked: true}); got != CatCore {
		t.Errorf("phần của nhân: %q", got)
	}
}

func TestHeavyVirtualMachine(t *testing.T) {
	st := state(
		model.Row{ID: model.ID{PID: 1, Start: 1}, Name: "vmcompute.exe", Category: CatWindows, System: true, Microsoft: true},
		model.Row{ID: model.ID{PID: 2, Start: 2}, Name: "vmmem", Mem: 8 << 30, Category: CatWindows, System: true, Root: "1-1"},
		model.Row{Name: "vmmemWSL", Path: `C:\Temp\vmmemWSL`, Mem: 8 << 30, Category: CatUnknown},
		model.Row{Name: "vmmem.exe", Path: `C:\Temp\vmmem.exe`, Mem: 8 << 30, Category: CatUnknown},
	)
	for _, h := range Check(st, nil, nil).Heavy {
		if want := map[string]string{"1-1": "vm"}[h.Root]; want != "" && h.Say != want || want == "" && h.Say != "unknown" {
			t.Errorf("%s: được %q", h.Root, h.Say)
		}
	}
}

func TestVirtualMachineNamesItsUser(t *testing.T) {
	// Đúng như trên máy thật: vmmemWSL không có file nên không có chữ ký, và chưa bao giờ được xét xong.
	st := state(
		model.Row{ID: model.ID{PID: 1, Start: 1}, Name: "vmcompute.exe", Path: "x", Category: CatWindows, System: true, Microsoft: true},
		model.Row{ID: model.ID{PID: 2, Start: 2}, Name: "vmwp.exe", Path: "x", Category: CatWindows, System: true, Microsoft: true, Parent: "1-1", Root: "1-1"},
		model.Row{ID: model.ID{PID: 3, Start: 3}, Name: "vmmemWSL", Mem: 8 << 30, Category: CatPending, Parent: "2-2", Root: "1-1"},
		model.Row{ID: model.ID{PID: 4, Start: 4}, Name: "Docker Desktop.exe", Path: "x", Category: CatApp},
		model.Row{ID: model.ID{PID: 5, Start: 5}, Name: "wsl.exe", Path: "x", Category: CatApp, Microsoft: true, Root: "4-4"},
		model.Row{ID: model.ID{PID: 6, Start: 6}, Name: "wsl.exe", Path: "x", Category: CatApp, Microsoft: true, Root: "4-4"},
		model.Row{ID: model.ID{PID: 7, Start: 7}, Name: "wsl.exe", Path: "x", Category: CatUnknown},                 // mượn tên
		model.Row{ID: model.ID{PID: 8, Start: 8}, Name: "vmmemWSL", Category: CatPending, Parent: "7-7"},            // không do Windows mở
		model.Row{ID: model.ID{PID: 9, Start: 9}, Name: "vmmemWSL", Path: "x", Category: CatUnknown, Parent: "2-2"}, // có file, nên không phải máy ảo
	)
	vmUsers(st.Rows)
	got := Check(st, nil, nil).Heavy
	if len(got) != 1 || got[0].Say != "wsl" || !slices.Equal(got[0].Users, []string{"4-4"}) {
		t.Fatalf("phải chỉ ra đúng Docker, một lần: %+v", got)
	}
	if st.Rows[2].Category != CatWindows {
		t.Errorf("máy ảo thật vẫn ở nhóm %q", st.Rows[2].Category)
	}
	for _, r := range st.Rows[7:] {
		if r.VMFor != "" || r.Category == CatWindows {
			t.Errorf("kẻ mượn tên được coi là máy ảo của Windows: %+v", r)
		}
	}
	st.Rows[4].Microsoft, st.Rows[5].Microsoft = false, false
	vmUsers(st.Rows)
	if got := Check(st, nil, nil).Heavy; len(got) != 1 || len(got[0].Users) != 0 {
		t.Fatalf("không có bằng chứng thì không được đoán: %+v", got)
	}
}
