package server

import (
	"encoding/json"
	"net/http"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

func signed(ms bool) *model.FileInfo {
	return &model.FileInfo{Sig: model.Signature{State: model.SigValid, Signer: "Microsoft Windows", Microsoft: ms}}
}

func (f *fixture) change(kind, id, to string) *http.Response {
	body, _ := json.Marshal(map[string]string{"kind": kind, "id": id, "to": to})
	return f.call("POST", "/api/change", string(body), nil)
}

func (f *fixture) undoID(id int) *http.Response {
	body, _ := json.Marshal(map[string]int{"id": id})
	return f.call("POST", "/api/undo", string(body), nil)
}

func manage(t *testing.T) *fixture {
	f := start(t)
	const sys = `C:\Windows\System32\`
	f.src.services = []model.Service{
		{Name: "Spooler", Display: "Print Spooler", Path: sys + "spoolsv.exe", System: true, File: signed(true)},
		{Name: "RpcSs", Display: "Remote Procedure Call", Path: sys + "rpcss.dll", System: true, File: signed(true)},
		{Name: "LSM", Display: "Chưa kiểm tra xong", Path: sys + "lsm.dll", System: true},
		{Name: "WinDefend", Display: "Defender", Path: `C:\AV\av.exe`, Guard: true, Protected: true, File: signed(true)},
		{Name: "AV", Display: "Diệt virus", Path: `C:\AV\b.exe`, Guard: true, File: signed(false)},
		{Name: "Fax", Display: "Fax", Path: sys + "fxssvc.exe", System: true, File: signed(true)},
	}
	f.src.startup = []model.Startup{{ID: "user|Zalo", Name: "Zalo", Path: `C:\Zalo.exe`, From: "user", File: signed(false)},
		{ID: "user|a\u202eb", Name: "lạ", From: "user"}, {ID: "user|a\u202db", Name: "lạ khác", From: "user"}}
	return f
}

func TestChangeAsksThenRecords(t *testing.T) {
	f := manage(t)
	f.src.needs = []string{"Fax"}
	saved := 0
	f.src.during = func() { saved = len(f.history.list()) }
	if res := f.change("run", "Spooler", "stopped"); res.StatusCode != http.StatusOK {
		t.Fatal(res.Status, code(res))
	}
	if len(f.asked) != 1 || !strings.Contains(f.asked[0], "Print Spooler (Spooler)") || !strings.Contains(f.asked[0], "Fax") || !strings.Contains(f.asked[0], "spoolsv.exe") {
		t.Fatalf("hộp thoại phải nêu dịch vụ và phần bị kéo theo: %q", f.asked)
	}
	if saved != 1 {
		t.Fatal("trạng thái cũ phải được lưu trước khi thay đổi")
	}
	if want := []string{"run Fax stopped", "run Spooler stopped"}; !slices.Equal(f.src.did, want) {
		t.Fatalf("%q", f.src.did)
	}
	f.src.did, f.src.during = nil, nil
	if res := f.undoID(1); res.StatusCode != http.StatusNoContent {
		t.Fatal(res.Status, code(res))
	}
	if want := []string{"run Spooler cũ", "run Fax cũ"}; !slices.Equal(f.src.did, want) {
		t.Fatalf("hoàn tác phải đi ngược thứ tự và trả về trạng thái cũ: %q", f.src.did)
	}
	if got := code(f.undoID(1)); got != "gone" {
		t.Fatalf("không hoàn tác hai lần: %q", got)
	}
}

func TestChangeRefusals(t *testing.T) {
	f := manage(t)
	for _, c := range []struct{ kind, id, to, want string }{
		{"run", "RpcSs", "stopped", "core"},
		{"run", "LSM", "stopped", "core"}, // chưa kiểm tra xong chữ ký thì vẫn phải khóa
		{"mode", "WinDefend", "disabled", "protected"},
		{"run", "KhongCo", "stopped", "gone"},
		{"startup", "user|a\ufffdb", "off", "gone"}, // hai mục trông giống hệt nhau
		{"startup", "user|Zalo", "xoa", "request"},
		{"xoa", "user|Zalo", "off", "request"},
		{"run", "Spooler", "auto", "request"},
	} {
		if got := code(f.change(c.kind, c.id, c.to)); got != c.want {
			t.Errorf("%v: được %q", c, got)
		}
	}
	f.src.needs = []string{"RpcSs"}
	if got := code(f.change("run", "Spooler", "stopped")); got != "needed" {
		t.Errorf("không được kéo theo phần lõi: %q", got)
	}
	f.src.needs, f.src.err = nil, model.ErrSame
	if got := code(f.change("run", "Spooler", "stopped")); got != "same" {
		t.Errorf("được %q", got)
	}
	if len(f.asked)+len(f.src.did)+len(f.history.list()) != 0 {
		t.Fatalf("việc bị từ chối không được hỏi, làm hay ghi lại: %q %q", f.asked, f.src.did)
	}
	f.src.err, f.answer = nil, false
	if got := code(f.change("startup", "user|Zalo", "off")); got != "cancelled" || len(f.src.did)+len(f.history.list()) != 0 {
		t.Fatalf("bấm Không thì không có gì xảy ra: %q", got)
	}
	f.answer = true
	f.change("run", "AV", "stopped")
	if q := f.asked[len(f.asked)-1]; !strings.Contains(q, "CẢNH BÁO") {
		t.Errorf("tắt phần bảo vệ phải có cảnh báo mạnh: %q", q)
	}
}

func TestChangeThatFails(t *testing.T) {
	f := manage(t)
	f.src.failAt, f.src.applyErr = 1, model.ErrDeclined
	if got := code(f.change("run", "Spooler", "stopped")); got != "declined" || len(f.history.list()) != 0 {
		t.Fatalf("chưa làm gì thì không có gì để hoàn tác: %q", got)
	}
	f.src.failAt, f.src.applyErr, f.src.needs = 2, model.ErrRefused, []string{"Fax"}
	if got := code(f.change("run", "Spooler", "stopped")); got != "partial" {
		t.Fatalf("được %q", got)
	}
	if l := f.history.list(); len(l) != 1 || len(l[0].Changes) != 1 || l[0].Changes[0].ID != "Fax" {
		t.Fatalf("chỉ ghi phần đã làm: %+v", l)
	}
	f.src.failAt, f.src.applyErr = 1, model.ErrSlow
	f.change("run", "Spooler", "stopped")
	if l := f.history.list(); len(l) != 2 || len(l[0].Changes) != 2 {
		t.Fatalf("không rõ kết quả thì giữ đủ đường về: %+v", l)
	}
}

func TestHistorySurvivesRestart(t *testing.T) {
	file := filepath.Join(t.TempDir(), "S-ware", "thay-doi.json")
	h, err := openHistory(file)
	if err != nil {
		t.Fatal(err)
	}
	c := model.Change{Kind: "startup", ID: "user|Zalo", From: "-", To: "03"}
	for h.next < mostEntries+5 {
		h.all = append(h.all, entry{ID: h.next, Changes: []model.Change{c}})
		h.next++
	}
	if _, err := h.add(entry{Title: "Tắt", Changes: []model.Change{c}}); err != nil {
		t.Fatal(err)
	}
	h.undone(mostEntries)
	again, err := openHistory(file)
	if err != nil {
		t.Fatal(err)
	}
	l := again.list()
	if len(l) != mostEntries || l[0].Changes[0] != c || l[0].ID != mostEntries+5 || !l[5].Undone {
		t.Fatalf("%d %+v", len(l), l[:6])
	}
	if id, _ := again.add(entry{}); id != mostEntries+6 {
		t.Fatalf("mã bị dùng lại: %d", id)
	}
	// File hỏng phải được giữ lại, vì trong đó có thể còn trạng thái cần để hoàn tác.
	os.WriteFile(file, []byte("{hỏng"), 0o600)
	if h, err := openHistory(file); err != nil || len(h.list()) != 0 {
		t.Fatal(err)
	}
	if kept, _ := filepath.Glob(file + ".hong-*"); len(kept) != 1 {
		t.Fatal("mất file nhật ký hỏng")
	}
}

func TestHistoryMustBeWritable(t *testing.T) {
	f := manage(t)
	blocked := filepath.Join(t.TempDir(), "file")
	os.WriteFile(blocked, nil, 0o600)
	f.history.file = filepath.Join(blocked, "thay-doi.json")
	if got := code(f.change("startup", "user|Zalo", "off")); got != "history" || len(f.src.did) != 0 {
		t.Fatalf("không lưu được trạng thái cũ thì không được thay đổi: %q %q", got, f.src.did)
	}
}

func TestUndoIgnoresForgedHistory(t *testing.T) {
	f := manage(t)
	// Chương trình khác sửa file nhật ký để nút Hoàn tác tắt phần lõi của Windows.
	id, _ := f.history.add(entry{Title: "Tắt khi đăng nhập", Name: "Zalo", Changes: []model.Change{{Kind: "mode", ID: "RpcSs", From: "disabled", To: "auto"}}})
	if got := code(f.undoID(id)); got != "core" || len(f.src.did) != 0 {
		t.Fatalf("được %q %q", got, f.src.did)
	}
	if !strings.Contains(f.asked[0], "RpcSs") {
		t.Fatalf("hộp thoại phải nêu đúng mục sẽ bị đổi: %q", f.asked[0])
	}
}
