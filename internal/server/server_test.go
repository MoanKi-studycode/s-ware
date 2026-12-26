package server

import (
	"bufio"
	"context"
	"encoding/json"
	"io"
	"net/http"
	"net/url"
	"strings"
	"sync"
	"testing"
	"testing/fstest"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

var (
	normal = model.ID{PID: 10, Start: 100}
	core   = model.ID{PID: 20, Start: 200}
)

// fakeSource ghi lại hành động đã chạy.
type fakeSource struct {
	did      []string
	err      error
	gone     model.ID
	services []model.Service
	tasks    []model.Task
	startup  []model.Startup
	findings []model.Finding
	linux    []string
	needs    []string // dịch vụ bị kéo theo
	during   func()
	failAt   int
	junk     []model.Junk
	strays   []model.Stray
	noSleep  map[model.ID]bool // không tạm dừng được
	applyErr error
}

func (f *fakeSource) Detail(id model.ID) (*model.Detail, error) {
	return &model.Detail{CommandLine: "a\u202eb", File: &model.FileInfo{Title: "Windows Defender", Sig: model.Signature{State: model.SigNone}}}, nil
}
func (f *fakeSource) Services() ([]model.Service, error) { return f.services, nil }
func (f *fakeSource) Startup() ([]model.Startup, error) {
	return append([]model.Startup{{ID: "store|goi", Name: "goi", From: "store"}}, f.startup...), nil
}
func (f *fakeSource) Plan(kind, id, to string) ([]model.Change, error) {
	if f.err != nil {
		return nil, f.err
	}
	plan := []model.Change{{Kind: kind, ID: id, From: "cũ", To: to}}
	for _, name := range f.needs {
		plan = append([]model.Change{{Kind: kind, ID: name, From: "cũ", To: to}}, plan...)
	}
	return plan, nil
}
func (f *fakeSource) Apply(list []model.Change) (int, error) {
	if f.during != nil {
		f.during()
	}
	for i, c := range list {
		if f.failAt > 0 && i+1 == f.failAt {
			return i, f.applyErr
		}
		f.did = append(f.did, c.Kind+" "+c.ID+" "+c.To)
	}
	return len(list), nil
}
func (f *fakeSource) Audit() (*model.Audit, error) {
	return &model.Audit{Findings: append([]model.Finding{}, f.findings...), Blind: []string{"exclusions"}}, nil
}
func (f *fakeSource) Health() (*model.Health, error) {
	return &model.Health{Parts: []model.Part{{Kind: "disk", ID: "disk0", Model: "SSD \u202egiả", Reported: "warn"}}, Blind: []string{"events"}}, nil
}
func (f *fakeSource) Tasks() ([]model.Task, error) { return f.tasks, nil }
func (f *fakeSource) Icon(path string) ([]byte, error) {
	f.did = append(f.did, "icon "+path)
	return []byte("png"), nil
}
func (f *fakeSource) Reveal(path string) error {
	f.did = append(f.did, "reveal "+path)
	return nil
}

func (f *fakeSource) Autoruns() <-chan string { return nil }
func (f *fakeSource) Junk(_ context.Context, seen func(int)) ([]model.Junk, error) {
	seen(7)
	return f.junk, f.err
}
func (f *fakeSource) Hunt(_ context.Context, seen func(int)) ([]model.Stray, error) {
	seen(9)
	return f.strays, f.err
}
func (f *fakeSource) Clean(_ context.Context, kinds []string) (uint64, error) {
	f.did = append(f.did, "clean "+strings.Join(kinds, " "))
	return 5, f.err
}
func (f *fakeSource) Trash(x model.Stray) error {
	f.did = append(f.did, "trash "+x.Path)
	return f.err
}
func (f *fakeSource) Linux() ([]string, error) { return f.linux, nil }
func (f *fakeSource) StopLinux() error {
	f.did = append(f.did, "linux off")
	return f.err
}
func (f *fakeSource) Settings(page string) error {
	f.did = append(f.did, "settings "+page)
	return nil
}

func (f *fakeSource) Sample() (*model.Sample, error) { return &model.Sample{}, nil }
func (f *fakeSource) act(name string, id model.ID) error {
	if id == f.gone {
		return model.ErrGone
	}
	if name == "suspend" && f.noSleep[id] {
		return model.ErrDenied
	}
	if f.err == nil {
		f.did = append(f.did, name+" "+id.String())
	}
	return f.err
}
func (f *fakeSource) Stop(id model.ID) error    { return f.act("stop", id) }
func (f *fakeSource) Suspend(id model.ID) error { return f.act("suspend", id) }
func (f *fakeSource) Resume(id model.ID) error  { return f.act("resume", id) }

type fixture struct {
	*Server
	t      *testing.T
	src    *fakeSource
	asked  []string
	answer bool
	cookie *http.Cookie
	page   string
}

var noFollow = &http.Client{CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse }}

func start(t *testing.T) *fixture {
	t.Helper()
	f := &fixture{t: t, src: &fakeSource{}, answer: true}
	s, err := New(Options{
		Source:  f.src,
		Web:     fstest.MapFS{"index.html": {Data: []byte("<!doctype html><html lang=\"vi\"><script src=\"vi.js\"></script>trang")}},
		Confirm: func(_, text string) bool { f.asked = append(f.asked, text); return f.answer },
	})
	if err != nil {
		t.Fatal(err)
	}
	f.Server = s
	go s.Serve()
	t.Cleanup(s.Close)
	s.hub.publish(&model.State{Ready: true, Rows: []model.Row{
		{ID: normal, Name: "a.exe", Path: `C:\a.exe`}, {ID: core, Name: "lsass.exe", Locked: true},
	}})

	res := f.get(s.LoginURL())
	if res.StatusCode != http.StatusSeeOther {
		t.Fatalf("đăng nhập hỏng: %v", res.Status)
	}
	f.cookie = res.Cookies()[0]
	loc, _ := url.Parse(res.Header.Get("Location"))
	f.page = loc.Fragment
	return f
}

func (f *fixture) get(u string) *http.Response {
	f.t.Helper()
	res, err := noFollow.Get(u)
	if err != nil {
		f.t.Fatal(err)
	}
	f.t.Cleanup(func() { res.Body.Close() })
	return res
}

// call gửi yêu cầu hợp lệ; edit làm hỏng từng phần để thử.
func (f *fixture) call(method, path, body string, edit func(*http.Request)) *http.Response {
	f.t.Helper()
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	f.t.Cleanup(cancel)
	r, _ := http.NewRequestWithContext(ctx, method, "http://"+f.host+path, strings.NewReader(body))
	r.AddCookie(f.cookie)
	r.Header.Set(header, f.page)
	r.Header.Set("Origin", "http://"+f.host)
	r.Header.Set("Sec-Fetch-Site", "same-origin")
	if edit != nil {
		edit(r)
	}
	res, err := noFollow.Do(r)
	if err != nil {
		f.t.Fatal(err)
	}
	f.t.Cleanup(func() { res.Body.Close() })
	return res
}

func (f *fixture) act(action string, ids ...model.ID) *http.Response {
	body, _ := json.Marshal(map[string]any{"ids": ids, "action": action})
	return f.call("POST", "/api/process", string(body), nil)
}

func code(res *http.Response) string {
	var e struct{ Error string }
	json.NewDecoder(res.Body).Decode(&e)
	return e.Error
}

func TestListensOnLoopbackOnly(t *testing.T) {
	f := start(t)
	if !strings.HasPrefix(f.ln.Addr().String(), "127.0.0.1:") {
		t.Fatalf("máy chủ nghe ở %v", f.ln.Addr())
	}
}

func TestRejectedCallers(t *testing.T) {
	f := start(t)
	other := start(t)
	body := `{"ids":["` + normal.String() + `"],"action":"stop"}`
	cases := []struct {
		name string
		want string
		edit func(*http.Request)
	}{
		{"tên miền trỏ về 127.0.0.1", "host", func(r *http.Request) { r.Host = "evil.example" }},
		{"localhost thay vì 127.0.0.1", "host", func(r *http.Request) { r.Host = strings.Replace(f.host, "127.0.0.1", "localhost", 1) }},
		{"sai cổng", "host", func(r *http.Request) { r.Host = "127.0.0.1:1" }},
		{"trang web lạ", "origin", func(r *http.Request) { r.Header.Set("Origin", "https://evil.example") }},
		{"origin null", "origin", func(r *http.Request) { r.Header.Set("Origin", "null") }},
		{"origin cổng khác", "origin", func(r *http.Request) { r.Header.Set("Origin", "http://"+other.host) }},
		{"không có origin", "origin", func(r *http.Request) { r.Header.Del("Origin") }},
		{"sec-fetch-site same-site", "origin", func(r *http.Request) { r.Header.Set("Sec-Fetch-Site", "same-site") }},
		{"thiếu cookie", "session", func(r *http.Request) { r.Header.Del("Cookie") }},
		{"thiếu mã trang", "session", func(r *http.Request) { r.Header.Del(header) }},
		{"mã trang rỗng", "session", func(r *http.Request) { r.Header.Set(header, "") }},
		{"dùng cookie làm mã trang", "session", func(r *http.Request) { r.Header.Set(header, f.cookie.Value) }},
		{"mã trang của phiên khác", "session", func(r *http.Request) { r.Header.Set(header, other.page) }},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			res := f.call("POST", "/api/process", body, c.edit)
			if got := code(res); got != c.want || res.StatusCode < 400 {
				t.Fatalf("muốn %q, được %q (%s)", c.want, got, res.Status)
			}
		})
	}
	if len(f.src.did) != 0 || len(f.asked) != 0 {
		t.Fatalf("yêu cầu bị chặn vẫn có tác động: %v %v", f.src.did, f.asked)
	}
	if res := f.call("GET", "/api/process", "", nil); res.StatusCode == http.StatusNoContent {
		t.Fatal("GET không được thực hiện hành động")
	}
}

func TestSessionsDoNotMix(t *testing.T) {
	f := start(t)
	res := f.get(f.LoginURL())
	loc, _ := url.Parse(res.Header.Get("Location"))
	bad := f.call("GET", "/api/stream", "", func(r *http.Request) { r.Header.Set(header, loc.Fragment) })
	if bad.StatusCode != http.StatusUnauthorized {
		t.Fatalf("cookie phiên này đi với mã trang phiên kia phải bị từ chối: %s", bad.Status)
	}
}

func TestLoginURLWorksOnce(t *testing.T) {
	f := start(t)
	u := f.LoginURL()
	if res := f.get(u); res.StatusCode != http.StatusSeeOther {
		t.Fatalf("lần đầu phải vào được: %s", res.Status)
	}
	if res := f.get(u); res.StatusCode != http.StatusForbidden || len(res.Cookies()) != 0 {
		t.Fatalf("lần hai phải bị từ chối: %s", res.Status)
	}
	if res := f.get("http://" + f.host + "/login?k="); res.StatusCode != http.StatusForbidden {
		t.Fatalf("mã rỗng phải bị từ chối: %s", res.Status)
	}
}

func TestLoginURLExpires(t *testing.T) {
	f := start(t)
	u := f.LoginURL()
	f.mu.Lock()
	f.now = func() time.Time { return time.Now().Add(loginTTL + time.Second) }
	f.mu.Unlock()
	if res := f.get(u); res.StatusCode != http.StatusForbidden {
		t.Fatalf("quá 1 phút phải bị từ chối: %s", res.Status)
	}
}

func TestLoginURLsAreCapped(t *testing.T) {
	f := start(t)
	for range 50 {
		f.LoginURL()
	}
	if len(f.logins) > maxLogins {
		t.Fatalf("còn giữ %d địa chỉ", len(f.logins))
	}
}

func TestSecurityHeaders(t *testing.T) {
	f := start(t)
	res := f.get("http://" + f.host + "/")
	if p := res.Header.Get("Content-Security-Policy"); !strings.Contains(p, "default-src 'none'") || strings.Contains(p, "unsafe") {
		t.Fatalf("CSP quá lỏng: %q", p)
	}
	if !f.cookie.HttpOnly || f.cookie.SameSite != http.SameSiteStrictMode {
		t.Fatalf("cookie thiếu bảo vệ: %+v", f.cookie)
	}
	if b, _ := io.ReadAll(res.Body); !strings.Contains(string(b), "trang") {
		t.Fatalf("không phục vụ trang chính: %q", b)
	}
}

func TestActionNeedsConfirmation(t *testing.T) {
	f := start(t)
	f.answer = false
	if got := code(f.act("stop", normal)); got != "cancelled" || len(f.src.did) != 0 {
		t.Fatalf("bấm Không mà vẫn chạy: %q %v", got, f.src.did)
	}
	f.answer = true
	for _, a := range []string{"suspend", "resume", "stop"} {
		if res := f.act(a, normal); res.StatusCode != http.StatusNoContent {
			t.Fatalf("%s: %s", a, res.Status)
		}
	}
	if got := strings.Join(f.src.did, ","); got != "suspend 10-100,resume 10-100,stop 10-100" {
		t.Fatalf("sai hành động: %s", got)
	}
	if !strings.Contains(f.asked[0], "a.exe") || !strings.Contains(f.asked[0], `C:\a.exe`) {
		t.Fatalf("hộp thoại phải nêu rõ chương trình: %q", f.asked[0])
	}
}

func TestActionsRefusedWithoutAsking(t *testing.T) {
	f := start(t)
	for id, want := range map[model.ID]string{
		core:                   "locked",
		{PID: 10, Start: 101}:  "gone", // cùng PID nhưng là chương trình khác
		{PID: 999, Start: 100}: "gone",
	} {
		if got := code(f.act("stop", id)); got != want {
			t.Errorf("%v: muốn %q, được %q", id, want, got)
		}
	}
	for _, body := range []string{``, `{}`, `{"ids":["10-100"],"action":"delete"}`, `{"ids":["10"],"action":"stop"}`, `{"ids":[],"action":"stop"}`,
		`{"ids":["10-100"],"action":"stop","force":true}`, `{"action":"stop","ids":["10-100"` + strings.Repeat(`,"10-100"`, maxTargets) + `]}`} {
		if res := f.call("POST", "/api/process", body, nil); res.StatusCode != http.StatusBadRequest {
			t.Errorf("%.40q phải bị từ chối: %s", body, res.Status)
		}
	}
	if len(f.asked) != 0 || len(f.src.did) != 0 {
		t.Fatalf("không được hỏi hay làm gì: %v %v", f.asked, f.src.did)
	}
	f.src.err = model.ErrDenied
	if got := code(f.act("stop", normal)); got != "denied" {
		t.Fatalf("muốn denied, được %q", got)
	}
}

func TestOneDialogAtATime(t *testing.T) {
	f := start(t)
	open, done := make(chan struct{}), make(chan struct{})
	f.opt.Confirm = func(_, _ string) bool { close(open); <-done; return false }
	var wg sync.WaitGroup
	wg.Go(func() { f.confirm("", "") })
	<-open
	if got := code(f.act("stop", normal)); got != "busy" {
		t.Errorf("muốn busy, được %q", got)
	}
	close(done)
	wg.Wait()
}

func TestStreamSendsOnlyChanges(t *testing.T) {
	f := start(t)
	res := f.call("GET", "/api/stream", "", nil)
	lines := bufio.NewScanner(res.Body)
	next := func() (fr frame) {
		for lines.Scan() {
			if data, ok := strings.CutPrefix(lines.Text(), "data: "); ok {
				if err := json.Unmarshal([]byte(data), &fr); err != nil {
					t.Fatal(err)
				}
				return fr
			}
		}
		t.Fatal("luồng đóng sớm")
		return
	}
	if first := next(); !first.Full || len(first.Rows) != 2 || first.Version != Version {
		t.Fatalf("gói đầu phải đầy đủ: %+v", first)
	}
	if !f.hub.watched() {
		t.Fatal("phải biết đang có người xem")
	}
	extra := model.ID{PID: 30, Start: 300}
	f.hub.publish(&model.State{Ready: true, Rows: []model.Row{{ID: normal, Name: "a.exe", Path: `C:\a.exe`}, {ID: extra, Name: "b.exe"}}})
	d := next()
	if d.Full || len(d.Rows) != 1 || d.Rows[0].ID != extra || len(d.Gone) != 1 || d.Gone[0] != core {
		t.Fatalf("gói sau chỉ được có phần đổi: %+v", d)
	}
}

func TestSlowViewerGetsFullFrame(t *testing.T) {
	f := start(t)
	_, seen, _ := f.hub.after(0)
	f.hub.publish(&model.State{})
	f.hub.publish(&model.State{})
	if fr, _, ok := f.hub.after(seen); !ok || !fr.Full {
		t.Fatalf("lỡ một nhịp thì phải nhận gói đầy đủ: %+v", fr)
	}
}
