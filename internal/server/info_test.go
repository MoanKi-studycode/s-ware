package server

import (
	"encoding/json"
	"net/http"
	"net/url"
	"strings"
	"testing"

	"github.com/MoanKi-studycode/s-ware/internal/engine"
	"github.com/MoanKi-studycode/s-ware/internal/model"
)

func TestGroupIsAskedOnce(t *testing.T) {
	f := start(t)
	a, b, other := model.ID{PID: 1, Start: 1}, model.ID{PID: 2, Start: 2}, model.ID{PID: 3, Start: 3}
	f.hub.publish(&model.State{Rows: []model.Row{
		{ID: a, Name: "chrome.exe", Title: "Google Chrome", Path: `C:\chrome.exe`}, {ID: b, Name: "chrome.exe", Path: `C:\chrome.exe`},
		{ID: other, Name: "x.exe", Path: `C:\x.exe`}, {ID: core, Name: "lsass.exe", Locked: true},
	}})
	f.src.gone = b // tiến trình con tắt theo tiến trình chính
	if res := f.act("stop", a, b); res.StatusCode != http.StatusNoContent {
		t.Fatal(res.Status)
	}
	if len(f.asked) != 1 || !strings.Contains(f.asked[0], "Google Chrome (chrome.exe)") || !strings.Contains(f.asked[0], "2 tiến trình") {
		t.Fatalf("phải hỏi một lần và nêu số tiến trình: %q", f.asked)
	}
	// Trang bị chiếm quyền có thể trộn chương trình khác vào nhóm; hộp thoại phải nói ra.
	f.act("stop", a, other)
	if q := f.asked[1]; !strings.Contains(q, `C:\chrome.exe`) || !strings.Contains(q, `C:\x.exe`) {
		t.Fatalf("thiếu chương trình bị trộn vào: %q", q)
	}
	if got := code(f.act("stop", a, core)); got != "locked" || len(f.asked) != 2 {
		t.Fatalf("có tiến trình lõi trong nhóm thì từ chối cả nhóm, được %q", got)
	}
}

func TestOnlyKnownPaths(t *testing.T) {
	f := start(t)
	const real = "C:\\x\u202egpj.exe"
	f.src.services = []model.Service{{Name: "s", Path: real, File: &model.FileInfo{Sig: model.Signature{State: model.SigNone}}}}
	icon := func(path string) int {
		return f.call("GET", "/api/icon?path="+url.QueryEscape(path), "", nil).StatusCode
	}
	shown := engine.Clean(real)
	if got := icon(shown); got != http.StatusNotFound {
		t.Fatalf("chưa hiện dịch vụ thì chưa được đọc file của nó: %d", got)
	}
	f.call("GET", "/api/services", "", nil)
	if icon(shown) != http.StatusOK || icon(`C:\a.exe`) != http.StatusOK {
		t.Fatal("đường dẫn đang hiện phải dùng được")
	}
	for _, path := range []string{"", `C:\Windows\win.ini`, `\\ke-xau\x.exe`, real} {
		if icon(path) != http.StatusNotFound {
			t.Errorf("%q phải bị từ chối", path)
		}
		body, _ := json.Marshal(map[string]string{"path": path})
		if got := code(f.call("POST", "/api/reveal", string(body), nil)); got != "gone" {
			t.Errorf("%q phải bị từ chối, được %q", path, got)
		}
	}
	if got := strings.Join(f.src.did, ","); got != "icon "+real+`,icon C:\a.exe` {
		t.Fatalf("phải dùng đường dẫn thật thay cho bản đã làm sạch: %q", got)
	}
}

func TestInfoIsCleaned(t *testing.T) {
	f := start(t)
	var d model.Detail
	json.NewDecoder(f.call("GET", "/api/detail?id="+normal.String(), "", nil).Body).Decode(&d)
	if d.CommandLine != "a\ufffdb" || d.File.Title != "" {
		t.Fatalf("còn ký tự đảo chữ hoặc còn tên tự khai của file chưa ký: %+v %+v", d, d.File)
	}
	if got := code(f.call("GET", "/api/detail?id=abc", "", nil)); got != "request" {
		t.Fatalf("mã sai phải bị từ chối, được %q", got)
	}
	var s []model.Startup
	json.NewDecoder(f.call("GET", "/api/startup", "", nil).Body).Decode(&s)
	if len(s) != 1 || s[0].Category != engine.CatApp {
		t.Fatalf("%+v", s)
	}
	for _, path := range []string{"/api/detail?id=" + normal.String(), "/api/services", "/api/startup", "/api/icon?path=x"} {
		if res := f.call("GET", path, "", func(r *http.Request) { r.Header.Del(header) }); res.StatusCode != http.StatusUnauthorized {
			t.Errorf("%s không đòi phiên: %s", path, res.Status)
		}
	}
}

func TestHardware(t *testing.T) {
	f := manage(t)
	res := f.call("GET", "/api/hardware", "", nil)
	var got struct {
		Items []model.Part `json:"items"`
		Blind []string     `json:"blind"`
	}
	if err := json.NewDecoder(res.Body).Decode(&got); err != nil {
		t.Fatal(err)
	}
	if len(got.Items) != 1 || got.Items[0].State != "warn" || strings.Contains(got.Items[0].Model, "\u202e") || len(got.Blind) != 1 {
		t.Fatalf("%+v", got)
	}
}
