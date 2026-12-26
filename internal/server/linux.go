package server

import (
	"errors"
	"fmt"
	"net/http"
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/engine"
	"github.com/MoanKi-studycode/s-ware/internal/lang"
	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// linuxList nhớ câu trả lời trong nửa phút, vì mỗi lần hỏi là một lần chạy wsl.exe.
type linuxList struct {
	mu    sync.Mutex
	at    time.Time
	names []string
}

func (l *linuxList) now(src model.Source) []string {
	l.mu.Lock()
	defer l.mu.Unlock()
	if time.Since(l.at) > 30*time.Second {
		names, err := src.Linux()
		if err != nil {
			names = nil
		}
		for i := range names {
			names[i] = engine.Clean(names[i])
		}
		l.at, l.names = time.Now(), names
	}
	return l.names
}

func (l *linuxList) forget() {
	l.mu.Lock()
	l.at = time.Time{}
	l.mu.Unlock()
}

// vmWait là thời gian chờ Windows trả lại RAM. Đủ cho vài lần lấy mẫu.
var vmWait = 15 * time.Second

func (s *Server) wslVM() (model.Row, bool) {
	rows := s.hub.rowsNow()
	if i := slices.IndexFunc(rows, func(r model.Row) bool { return engine.IsWSL(&r) }); i >= 0 {
		return rows[i], true
	}
	return model.Row{}, false
}

func (s *Server) released(vm model.ID) bool {
	for end := time.Now().Add(vmWait); ; time.Sleep(vmWait / 50) {
		if _, still := s.hub.find(vm); !still {
			return true
		}
		if time.Now().After(end) {
			return false
		}
	}
}

// stopLinux tắt máy ảo WSL. Tiến trình giữ RAM của nó thuộc về Windows nên không dừng thẳng được, phải nhờ wsl.exe.
//
// Có khi Linux đã tắt hết mà Windows vẫn giữ RAM. Khi đó S-ware hỏi thêm một lần rồi khởi động lại dịch vụ WSL, và nói thật nếu
// vẫn không được.
func (s *Server) stopLinux(w http.ResponseWriter, _ *http.Request) {
	vm, ok := s.wslVM()
	if !ok {
		failWith(w, model.ErrGone)
		return
	}
	words := lang.Now()
	s.linux.forget() // hỏi lại ngay trước khi tắt, để hộp xác nhận nêu đúng thứ sẽ bị dừng
	text := fmt.Sprintf(words.LinuxAsk, size(vm.Mem)) + "\n\n"
	switch names := s.linux.now(s.opt.Source); {
	case names == nil:
	case len(names) == 0:
		text += words.LinuxNone + "\n"
	default:
		text += words.LinuxStops + "\n" + bullets(names, 12) + "\n"
	}
	if apps := s.namesOf(strings.Fields(vm.VMFor)); len(apps) > 0 {
		text += words.LinuxApps + "\n" + bullets(apps, 12) + "\n"
	}
	http.NewResponseController(w).SetReadDeadline(time.Time{})
	switch ok, busy := s.confirm(words.LinuxOff, strings.TrimSpace(text)+"\n\n"+words.LinuxNote); {
	case busy:
		fail(w, http.StatusConflict, "busy")
		return
	case !ok:
		fail(w, http.StatusConflict, "cancelled")
		return
	}
	defer s.linux.forget()
	if err := s.opt.Source.StopLinux(); err != nil {
		failWith(w, err)
		return
	}
	if !s.released(vm.ID) {
		if ok, _ := s.confirm(words.LinuxHeld, fmt.Sprintf(words.LinuxHeldAsk, size(vm.Mem))); !ok {
			failWith(w, model.ErrHeld)
			return
		}
		if err := s.restartWSL(); err != nil {
			failWith(w, err)
			return
		}
		if !s.released(vm.ID) {
			failWith(w, model.ErrHeld)
			return
		}
	}
	reply(w, map[string]uint64{"freed": vm.Mem})
}

// restartWSL dừng rồi chạy lại dịch vụ WSL trong một lần xin quyền. Bản WSL đi kèm Windows cũ dùng tên thứ hai.
func (s *Server) restartWSL() error {
	for _, name := range []string{"WSLService", "LxssManager"} {
		list, err := s.opt.Source.Plan("run", name, "stopped")
		if errors.Is(err, model.ErrGone) {
			continue
		}
		if err != nil {
			return model.ErrHeld
		}
		for _, c := range slices.Backward(slices.Clone(list)) {
			list = append(list, model.Change{Kind: c.Kind, ID: c.ID, From: c.To, To: c.From})
		}
		_, err = s.opt.Source.Apply(list)
		return err
	}
	return model.ErrHeld
}

// namesOf đổi mã nhóm thành tên hiện trên giao diện.
func (s *Server) namesOf(roots []string) []string {
	var out []string
	for _, r := range s.hub.rowsNow() {
		if name := r.Title; slices.Contains(roots, r.ID.String()) {
			if name == "" {
				name = r.Name
			}
			if name = clip(engine.Clean(name)); !slices.Contains(out, name) {
				out = append(out, name)
			}
		}
	}
	return out
}
