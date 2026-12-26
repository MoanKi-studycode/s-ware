package server

import (
	"encoding/json"
	"net/http"

	"github.com/MoanKi-studycode/s-ware/internal/engine"
	"github.com/MoanKi-studycode/s-ware/internal/model"
)

func reply(w http.ResponseWriter, v any) {
	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(v)
}

// tidy bỏ ký tự đánh lừa mắt khỏi chữ do chương trình khác đặt.
func tidy(texts ...*string) {
	for _, t := range texts {
		*t = engine.Clean(*t)
	}
}

func tidyFile(f *model.FileInfo) *model.FileInfo {
	if f == nil {
		return nil
	}
	c := *f // bản gốc đang được các luồng khác đọc
	if c.Sig.State != model.SigValid {
		c.Title = "" // tên do file tự khai, chỉ hiện khi có chữ ký bảo đảm
	}
	tidy(&c.Title, &c.Company, &c.Version, &c.Package, &c.Sig.Signer)
	return &c
}

func (s *Server) detail(w http.ResponseWriter, r *http.Request) {
	var id model.ID
	if err := id.UnmarshalText([]byte(r.URL.Query().Get("id"))); err != nil {
		fail(w, http.StatusBadRequest, "request")
		return
	}
	d, err := s.opt.Source.Detail(id)
	if err != nil {
		failWith(w, err)
		return
	}
	d.File = tidyFile(d.File)
	tidy(&d.CommandLine)
	if row, ok := s.hub.find(id); ok && engine.IsWSL(&row) {
		d.Linux = s.linux.now(s.opt.Source)
	}
	reply(w, d)
}

func (s *Server) services(w http.ResponseWriter, _ *http.Request) {
	list, err := s.opt.Source.Services()
	if err != nil {
		failWith(w, err)
		return
	}
	paths := make(map[string]string, len(list))
	for i := range list {
		v := &list[i]
		engine.Service(v)
		engine.ServiceRisk(v, s.Trusted)
		v.File = tidyFile(v.File)
		real := v.Path
		tidy(&v.Name, &v.Display, &v.About, &v.User, &v.Path, &v.Command)
		paths[v.Path] = real
	}
	s.remember("services", paths)
	reply(w, list)
}

func (s *Server) startup(w http.ResponseWriter, _ *http.Request) {
	list, err := s.opt.Source.Startup()
	if err != nil {
		failWith(w, err)
		return
	}
	paths := make(map[string]string, len(list))
	for i := range list {
		v := &list[i]
		engine.Startup(v)
		engine.StartupRisk(v, s.Trusted)
		v.File = tidyFile(v.File)
		real := v.Path
		tidy(&v.ID, &v.Name, &v.Path, &v.Command)
		paths[v.Path] = real
	}
	s.remember("startup", paths)
	reply(w, list)
}

func (s *Server) tasks(w http.ResponseWriter, _ *http.Request) {
	list, err := s.opt.Source.Tasks()
	if err != nil {
		failWith(w, err)
		return
	}
	paths := make(map[string]string, len(list))
	for i := range list {
		v := &list[i]
		engine.Task(v)
		engine.TaskRisk(v, s.Trusted)
		v.File = tidyFile(v.File)
		real := v.Program
		tidy(&v.Path, &v.Author, &v.About, &v.User, &v.Command, &v.Program)
		for j := range v.Also {
			tidy(&v.Also[j])
		}
		paths[v.Program] = real
	}
	s.remember("tasks", paths)
	reply(w, list)
}

func (s *Server) hardware(w http.ResponseWriter, _ *http.Request) {
	health, err := s.opt.Source.Health()
	if err != nil {
		failWith(w, err)
		return
	}
	engine.HealthOf(health)
	s.wear.fill(health.Parts, s.now())
	for i := range health.Parts {
		p := &health.Parts[i]
		tidy(&p.Name, &p.Model, &p.Maker, &p.Slot, &p.Driver, &p.DriverDate) // tên do nhà sản xuất tự ghi
	}
	reply(w, struct {
		Items []model.Part `json:"items"`
		Blind []string     `json:"blind"`
	}{append([]model.Part{}, health.Parts...), append([]string{}, health.Blind...)})
}

func (s *Server) remember(list string, paths map[string]string) {
	delete(paths, "")
	s.mu.Lock()
	s.paths[list] = paths
	s.mu.Unlock()
}

// knownPath chỉ nhận đường dẫn S-ware đã tự tìm thấy. Nhờ vậy giao diện không thể bị lợi dụng
// để dò hay mở file tùy ý trên máy.
func (s *Server) knownPath(shown string) (string, bool) {
	if shown == "" {
		return "", false
	}
	if s.hub.hasPath(shown) {
		return shown, true
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	for _, paths := range s.paths {
		if real, ok := paths[shown]; ok {
			return real, true
		}
	}
	return "", false
}

func (s *Server) icon(w http.ResponseWriter, r *http.Request) {
	path, ok := s.knownPath(r.URL.Query().Get("path"))
	if !ok {
		failWith(w, model.ErrGone)
		return
	}
	png, err := s.opt.Source.Icon(path)
	if err != nil {
		w.WriteHeader(http.StatusNoContent) // nhiều file không có biểu tượng, không phải lỗi
		return
	}
	w.Header().Set("Content-Type", "image/png")
	w.Write(png)
}

// reveal mở thư mục chứa file. Không hỏi lại vì không có gì bị thay đổi.
func (s *Server) reveal(w http.ResponseWriter, r *http.Request) {
	var req struct {
		Path string `json:"path"`
	}
	if !decode(w, r, &req) {
		return
	}
	path, ok := s.knownPath(req.Path)
	if !ok {
		failWith(w, model.ErrGone)
		return
	}
	if err := s.opt.Source.Reveal(path); err != nil {
		failWith(w, err)
		return
	}
	w.WriteHeader(http.StatusNoContent)
}
