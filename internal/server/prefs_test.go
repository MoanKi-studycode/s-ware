package server

import (
	"io"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/MoanKi-studycode/s-ware/internal/lang"
)

func TestPrefs(t *testing.T) {
	file := filepath.Join(t.TempDir(), "cai-dat.json")
	p := openPrefs(file)
	for key, want := range map[[2]string]bool{
		{"theme", "dark"}: true, {"sort.procs", "mem down"}: true, {"lang", "en"}: true, {"lang", "xx"}: false,
		{"theme", `"><script>`}: false, {"Khóa", "a"}: false, {"tab", strings.Repeat("a", 41)}: false,
	} {
		if ok, err := p.set(key[0], key[1]); ok != want || err != nil {
			t.Errorf("%v: %v %v", key, ok, err)
		}
	}
	if q := openPrefs(file); q.get("lang") != "en" || q.get("sort.procs") != "mem down" || len(q.all) != 3 {
		t.Errorf("đọc lại: %+v", q.all)
	}
	// File bị sửa tay hoặc hỏng thì dùng mặc định, S-ware vẫn phải chạy.
	os.WriteFile(file, []byte(`{"theme":"<b>","lang":"en"}`), 0o600)
	if q := openPrefs(file); q.get("theme") != "" || q.get("lang") != "en" {
		t.Errorf("giá trị lạ lọt vào: %+v", q.all)
	}
	os.WriteFile(file, []byte(`{hỏng`), 0o600)
	if q := openPrefs(file); len(q.all) != 0 {
		t.Errorf("%+v", q.all)
	}
	for i := range 2 * mostPrefs {
		p.set(strings.Repeat("a", i%20+1)+"."+string(rune('a'+i%26)), "1")
	}
	if len(p.all) > mostPrefs {
		t.Errorf("%d mục, không giới hạn", len(p.all))
	}
}

func TestSwitchLanguage(t *testing.T) {
	defer lang.Set("vi")
	f := manage(t)
	page := func() string {
		res := f.call("GET", "/", "", nil)
		b, _ := io.ReadAll(res.Body)
		return string(b)
	}
	if s := page(); !strings.Contains(s, `<html lang="vi"`) || !strings.Contains(s, `src="vi.js"`) {
		t.Fatalf("mặc định phải là tiếng Việt: %s", s)
	}
	if got := f.call("POST", "/api/prefs", `{"key":"lang","value":"en"}`, nil).StatusCode; got != 204 {
		t.Fatal(got)
	}
	if s := page(); !strings.Contains(s, `<html lang="en" data-prefs="{&#34;lang&#34;:&#34;en&#34;}"`) || !strings.Contains(s, `src="en.js"`) {
		t.Fatalf("chưa đổi sang tiếng Anh: %s", s)
	}
	if note("mode", "disabled", "") == "" || !strings.HasPrefix(ask(lang.Now().Titles["mode disabled"], target{name: "x"}, nil), "Disable service?") {
		t.Error("hộp xác nhận chưa đổi theo")
	}
	if got := f.call("POST", "/api/prefs", `{"key":"lang","value":"xx"}`, nil).StatusCode; got != 400 {
		t.Error(got)
	}
}
