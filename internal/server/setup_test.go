package server

import (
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

type fakeInstaller struct {
	mu  sync.Mutex
	did []string
	err error
}

func (f *fakeInstaller) Check(dir string) model.InstallTarget {
	if dir == "xấu" {
		return model.InstallTarget{Dir: dir, Problem: "path"}
	}
	return model.InstallTarget{Dir: dir + `\S-ware`}
}
func (f *fakeInstaller) Pick(_, start string) (string, error) { return start + "2", nil }
func (f *fakeInstaller) Installed() (string, string, bool)    { return "", "", false }
func (f *fakeInstaller) Install(dir string, _ bool) error {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.did = append(f.did, dir)
	return f.err
}
func (f *fakeInstaller) Open() error { return nil }

func TestSetup(t *testing.T) {
	do, answer, asked := &fakeInstaller{}, true, ""
	u, err := NewSetup(do, fstest.MapFS{"setup.html": {Data: []byte("trang cài")}}, "", func(_, text string) bool { asked = text; return answer })
	if err != nil {
		t.Fatal(err)
	}
	go u.Serve()
	t.Cleanup(u.Close)

	res, err := noFollow.Get(u.LoginURL())
	if err != nil || res.StatusCode != http.StatusSeeOther {
		t.Fatal(err, res)
	}
	loc, _ := url.Parse(res.Header.Get("Location"))
	send := func(method, path, body, page string) (int, string) {
		t.Helper()
		req, _ := http.NewRequest(method, "http://"+u.host+path, strings.NewReader(body))
		req.Header.Set("Origin", "http://"+u.host)
		req.Header.Set(header, page)
		req.AddCookie(res.Cookies()[0])
		r, err := noFollow.Do(req)
		if err != nil {
			t.Fatal(err)
		}
		defer r.Body.Close()
		b, _ := io.ReadAll(r.Body)
		return r.StatusCode, string(b)
	}

	const install = "/api/setup/install"
	if code, _ := send("POST", install, `{"dir":"E:"}`, "sai"); code != http.StatusUnauthorized || len(do.did) != 0 {
		t.Fatalf("thiếu mã trang mà vẫn vào được: %d %v", code, do.did)
	}
	if code, body := send("GET", "/", "", ""); code != 200 || !strings.Contains(body, "trang cài") {
		t.Fatalf("trang gốc: %d %s", code, body)
	}
	if code, _ := send("GET", "/api/services", "", loc.Fragment); code != http.StatusNotFound {
		t.Errorf("bộ cài không được mở các chức năng khác: %d", code)
	}
	if code, body := send("POST", install, `{"dir":"xấu"}`, loc.Fragment); code != http.StatusConflict || !strings.Contains(body, "folder") || asked != "" {
		t.Errorf("thư mục không hợp lệ: %d %s", code, body)
	}
	answer = false
	if code, body := send("POST", install, `{"dir":"E:"}`, loc.Fragment); !strings.Contains(body, "cancelled") || len(do.did) != 0 {
		t.Errorf("bấm Không mà vẫn cài: %d %s %v", code, body, do.did)
	}
	answer, do.err = true, model.ErrDeclined
	if _, body := send("POST", install, `{"dir":"E:"}`, loc.Fragment); !strings.Contains(body, "declined") {
		t.Errorf("từ chối quyền quản trị: %s", body)
	}
	do.did, do.err = nil, nil
	if code, body := send("POST", install, `{"dir":"E:","desktop":true}`, loc.Fragment); code != http.StatusNoContent || len(do.did) != 1 || do.did[0] != `E:\S-ware` {
		t.Errorf("cài: %d %s %v", code, body, do.did)
	}
	if !strings.Contains(asked, `E:\S-ware`) {
		t.Errorf("hộp xác nhận phải nói rõ nơi sẽ cài: %q", asked)
	}
	var got model.InstallTarget
	_, body := send("POST", "/api/setup/pick", `{"dir":"E:"}`, loc.Fragment)
	if json.Unmarshal([]byte(body), &got); got.Dir != `E:2\S-ware` {
		t.Errorf("chọn thư mục: %s", body)
	}

	// Cửa sổ đóng thì bộ cài phải thoát, nhưng không được thoát khi đang cài dở.
	req, _ := http.NewRequest("GET", "http://"+u.host+"/api/setup/alive", nil)
	req.Header.Set(header, loc.Fragment)
	req.AddCookie(res.Cookies()[0])
	window, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	ended := make(chan struct{})
	go func() { u.Wait(50*time.Millisecond, 50*time.Millisecond); close(ended) }()
	still := func(why string) {
		t.Helper()
		select {
		case <-ended:
			t.Fatal(why)
		case <-time.After(300 * time.Millisecond):
		}
	}
	still("thoát khi cửa sổ còn mở")
	u.asking.Lock()
	window.Body.Close()
	still("thoát khi đang cài")
	u.asking.Unlock()
	select {
	case <-ended:
	case <-time.After(5 * time.Second):
		t.Fatal("cửa sổ đã đóng mà bộ cài không thoát")
	}
}
