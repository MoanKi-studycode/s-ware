package server

import (
	"net/http"
	"slices"

	"github.com/MoanKi-studycode/s-ware/internal/engine"
	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// checkup lọc những thứ đang tốn máy và những thứ tắt được. Dấu hiệu lạ thì hỏi riêng ở /api/safety.
func (s *Server) checkup(w http.ResponseWriter, _ *http.Request) {
	services, err := s.opt.Source.Services()
	if err != nil {
		failWith(w, err)
		return
	}
	startup, err := s.opt.Source.Startup()
	if err != nil {
		failWith(w, err)
		return
	}
	for i := range services {
		engine.Service(&services[i])
		engine.ServiceRisk(&services[i], s.Trusted)
	}
	for i := range startup {
		engine.Startup(&startup[i])
		engine.StartupRisk(&startup[i], s.Trusted)
	}
	out := engine.Check(s.hub.now(), services, startup)
	if slices.ContainsFunc(out.Heavy, func(h model.Heavy) bool { return h.Say == "wsl" }) {
		out.Linux = s.linux.now(s.opt.Source)
	}
	paths := map[string]string{}
	for i := range out.Spare {
		x := &out.Spare[i]
		real := x.Path
		tidy(&x.ID, &x.Name, &x.Path)
		paths[x.Path] = real
	}
	news := s.autoruns.news()
	for i := range news {
		x := &news[i]
		real := x.Path
		tidy(&x.ID, &x.Name, &x.Path)
		paths[x.Path] = real
	}
	slow := s.slow.list(s.now())
	for _, e := range slow {
		for _, c := range e.Top {
			paths[c.Path] = c.Path
		}
	}
	s.remember("checkup", paths)
	reply(w, struct {
		model.Checkup
		News []newcomer      `json:"news"`
		Slow []model.Episode `json:"slow"`
		Game gameView        `json:"game"`
	}{out, append([]newcomer{}, news...), slow, s.gameNow()})
}

// now trả về trạng thái mới nhất. Người gọi chỉ được đọc.
func (h *hub) now() *model.State {
	h.mu.Lock()
	defer h.mu.Unlock()
	return h.state
}

// Watch báo có người đang nhìn số liệu ở khay hệ thống, để lấy mẫu nhanh như khi mở giao diện. Gọi hàm trả về khi
// họ thôi nhìn.
func (s *Server) Watch() (stop func()) {
	v := s.hub.join()
	return func() { s.hub.leave(v) }
}

// Pref và SetPref cho phần nằm ngoài trình duyệt dùng chung file lựa chọn với giao diện.
func (s *Server) Pref(key string) string { return s.prefs.get(key) }

func (s *Server) SetPref(key, value string) { s.prefs.set(key, value) }
