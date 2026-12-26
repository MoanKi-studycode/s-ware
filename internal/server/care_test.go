package server

import (
	"bufio"
	"encoding/json"
	"net/http"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/engine"
	"github.com/MoanKi-studycode/s-ware/internal/model"
)

func names(list []engine.Autorun) (out []string) {
	for _, a := range list {
		out = append(out, a.ID)
	}
	return out
}

func TestNewAutoruns(t *testing.T) {
	file := filepath.Join(t.TempDir(), "tu-chay.json")
	at := time.UnixMilli(1_800_000_000_000)
	item := func(id string) engine.Autorun {
		return engine.Autorun{Kind: "startup", ID: id, Name: id, Mark: id, Category: engine.CatApp}
	}
	a := openAutoruns(file)
	if got := a.learn("startup", []engine.Autorun{item("cũ")}, at); got != nil {
		t.Fatalf("lần đầu chỉ được ghi nhớ: %v", names(got))
	}
	a = openAutoruns(file) // thứ mới xuất hiện lúc S-ware đang tắt
	if got := names(a.learn("startup", []engine.Autorun{item("cũ"), item("mới")}, at)); !slices.Equal(got, []string{"mới"}) {
		t.Fatalf("%v", got)
	}
	if got := a.learn("startup", []engine.Autorun{item("cũ"), item("mới")}, at); got != nil {
		t.Fatalf("không được báo hai lần: %v", names(got))
	}
	a.own([]model.Change{{Kind: "startup", ID: "tự bật", To: "on"}}, at)
	if got := a.learn("startup", []engine.Autorun{item("cũ"), item("mới"), item("tự bật")}, at.Add(5*time.Second)); got != nil {
		t.Errorf("người dùng vừa bật bằng S-ware mà vẫn báo: %v", names(got))
	}
	if got := a.learn("service", nil, at); got != nil || len(a.news()) != 1 {
		t.Errorf("đọc loại khác không được làm mất tin: %v", a.news())
	}
	if a.handled([]model.Change{{Kind: "task", ID: "mới"}}); len(a.news()) != 1 {
		t.Error("xử lý mục khác loại không được làm mất tin")
	}
	a.learn("startup", []engine.Autorun{item("cũ")}, at)
	if len(a.news()) != 0 {
		t.Error("mục đã tắt thì không còn là tin")
	}
	if got := names(a.learn("startup", []engine.Autorun{item("cũ"), item("mới")}, at.Add(time.Hour))); !slices.Equal(got, []string{"mới"}) {
		t.Errorf("mục tự bật lại sau khi bị tắt phải được báo: %v", got)
	}
	if a.handled([]model.Change{{Kind: "startup", ID: "mới"}}); len(a.news()) != 0 {
		t.Error("người dùng vừa tắt nó nên không còn là tin")
	}
}

func TestTellNew(t *testing.T) {
	f := start(t)
	var told []string
	f.opt.Tell = func(_, text, tab string) { told = append(told, tab+": "+text) }
	bad := engine.Autorun{Kind: "startup", Name: "a\u202eb" + strings.Repeat("x", 200), Category: engine.CatUnknown}
	f.tellNew(nil)
	f.tellNew([]engine.Autorun{bad})
	if len(told) != 1 || !strings.HasPrefix(told[0], "check: ") || strings.Contains(told[0], "\u202e") || !strings.Contains(told[0], "...") || !strings.Contains(told[0], "chưa xác nhận") {
		t.Fatalf("%q", told)
	}
	f.SetPref("tell.new", "off")
	if f.tellNew([]engine.Autorun{bad}); len(told) != 1 {
		t.Error("đã tắt thông báo mà vẫn báo")
	}
}

func TestSlowLogKeepsAWeek(t *testing.T) {
	file := filepath.Join(t.TempDir(), "may-nang.json")
	now := time.UnixMilli(1_800_000_000_000)
	at := func(back time.Duration) int64 { return now.Add(-back).UnixMilli() }
	l := openSlow(file)
	l.add(model.Episode{Kind: "cpu", Start: at(200 * time.Hour), End: at(199 * time.Hour)}, now)
	l.add(model.Episode{Kind: "cpu", Start: at(time.Hour), End: at(50 * time.Minute), Live: true}, now)
	l.add(model.Episode{Kind: "cpu", Start: at(time.Hour), End: at(40 * time.Minute), Live: true}, now)
	l = openSlow(file)
	if got := l.list(now); len(got) != 1 || got[0].End != at(40*time.Minute) || got[0].Live {
		t.Errorf("một đợt chỉ có một dòng, và S-ware mở lại thì nó đã kết thúc: %+v", got)
	}
	if got := l.list(now.Add(8 * 24 * time.Hour)); len(got) != 0 {
		t.Errorf("quá 7 ngày phải mất: %+v", got)
	}
}

func TestWearLogOncePerDay(t *testing.T) {
	file := filepath.Join(t.TempDir(), "o-dia.json")
	wear, now := 50, time.UnixMilli(1_800_000_000_000)
	disk := func(written uint64) []model.Part {
		return []model.Part{{Kind: "disk", Model: "A", Size: 1, Wear: &wear, Written: written, Hours: 100}, {Kind: "gpu"}}
	}
	l := openWear(file)
	for i := range 11 {
		l.add(disk(1000+uint64(i)*10), now.Add(time.Duration(i)*24*time.Hour))
		l.add(disk(9999), now.Add(time.Duration(i)*24*time.Hour+time.Hour))
	}
	l = openWear(file)
	parts := disk(1100)
	l.fill(parts, now.Add(10*24*time.Hour))
	if parts[0].Daily != 10 || parts[0].Days != 10 || parts[0].Left != 110 {
		t.Errorf("%+v", parts[0])
	}
}

func (f *fixture) batchOf(pairs ...string) *http.Response {
	var items []map[string]string
	for i := 0; i < len(pairs); i += 2 {
		items = append(items, map[string]string{"kind": pairs[i], "id": pairs[i+1]})
	}
	body, _ := json.Marshal(map[string]any{"items": items})
	return f.call("POST", "/api/batch", string(body), nil)
}

func TestBatchIsOneQuestionAndOneUndo(t *testing.T) {
	f := manage(t)
	if res := f.batchOf("svc", "Spooler", "startup", "user|Zalo", "svc", "Fax", "svc", "KhongCo"); res.StatusCode != http.StatusOK {
		t.Fatal(res.Status, code(res))
	}
	if len(f.asked) != 1 || !strings.Contains(f.asked[0], "Print Spooler") || !strings.Contains(f.asked[0], "Zalo") || !strings.Contains(f.asked[0], "Fax") {
		t.Fatalf("%q", f.asked)
	}
	// Dừng dịch vụ xếp cuối, vì đó là bước duy nhất hay bị từ chối.
	want := []string{"startup user|Zalo off", "mode Spooler manual", "mode Fax manual", "run Spooler stopped", "run Fax stopped"}
	if !slices.Equal(f.src.did, want) {
		t.Fatalf("%q", f.src.did)
	}
	list := f.history.list()
	if len(list) != 1 || len(list[0].Changes) != 5 {
		t.Fatalf("cả loạt phải là một dòng nhật ký: %+v", list)
	}
	f.src.did = nil
	if res := f.undoID(list[0].ID); res.StatusCode != http.StatusNoContent || len(f.src.did) != 5 || f.src.did[4] != "startup user|Zalo cũ" {
		t.Errorf("hoàn tác phải trả lại đủ, theo thứ tự ngược: %v %q", res.Status, f.src.did)
	}
}

func TestBatchRefusals(t *testing.T) {
	f := manage(t)
	for want, items := range map[string][]string{"core": {"startup", "user|Zalo", "svc", "RpcSs"}, "protected": {"svc", "WinDefend"}, "request": {"task", "x"}, "same": {"svc", "KhongCo"}} {
		if got := code(f.batchOf(items...)); got != want {
			t.Errorf("%v: %q, cần %q", items, got, want)
		}
	}
	if len(f.asked)+len(f.src.did) != 0 {
		t.Errorf("không được hỏi hay làm gì: %q %q", f.asked, f.src.did)
	}
	f.answer = false
	if got := code(f.batchOf("startup", "user|Zalo")); got != "cancelled" || len(f.src.did) != 0 || len(f.history.list()) != 0 {
		t.Errorf("người dùng chọn Không: %q %q", got, f.src.did)
	}
}

func player(t *testing.T) (*fixture, model.ID, model.ID) {
	f := start(t)
	one, two := model.ID{PID: 31, Start: 1}, model.ID{PID: 32, Start: 2}
	row := func(id model.ID, name, cat string) model.Row {
		return model.Row{ID: id, Root: id.String(), Name: name, Path: `C:\` + name, Category: cat, User: "An"}
	}
	f.hub.publish(&model.State{Ready: true, Rows: []model.Row{row(one, "dongbo.exe", engine.CatApp), row(two, "Tai.exe", engine.CatApp), row(core, "explorer.exe", engine.CatWindows)}})
	return f, one, two
}

func TestGameMode(t *testing.T) {
	f, one, two := player(t)
	file := filepath.Join(t.TempDir(), "choi-game.json")
	f.game.file = file
	if got := code(f.call("POST", "/api/game", `{"on":true}`, nil)); got != "nopick" {
		t.Errorf("chưa chọn gì: %q", got)
	}
	if got := code(f.call("POST", "/api/pick", `{"path":"C:\\explorer.exe","on":true}`, nil)); got != "gone" {
		t.Errorf("phần của Windows không được chọn: %q", got)
	}
	for _, p := range []string{`C:\\dongbo.exe`, `C:\\Tai.exe`} {
		if res := f.call("POST", "/api/pick", `{"path":"`+p+`","on":true}`, nil); res.StatusCode != http.StatusNoContent {
			t.Fatal(res.Status)
		}
	}
	f.src.noSleep = map[model.ID]bool{two: true}
	res := f.call("POST", "/api/game", `{"on":true}`, nil)
	var out struct{ Left []string }
	json.NewDecoder(res.Body).Decode(&out)
	if !slices.Equal(out.Left, []string{"Tai.exe"}) || !slices.Equal(f.src.did, []string{"suspend " + one.String()}) || !f.Playing() {
		t.Fatalf("%v %q", out, f.src.did)
	}
	if len(f.asked) != 1 || !strings.Contains(f.asked[0], "dongbo.exe") {
		t.Errorf("%q", f.asked)
	}
	// S-ware bị tắt ngang: lần mở sau vẫn biết phải cho cái gì chạy lại.
	f.src.did, f.game = nil, openGame(file)
	f.game.file = file
	f.Release()
	if !slices.Equal(f.src.did, []string{"resume " + one.String()}) || f.Playing() || openGame(file).on() || len(openGame(file).Picks) != 2 {
		t.Errorf("%q", f.src.did)
	}
}

func TestGameModeSavesBeforeSuspending(t *testing.T) {
	f, _, _ := player(t)
	f.call("POST", "/api/pick", `{"path":"C:\\dongbo.exe","on":true}`, nil)
	blocked := filepath.Join(t.TempDir(), "khong-phai-thu-muc")
	os.WriteFile(blocked, nil, 0o600)
	f.game.file = filepath.Join(blocked, "choi-game.json")
	if got := code(f.call("POST", "/api/game", `{"on":true}`, nil)); got != "history" || len(f.src.did) != 0 {
		t.Errorf("không lưu được đường về mà vẫn tạm dừng: %q %q", got, f.src.did)
	}
}

// last đọc dòng cuối của một việc gửi tiến độ.
func last(t *testing.T, res *http.Response, into any) (errCode string) {
	t.Helper()
	var line struct {
		Seen  int             `json:"seen"`
		Done  json.RawMessage `json:"done"`
		Error string          `json:"error"`
	}
	for s := bufio.NewScanner(res.Body); s.Scan(); {
		if err := json.Unmarshal(s.Bytes(), &line); err != nil {
			t.Fatal(err)
		}
	}
	if line.Done != nil {
		if err := json.Unmarshal(line.Done, into); err != nil {
			t.Fatal(err)
		}
	}
	return line.Error
}

func TestCleanOnlyWhatWasShown(t *testing.T) {
	f := start(t)
	clean := func(kinds string) *http.Response { return f.call("POST", "/api/clean", `{"kinds":[`+kinds+`]}`, nil) }
	if got := code(clean(`"temp"`)); got != "request" {
		t.Errorf("chưa đo mà đã xóa: %q", got)
	}
	f.src.junk = []model.Junk{{Kind: "temp", Bytes: 3 << 30}, {Kind: "bin", Bytes: 5 << 20}, {Kind: "crash"}}
	var list []model.Junk
	if e := last(t, f.call("GET", "/api/junk", "", nil), &list); e != "" || len(list) != 3 {
		t.Fatal(e, list)
	}
	if res := clean(`"temp","crash","C:\\Windows"`); res.StatusCode != http.StatusOK {
		t.Fatal(res.Status)
	}
	if !slices.Equal(f.src.did, []string{"clean temp"}) || len(f.asked) != 1 || !strings.Contains(f.asked[0], "3,0 GB") || strings.Contains(f.asked[0], "Thùng rác:") {
		t.Errorf("%q %q", f.src.did, f.asked)
	}
	f.answer, f.src.did = false, nil
	if got := code(clean(`"temp"`)); got != "cancelled" || len(f.src.did) != 0 {
		t.Errorf("%q %q", got, f.src.did)
	}
}

func TestHuntAndTrash(t *testing.T) {
	f := start(t)
	none := &model.FileInfo{Size: 5, Sig: model.Signature{State: model.SigNone}}
	const user = `C:\Users\An\`
	f.src.strays = []model.Stray{
		{Path: user + `Downloads\caidat.exe`, File: none}, {Path: user + `Downloads\anh.jpg`, Posing: true, File: none},
		{Path: user + "Downloads\\a\u202egpj.exe", File: none}, {Path: user + "Downloads\\a\u202dgpj.exe", File: none},
	}
	var list []model.Stray
	if e := last(t, f.call("GET", "/api/hunt", "", nil), &list); e != "" || len(list) != 3 {
		t.Fatalf("bộ cài không ký vừa tải về không đáng báo: %q %+v", e, list)
	}
	trash := func(path string) string {
		body, _ := json.Marshal(map[string]string{"path": path})
		return code(f.call("POST", "/api/trash", string(body), nil))
	}
	for _, path := range []string{user + `Downloads\caidat.exe`, `C:\Windows\System32\cmd.exe`, user + "Downloads\\a\ufffdgpj.exe"} {
		if got := trash(path); got != "gone" {
			t.Errorf("%q: %q", path, got)
		}
	}
	if len(f.asked) != 0 {
		t.Fatalf("%q", f.asked)
	}
	if got := trash(user + `Downloads\anh.jpg`); got != "" || !slices.Equal(f.src.did, []string{"trash " + user + `Downloads\anh.jpg`}) || len(f.asked) != 1 {
		t.Errorf("%q %q", got, f.src.did)
	}
	// Mục tìm thấy khi quét cũng bấm tin cậy được, và lần quét sau không cảnh báo nữa.
	i := slices.IndexFunc(list, func(x model.Stray) bool { return strings.HasSuffix(x.Path, "anh.jpg") })
	if res := f.call("POST", "/api/trust", `{"key":"`+list[i].Risk.Key+`","on":true}`, nil); res.StatusCode != http.StatusNoContent {
		t.Error(res.Status)
	}
}

func TestSettingsPagesAreFixed(t *testing.T) {
	f := start(t)
	if got := code(f.call("POST", "/api/settings", `{"page":"calc.exe"}`, nil)); got != "request" || len(f.src.did) != 0 {
		t.Errorf("%q %q", got, f.src.did)
	}
	f.call("POST", "/api/settings", `{"page":"defender"}`, nil)
	if !slices.Equal(f.src.did, []string{"settings defender"}) || len(f.asked) != 0 {
		t.Errorf("%q", f.src.did)
	}
}

// Lúc không ai xem thì hub không tính phần thay đổi. Người vào giữa chừng vẫn phải thấy đủ, và nhận đúng phần đổi sau đó.
func TestHubRestsWhenNobodyWatches(t *testing.T) {
	var h hub
	h.init()
	row := func(pid uint32, cpu float64) model.Row { return model.Row{ID: model.ID{PID: pid, Start: 1}, CPU: cpu} }
	h.publish(&model.State{Rows: []model.Row{row(1, 1), row(2, 1), row(3, 1)}})
	h.publish(&model.State{Rows: []model.Row{row(1, 2), row(2, 1), row(3, 1)}})
	if h.rows != nil {
		t.Error("không ai xem mà vẫn tính")
	}
	v := h.join()
	f, seq, ok := h.after(0)
	if !ok || !f.Full || len(f.Rows) != 3 || f.Rows[0].CPU != 2 {
		t.Fatalf("%+v", f)
	}
	h.publish(&model.State{Rows: []model.Row{row(1, 2), row(2, 5)}})
	if f, _, ok = h.after(seq); !ok || f.Full || len(f.Rows) != 1 || f.Rows[0].CPU != 5 || len(f.Gone) != 1 || f.Gone[0].PID != 3 {
		t.Errorf("%+v", f)
	}
	h.leave(v)
	if _, ok := h.find(model.ID{PID: 2, Start: 1}); !ok || len(h.rowsNow()) != 2 {
		t.Error("vẫn phải tra được tiến trình khi không ai xem")
	}
}

func TestTurningOffWSL(t *testing.T) {
	f := start(t)
	defer func(d time.Duration) { vmWait = d }(vmWait)
	vmWait = 50 * time.Millisecond
	vm := model.Row{ID: model.ID{PID: 9, Start: 9}, Name: "vmmemWSL", Mem: 4 << 30, VMFor: "1-1"}
	docker := model.Row{ID: model.ID{PID: 1, Start: 1}, Name: "Docker Desktop.exe", Title: "Docker Desktop", Path: "x"}
	off := func() (string, []string) {
		f.asked, f.src.did = nil, nil
		return code(f.call("POST", "/api/linux", "{}", nil)), f.src.did
	}
	if got, did := off(); got != "gone" || len(did) != 0 || len(f.asked) != 0 {
		t.Fatalf("không có máy ảo mà vẫn làm: %q %v", got, did)
	}
	f.hub.publish(&model.State{Ready: true, Rows: []model.Row{docker, vm}})
	f.src.linux = []string{"Ubuntu"}
	f.answer = false
	if got, did := off(); got != "cancelled" || len(did) != 0 {
		t.Fatalf("người dùng từ chối mà vẫn tắt: %q %v", got, did)
	}
	if len(f.asked) != 1 || !strings.Contains(f.asked[0], "Ubuntu") || !strings.Contains(f.asked[0], "Docker Desktop") {
		t.Fatalf("hộp xác nhận phải nêu thứ sẽ bị dừng: %q", f.asked)
	}
	// Linux tắt mà Windows không trả RAM: phải hỏi thêm rồi mới khởi động lại dịch vụ, và không được báo là đã xong.
	f.answer = true
	got, did := off()
	if got != "held" || len(f.asked) != 2 || !slices.Contains(did, "linux off") || !slices.Contains(did, "run WSLService stopped") {
		t.Fatalf("được %q, hỏi %d lần, đã làm %v", got, len(f.asked), did)
	}
	if n := len(f.history.list()); n != 0 {
		t.Errorf("khởi động lại dịch vụ không phải thay đổi cần hoàn tác, có %d dòng", n)
	}
	go func() {
		time.Sleep(10 * time.Millisecond)
		f.hub.publish(&model.State{Ready: true, Rows: []model.Row{docker}})
	}()
	vmWait = 5 * time.Second
	if got, _ := off(); got != "" || len(f.asked) != 1 {
		t.Errorf("RAM đã được trả lại mà báo %q, hỏi %d lần", got, len(f.asked))
	}
}
