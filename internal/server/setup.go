package server

import (
	"fmt"
	"io/fs"
	"net/http"
	"sync/atomic"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/lang"
	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// Setup là máy chủ của bộ cài. Dùng chung guard, auth và phiên với giao diện chính, chỉ khác trang và việc làm được.
type Setup struct {
	*Server
	do     model.Installer
	seen   chan struct{} // có tín hiệu mỗi khi một cửa sổ mở hoặc đóng
	open   atomic.Int32
	opened atomic.Bool // đã mở bản vừa cài, không còn gì để làm
}

// NewSetup chuẩn bị bộ cài. dir là nơi giữ lựa chọn ngôn ngữ và nền, dùng chung với bản sẽ cài.
func NewSetup(do model.Installer, web fs.FS, dir string, confirm func(title, text string) bool) (*Setup, error) {
	s, err := listen(Options{Web: web, Confirm: confirm, Dir: dir})
	if err != nil {
		return nil, err
	}
	s.page, s.door = "setup.html", "/setup"
	u := &Setup{Server: s, do: do, seen: make(chan struct{}, 1)}
	mux := http.NewServeMux()
	mux.HandleFunc("GET /api/setup", s.auth(u.info))
	mux.HandleFunc("GET /api/setup/alive", s.auth(u.alive))
	mux.HandleFunc("POST /api/setup/check", s.auth(u.check))
	mux.HandleFunc("POST /api/setup/pick", s.auth(u.pick))
	mux.HandleFunc("POST /api/setup/install", s.auth(u.install))
	mux.HandleFunc("POST /api/setup/open", s.auth(u.start))
	s.route(mux)
	return u, nil
}

// Wait trả về khi người dùng đã đóng cửa sổ. Bộ cài không có biểu tượng ở khay, nên nếu không tự thoát thì nó
// chạy ngầm mãi mà không ai biết.
func (u *Setup) Wait(first, grace time.Duration) {
	timer := time.NewTimer(first)
	defer timer.Stop()
	for {
		select {
		case <-u.seen:
			if u.open.Load() > 0 {
				timer.Stop()
			} else {
				timer.Reset(grace) // tải lại trang cũng đóng kết nối, nên chờ một chút
			}
		case <-timer.C:
			// Đang cài thì chờ cho xong, kể cả khi cửa sổ đã bị đóng.
			if u.opened.Load() || u.asking.TryLock() {
				return
			}
			timer.Reset(grace)
		}
	}
}

func (u *Setup) signal() {
	select {
	case u.seen <- struct{}{}:
	default:
	}
}

// alive giữ kết nối tới khi cửa sổ đóng.
func (u *Setup) alive(w http.ResponseWriter, r *http.Request) {
	rc := http.NewResponseController(w)
	rc.SetReadDeadline(time.Time{})
	u.open.Add(1)
	u.signal()
	defer func() { u.open.Add(-1); u.signal() }()
	w.WriteHeader(http.StatusOK)
	rc.Flush()
	<-r.Context().Done()
}

func (u *Setup) info(w http.ResponseWriter, _ *http.Request) {
	dir, version, desktop := u.do.Installed()
	reply(w, map[string]any{"version": Version, "old": version, "oldDir": dir, "desktop": desktop, "target": u.do.Check("")})
}

type setupRequest struct {
	Dir     string `json:"dir"`
	Desktop bool   `json:"desktop"`
}

func (u *Setup) check(w http.ResponseWriter, r *http.Request) {
	var req setupRequest
	if decode(w, r, &req) {
		reply(w, u.do.Check(req.Dir))
	}
}

func (u *Setup) pick(w http.ResponseWriter, r *http.Request) {
	var req setupRequest
	if !decode(w, r, &req) {
		return
	}
	http.NewResponseController(w).SetReadDeadline(time.Time{})
	if !u.asking.TryLock() {
		fail(w, http.StatusConflict, "busy")
		return
	}
	defer u.asking.Unlock()
	switch dir, err := u.do.Pick(lang.Now().PickFolder, req.Dir); {
	case err != nil:
		failWith(w, err)
	case dir == "":
		w.WriteHeader(http.StatusNoContent)
	default:
		reply(w, u.do.Check(dir))
	}
}

func (u *Setup) install(w http.ResponseWriter, r *http.Request) {
	var req setupRequest
	if !decode(w, r, &req) {
		return
	}
	t := u.do.Check(req.Dir)
	if t.Problem != "" {
		fail(w, http.StatusConflict, "folder")
		return
	}
	http.NewResponseController(w).SetReadDeadline(time.Time{})
	words := lang.Now()
	question := fmt.Sprintf(words.InstallAsk, Version, t.Dir)
	if _, old, _ := u.do.Installed(); old != "" {
		question = fmt.Sprintf(words.UpdateAsk, old, Version, t.Dir)
	}
	// Giữ khóa trong cả lúc cài, không chỉ lúc hỏi, để Wait không thoát giữa chừng.
	if !u.asking.TryLock() {
		fail(w, http.StatusConflict, "busy")
		return
	}
	defer u.asking.Unlock()
	if !u.opt.Confirm(words.Setup, question) {
		fail(w, http.StatusConflict, "cancelled")
		return
	}
	if err := u.do.Install(t.Dir, req.Desktop); err != nil {
		failWith(w, err)
		return
	}
	w.WriteHeader(http.StatusNoContent)
}

func (u *Setup) start(w http.ResponseWriter, _ *http.Request) {
	if err := u.do.Open(); err != nil {
		failWith(w, err)
		return
	}
	u.opened.Store(true)
	w.WriteHeader(http.StatusNoContent)
}
