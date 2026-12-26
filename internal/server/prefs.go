package server

import (
	"encoding/json"
	"html"
	"io/fs"
	"net/http"
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"sync"

	"github.com/MoanKi-studycode/s-ware/internal/lang"
)

const prefsFile = "cai-dat.json"

// prefs là lựa chọn của người dùng: ngôn ngữ, nền sáng hay tối, cột đang xếp... Không để trong trình duyệt được,
// vì mỗi lần chạy S-ware dùng một cổng khác nên trình duyệt coi là trang khác và quên hết.
type prefs struct {
	mu   sync.Mutex
	file string
	all  map[string]string
}

var (
	prefKey   = regexp.MustCompile(`^[a-z.]{1,24}$`)
	prefValue = regexp.MustCompile(`^[a-z0-9 ]{0,40}$`)
)

const mostPrefs = 40

// openPrefs không báo lỗi: file cài đặt hỏng thì dùng mặc định, không đáng để S-ware không chạy.
func openPrefs(file string) *prefs {
	p := &prefs{file: file, all: map[string]string{}}
	if file == "" {
		return p
	}
	var saved map[string]string
	if b, err := os.ReadFile(file); err == nil && json.Unmarshal(b, &saved) == nil {
		for k, v := range saved {
			if prefKey.MatchString(k) && prefValue.MatchString(v) && len(p.all) < mostPrefs {
				p.all[k] = v
			}
		}
	}
	return p
}

// SavedLanguage chọn ngôn ngữ đã lưu, cho những câu phải nói trước khi máy chủ chạy.
func SavedLanguage(dir string) { lang.Set(openPrefs(filepath.Join(dir, prefsFile)).get("lang")) }

func (p *prefs) get(key string) string {
	p.mu.Lock()
	defer p.mu.Unlock()
	return p.all[key]
}

// set trả về false nếu khóa hoặc giá trị không hợp lệ.
func (p *prefs) set(key, value string) (ok bool, err error) {
	p.mu.Lock()
	defer p.mu.Unlock()
	_, known := p.all[key]
	if !prefKey.MatchString(key) || !prefValue.MatchString(value) || !known && len(p.all) >= mostPrefs || key == "lang" && !lang.Known(value) {
		return false, nil
	}
	p.all[key] = value
	if p.file == "" {
		return true, nil
	}
	b, err := json.MarshalIndent(p.all, "", " ")
	if err != nil {
		return true, err
	}
	return true, writeFile(p.file, b)
}

func (s *Server) setPref(w http.ResponseWriter, r *http.Request) {
	var req struct {
		Key   string `json:"key"`
		Value string `json:"value"`
	}
	if !decode(w, r, &req) {
		return
	}
	switch ok, err := s.prefs.set(req.Key, req.Value); {
	case !ok:
		fail(w, http.StatusBadRequest, "request")
		return
	case err != nil:
		fail(w, http.StatusInternalServerError, "unsaved")
		return
	}
	if req.Key == "lang" {
		lang.Set(req.Value)
	}
	if s.opt.Changed != nil {
		s.opt.Changed(req.Key, req.Value)
	}
	w.WriteHeader(http.StatusNoContent)
}

// index gắn lựa chọn đã lưu vào trang, để trang hiện đúng ngôn ngữ và màu nền ngay từ đầu.
func (s *Server) index(w http.ResponseWriter, _ *http.Request) {
	page, err := fs.ReadFile(s.opt.Web, s.page)
	if err != nil {
		http.Error(w, s.page, http.StatusInternalServerError)
		return
	}
	s.prefs.mu.Lock()
	code := s.prefs.all["lang"]
	saved, _ := json.Marshal(s.prefs.all)
	s.prefs.mu.Unlock()
	if !lang.Known(code) {
		code = "vi"
	}
	w.Header().Set("Content-Type", "text/html; charset=utf-8")
	w.Write([]byte(strings.NewReplacer(`<html lang="vi"`, `<html lang="`+code+`" data-prefs="`+html.EscapeString(string(saved))+`"`,
		`src="vi.js"`, `src="`+code+`.js"`).Replace(string(page))))
}
