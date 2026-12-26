// Package server là máy chủ HTTP nội bộ phục vụ giao diện.
//
// Mọi chương trình và mọi trang web trên máy đều gọi được tới 127.0.0.1, nên máy chủ coi
// mọi yêu cầu là không đáng tin cho tới khi qua hết các lớp trong guard và auth.
package server

import (
	"context"
	"crypto/rand"
	"crypto/subtle"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"io/fs"
	"net"
	"net/http"
	"path/filepath"
	"strconv"
	"sync"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/lang"
	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// Version là phiên bản S-ware, phải khớp với tag khi phát hành. Là biến chứ không phải hằng, để lệnh
// đóng gói ghi được phần "-rc.1" của bản thử mà không phải sửa mã.
var Version = "0.5.0"

const (
	header      = "X-S-Ware"
	loginTTL    = time.Minute
	maxLogins   = 8
	maxSessions = 8
	csp         = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; connect-src 'self'; " +
		"base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
)

// Options là những gì máy chủ cần từ bên ngoài.
type Options struct {
	Source model.Source
	Web    fs.FS
	Demo   bool
	// Confirm hỏi người dùng bằng hộp thoại nằm ngoài trình duyệt, để mã chạy trong
	// trình duyệt không tự bấm đồng ý được.
	Confirm func(title, text string) bool
	// Changed được gọi sau khi người dùng đổi một lựa chọn trong giao diện. Có thể trống.
	Changed func(key, value string)
	// Tell hiện một thông báo cạnh đồng hồ; bấm vào thì mở tab đã nêu. Có thể trống.
	Tell func(title, text, tab string)
	// Dir là thư mục giữ nhật ký hoàn tác và danh sách tin cậy. Trống thì chỉ giữ trong RAM.
	Dir string
}

type session struct{ cookie, page string }

type Server struct {
	opt    Options
	ln     net.Listener
	host   string
	cookie string
	http   *http.Server
	now    func() time.Time
	hub    hub
	asking sync.Mutex
	page   string // trang gốc
	door   string // đường đăng nhập. Edge nhớ kích thước cửa sổ theo đường này

	history *history
	trust   *trust
	prefs   *prefs

	autoruns *autoruns
	slow     *slowLog
	linux    linuxList
	wear     *wearLog
	game     *game
	sweeping sync.Mutex // mỗi lúc chỉ quét hoặc dọn một việc

	mu       sync.Mutex
	logins   map[string]time.Time
	sessions []session
	labels   map[string]map[string]string // danh sách -> mã của mục bị chấm điểm -> mô tả để hỏi người dùng
	found    []model.Junk                 // kết quả đo file thừa gần nhất
	strays   map[string]model.Stray       // file lạ tìm thấy lần quét gần nhất
	paths    map[string]map[string]string // danh sách -> đường dẫn đã hiện -> đường dẫn thật
}

func (o Options) file(name string) string {
	if o.Dir == "" {
		return ""
	}
	return filepath.Join(o.Dir, name)
}

// listen mở cổng ngẫu nhiên trên 127.0.0.1. Gọi route rồi Serve để bắt đầu nhận yêu cầu.
func listen(opt Options) (*Server, error) {
	saved := openPrefs(opt.file(prefsFile))
	lang.Set(saved.get("lang"))
	ln, err := net.Listen("tcp4", "127.0.0.1:0")
	if err != nil {
		return nil, err
	}
	port := ln.Addr().(*net.TCPAddr).Port
	s := &Server{
		opt: opt, ln: ln, now: time.Now, prefs: saved,
		page: "index.html", door: "/login", host: ln.Addr().String(),
		// Trình duyệt dùng chung cookie giữa các cổng của 127.0.0.1. Có số cổng trong tên
		// thì bản mô phỏng và bản thật chạy cùng lúc không ghi đè cookie của nhau.
		cookie: "sware_" + strconv.Itoa(port),
		logins: map[string]time.Time{}, paths: map[string]map[string]string{}, labels: map[string]map[string]string{},
	}
	return s, nil
}

// New chuẩn bị máy chủ của giao diện chính.
func New(opt Options) (*Server, error) {
	past, err := openHistory(opt.file("thay-doi.json"))
	if err != nil {
		return nil, fmt.Errorf("%s\n%w", lang.Now().NoHistory, err)
	}
	known, err := openTrust(opt.file("tin-cay.json"))
	if err != nil {
		return nil, fmt.Errorf("%s\n%w", lang.Now().NoTrust, err)
	}
	s, err := listen(opt)
	if err != nil {
		return nil, err
	}
	s.history, s.trust = past, known
	s.autoruns, s.slow = openAutoruns(opt.file("tu-chay.json")), openSlow(opt.file("may-nang.json"))
	s.wear, s.game = openWear(opt.file("o-dia.json")), openGame(opt.file("choi-game.json"))
	s.hub.init()

	mux := http.NewServeMux()
	mux.HandleFunc("GET /api/stream", s.auth(s.stream))
	mux.HandleFunc("GET /api/detail", s.auth(s.detail))
	mux.HandleFunc("GET /api/services", s.auth(s.services))
	mux.HandleFunc("GET /api/startup", s.auth(s.startup))
	mux.HandleFunc("GET /api/tasks", s.auth(s.tasks))
	mux.HandleFunc("GET /api/safety", s.auth(s.safety))
	mux.HandleFunc("GET /api/checkup", s.auth(s.checkup))
	mux.HandleFunc("GET /api/hardware", s.auth(s.hardware))
	mux.HandleFunc("POST /api/trust", s.auth(s.setTrust))
	mux.HandleFunc("GET /api/icon", s.auth(s.icon))
	mux.HandleFunc("POST /api/reveal", s.auth(s.reveal))
	mux.HandleFunc("POST /api/process", s.auth(s.process))
	mux.HandleFunc("GET /api/history", s.auth(s.changes))
	mux.HandleFunc("POST /api/change", s.auth(s.change))
	mux.HandleFunc("POST /api/undo", s.auth(s.undo))
	mux.HandleFunc("POST /api/batch", s.auth(s.batch))
	mux.HandleFunc("POST /api/news", s.auth(s.seenNews))
	mux.HandleFunc("POST /api/pick", s.auth(s.pick))
	mux.HandleFunc("POST /api/game", s.auth(s.setGame))
	mux.HandleFunc("GET /api/junk", s.auth(s.junk))
	mux.HandleFunc("GET /api/hunt", s.auth(s.hunt))
	mux.HandleFunc("POST /api/clean", s.auth(s.clean))
	mux.HandleFunc("POST /api/trash", s.auth(s.trash))
	mux.HandleFunc("POST /api/settings", s.auth(s.settings))
	mux.HandleFunc("POST /api/linux", s.auth(s.stopLinux))
	s.route(mux)
	return s, nil
}

// route thêm phần mà trang nào cũng cần: đăng nhập, lựa chọn của người dùng và file giao diện.
func (s *Server) route(mux *http.ServeMux) {
	mux.HandleFunc("GET "+s.door, s.login)
	mux.HandleFunc("POST /api/prefs", s.auth(s.setPref))
	mux.HandleFunc("GET /{$}", s.index)
	mux.Handle("GET /", http.FileServerFS(s.opt.Web))
	s.http = &http.Server{
		Handler:           s.guard(mux),
		ReadHeaderTimeout: 5 * time.Second,
		ReadTimeout:       10 * time.Second,
		IdleTimeout:       time.Minute,
		MaxHeaderBytes:    16 << 10,
	}
}

func (s *Server) Serve() error {
	if err := s.http.Serve(s.ln); !errors.Is(err, http.ErrServerClosed) {
		return err
	}
	return nil
}

func (s *Server) Close() { s.http.Close() }

// LoginURL tạo địa chỉ mở giao diện, dùng được một lần trong 1 phút. Địa chỉ này hiện trong
// dòng lệnh của trình duyệt nên chương trình khác đọc được; dùng một lần thì đọc được cũng vô ích.
func (s *Server) LoginURL() string {
	key := rand.Text()
	s.mu.Lock()
	defer s.mu.Unlock()
	oldest, when := "", time.Time{}
	for k, exp := range s.logins {
		if s.now().After(exp) {
			delete(s.logins, k)
		} else if oldest == "" || exp.Before(when) {
			oldest, when = k, exp
		}
	}
	if len(s.logins) >= maxLogins {
		delete(s.logins, oldest)
	}
	s.logins[key] = s.now().Add(loginTTL)
	return "http://" + s.host + s.door + "?k=" + key
}

func (s *Server) login(w http.ResponseWriter, r *http.Request) {
	key := r.URL.Query().Get("k")
	s.mu.Lock()
	exp, ok := s.logins[key]
	delete(s.logins, key)
	if !ok || s.now().After(exp) {
		s.mu.Unlock()
		w.Header().Set("Content-Type", "text/plain; charset=utf-8")
		w.WriteHeader(http.StatusForbidden)
		io.WriteString(w, lang.Now().UsedLink+"\n")
		return
	}
	ses := session{cookie: rand.Text(), page: rand.Text()}
	if len(s.sessions) >= maxSessions {
		s.sessions = s.sessions[1:]
	}
	s.sessions = append(s.sessions, ses)
	s.mu.Unlock()

	http.SetCookie(w, &http.Cookie{Name: s.cookie, Value: ses.cookie, Path: "/", HttpOnly: true, SameSite: http.SameSiteStrictMode})
	// Mã trang nằm sau dấu # nên không bao giờ được gửi lên mạng. Cookie thì lộ cho máy chủ ở
	// cổng khác của 127.0.0.1, vì vậy chỉ có cookie là chưa đủ để vào.
	http.Redirect(w, r, "/#"+ses.page, http.StatusSeeOther)
}

// guard chặn trang web lạ và gắn các header bảo vệ cho mọi câu trả lời.
func (s *Server) guard(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		h := w.Header()
		h.Set("Content-Security-Policy", csp)
		h.Set("X-Content-Type-Options", "nosniff")
		h.Set("X-Frame-Options", "DENY")
		h.Set("Referrer-Policy", "no-referrer")
		h.Set("Cross-Origin-Opener-Policy", "same-origin")
		h.Set("Cross-Origin-Resource-Policy", "same-origin")
		h.Set("Cache-Control", "no-store")

		// Host khác nghĩa là có tên miền đang trỏ về 127.0.0.1 để mượn quyền (DNS rebinding).
		if r.Host != s.host {
			fail(w, http.StatusForbidden, "host")
			return
		}
		if o, sent := r.Header["Origin"]; sent && (len(o) != 1 || o[0] != "http://"+s.host) {
			fail(w, http.StatusForbidden, "origin")
			return
		}
		next.ServeHTTP(w, r)
	})
}

// auth đòi cả cookie lẫn mã trang của cùng một phiên.
func (s *Server) auth(next http.HandlerFunc) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		if site := r.Header.Get("Sec-Fetch-Site"); site != "" && site != "same-origin" {
			fail(w, http.StatusForbidden, "origin")
			return
		}
		if r.Method != http.MethodGet && r.Header.Get("Origin") == "" {
			fail(w, http.StatusForbidden, "origin")
			return
		}
		c, err := r.Cookie(s.cookie)
		if err != nil || !s.known(c.Value, r.Header.Get(header)) {
			fail(w, http.StatusUnauthorized, "session")
			return
		}
		next(w, r)
	}
}

func (s *Server) known(cookie, page string) bool {
	s.mu.Lock()
	defer s.mu.Unlock()
	found := 0
	for _, ses := range s.sessions {
		found |= subtle.ConstantTimeCompare([]byte(ses.cookie), []byte(cookie)) &
			subtle.ConstantTimeCompare([]byte(ses.page), []byte(page))
	}
	return found == 1
}

// maxTargets đủ cho một trình duyệt mở rất nhiều thẻ.
const maxTargets = 500

func decode(w http.ResponseWriter, r *http.Request, to any) bool {
	dec := json.NewDecoder(http.MaxBytesReader(w, r.Body, 64<<10))
	dec.DisallowUnknownFields()
	if err := dec.Decode(to); err != nil {
		fail(w, http.StatusBadRequest, "request")
		return false
	}
	return true
}

// process dừng, tạm dừng hoặc chạy tiếp một chương trình, có thể gồm nhiều tiến trình.
func (s *Server) process(w http.ResponseWriter, r *http.Request) {
	var req struct {
		IDs    []model.ID `json:"ids"`
		Action string     `json:"action"`
	}
	if !decode(w, r, &req) {
		return
	}
	var do func(model.ID) error
	var ask, note string
	words := lang.Now()
	switch req.Action {
	case "stop":
		do, ask, note = s.opt.Source.Stop, words.Stop, words.StopNote
	case "suspend":
		do, ask, note = s.opt.Source.Suspend, words.Suspend, words.SuspendNote
	case "resume":
		do, ask, note = s.opt.Source.Resume, words.Resume, words.ResumeNote
	}
	if do == nil || len(req.IDs) == 0 || len(req.IDs) > maxTargets {
		fail(w, http.StatusBadRequest, "request")
		return
	}
	// Tên và đường dẫn lấy từ số liệu của S-ware, không lấy từ yêu cầu, để hộp thoại không nói dối.
	var targets []model.Row
	for _, id := range req.IDs {
		row, ok := s.hub.find(id)
		if !ok {
			continue // tiến trình con tắt trong lúc người dùng bấm là chuyện thường
		}
		if row.Locked {
			failWith(w, model.ErrLocked)
			return
		}
		targets = append(targets, row)
	}
	if len(targets) == 0 {
		failWith(w, model.ErrGone)
		return
	}
	// Người dùng có thể nghĩ lâu trước hộp thoại, đừng để ReadTimeout cắt kết nối.
	http.NewResponseController(w).SetReadDeadline(time.Time{})
	switch ok, busy := s.confirm(fmt.Sprintf(words.Program, ask), question(ask, targets)+note); {
	case busy:
		fail(w, http.StatusConflict, "busy")
		return
	case !ok:
		fail(w, http.StatusConflict, "cancelled")
		return
	}
	done := 0
	var first error
	for _, t := range targets {
		switch err := do(t.ID); {
		case err == nil:
			done++
		case errors.Is(err, model.ErrGone) && len(targets) > 1: // tắt theo tiến trình chính
		case first == nil:
			first = err
		}
	}
	if first != nil {
		failWith(w, first)
		return
	}
	if done == 0 {
		failWith(w, model.ErrGone)
		return
	}
	w.WriteHeader(http.StatusNoContent)
}

// question liệt kê đúng những gì sắp bị tác động, kể cả khi yêu cầu trộn nhiều chương trình.
func question(ask string, targets []model.Row) string {
	const most = 6
	words := lang.Now()
	var paths []string
	count := map[string]int{}
	for _, t := range targets {
		path := t.Path
		if path == "" {
			path = fmt.Sprintf(words.NoPath, t.Name)
		}
		if count[path]++; count[path] == 1 {
			paths = append(paths, path)
		}
	}
	name := targets[0].Name
	if t := targets[0].Title; t != "" {
		name = t + " (" + name + ")"
	}
	b := ask + " " + name
	if len(paths) > 1 {
		b = fmt.Sprintf(words.Programs, ask, len(paths))
	}
	b += "?\n\n"
	for i, p := range paths {
		if i == most {
			b += fmt.Sprintf(words.MorePrograms, len(paths)-most) + "\n"
			break
		}
		b += p + "\n"
	}
	if len(targets) == 1 {
		b += "PID " + strconv.Itoa(int(targets[0].ID.PID))
	} else {
		b += fmt.Sprintf(words.Processes, len(targets))
	}
	return b + "\n\n"
}

// confirm hỏi người dùng. Mỗi lúc chỉ một hộp thoại, để không ai dồn hàng loạt hộp
// thoại cho người dùng bấm nhầm.
func (s *Server) confirm(title, text string) (ok, busy bool) {
	if !s.asking.TryLock() {
		return false, true
	}
	defer s.asking.Unlock()
	return s.opt.Confirm(title, text), false
}

// fail trả về mã lỗi; câu chữ nằm trong vi.js và en.js.
func fail(w http.ResponseWriter, status int, code string) {
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(status)
	json.NewEncoder(w).Encode(map[string]string{"error": code})
}

// conflicts là các lỗi do trạng thái của mục, giao diện có câu giải thích riêng cho từng lỗi.
var conflicts = map[error]string{
	model.ErrCore: "core", model.ErrNeeded: "needed", model.ErrProtected: "protected", model.ErrViewOnly: "viewonly", model.ErrSame: "same",
	model.ErrChanged: "changed", model.ErrRefused: "refused", model.ErrSlow: "slow", model.ErrOff: "off", model.ErrDeclined: "declined",
	model.ErrNoDelay: "nodelay", model.ErrInUse: "inuse", model.ErrHeld: "held",
}

func failWith(w http.ResponseWriter, err error) {
	status, code := codeOf(err)
	fail(w, status, code)
}

func codeOf(err error) (int, string) {
	for e, code := range conflicts {
		if errors.Is(err, e) {
			return http.StatusConflict, code
		}
	}
	switch {
	case errors.Is(err, model.ErrGone):
		return http.StatusNotFound, "gone"
	case errors.Is(err, model.ErrLocked):
		return http.StatusForbidden, "locked"
	case errors.Is(err, model.ErrDenied):
		return http.StatusForbidden, "denied"
	}
	return http.StatusInternalServerError, "failed"
}

// Run lấy mẫu cho tới khi ctx đóng: 2 giây một lần khi có người xem, 5 giây khi chạy nền.
func (s *Server) Run(ctx context.Context, feed func(*model.Sample) *model.State) error {
	s.wake() // lần trước S-ware có thể đã bị tắt khi đang ở chế độ chơi game
	go s.watchAutoruns(ctx)
	go s.watchWear(ctx)
	go func() {
		for {
			select {
			case <-ctx.Done():
				return
			case e := <-s.slow.in:
				s.slow.add(e, s.now())
			}
		}
	}()
	wait := time.NewTimer(0)
	defer wait.Stop()
	for n := 0; ; n++ {
		select {
		case <-ctx.Done():
			return nil
		case <-wait.C:
		case <-s.hub.wake: // vừa có người mở giao diện, không bắt họ chờ hết nhịp 5 giây
		}
		sample, err := s.opt.Source.Sample()
		if err != nil {
			return err
		}
		st := feed(sample)
		s.slow.note(st.Slow)
		s.hub.publish(st)
		switch {
		case n == 0:
			wait.Reset(500 * time.Millisecond) // CPU cần hai lần chụp mới tính được
		case s.hub.watched():
			wait.Reset(2 * time.Second)
		default:
			wait.Reset(5 * time.Second)
		}
	}
}
