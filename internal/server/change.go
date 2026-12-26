package server

import (
	"errors"
	"fmt"
	"net/http"
	"strings"
	"time"
	"unicode/utf8"

	"github.com/MoanKi-studycode/s-ware/internal/engine"
	"github.com/MoanKi-studycode/s-ware/internal/lang"
	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// target là đúng một mục mà người dùng đang trỏ vào, đọc lại từ Windows ngay trước khi hỏi.
type target struct {
	name, path string
	category   string
	locked     bool
	protected  bool
}

// catalog đọc mỗi danh sách một lần cho cả yêu cầu, để tắt 20 mục không phải đọc 20 lần.
type catalog struct {
	s        *Server
	startups []model.Startup
	services []model.Service
	tasks    []model.Task
}

func (s *Server) find(kind, shown string) (id string, t target, err error) {
	return (&catalog{s: s}).find(kind, shown)
}

// find đọc lại danh sách rồi tìm mục theo mã đang hiện trên giao diện. Mã đã được làm sạch nên hai mục
// khác nhau có thể trông giống nhau; khi đó từ chối, không đoán.
func (l *catalog) find(kind, shown string) (id string, t target, err error) {
	var found []string
	add := func(real string, v target) {
		if engine.Clean(real) == shown {
			found, t = append(found, real), v
		}
	}
	switch kind {
	case "startup":
		if l.startups == nil {
			if l.startups, err = l.s.opt.Source.Startup(); err != nil {
				return "", t, err
			}
		}
		for i := range l.startups {
			v := &l.startups[i]
			engine.Startup(v)
			add(v.ID, target{name: v.Name, path: v.Path, category: v.Category})
		}
	case "task":
		if l.tasks == nil {
			if l.tasks, err = l.s.opt.Source.Tasks(); err != nil {
				return "", t, err
			}
		}
		for i := range l.tasks {
			v := &l.tasks[i]
			engine.Task(v)
			add(v.Path, target{name: v.Path, path: v.Program, category: v.Category, locked: v.Locked})
		}
	case "run", "mode":
		if l.services == nil {
			if l.services, err = l.s.opt.Source.Services(); err != nil {
				return "", t, err
			}
		}
		for i := range l.services {
			v := &l.services[i]
			engine.Service(v)
			add(v.Name, serviceTarget(v))
		}
	}
	if len(found) != 1 {
		return "", t, model.ErrGone
	}
	return found[0], t, nil
}

func serviceTarget(v *model.Service) target {
	name := v.Name
	if v.Display != "" && v.Display != v.Name {
		name = v.Display + " (" + v.Name + ")"
	}
	return target{name: name, path: v.Path, category: v.Category, locked: v.Locked, protected: v.Protected}
}

// change bật, tắt hoặc đổi một mục.
func (s *Server) change(w http.ResponseWriter, r *http.Request) {
	var req struct {
		Kind string `json:"kind"`
		ID   string `json:"id"`
		To   string `json:"to"`
	}
	if !decode(w, r, &req) {
		return
	}
	title := lang.Now().Titles[req.Kind+" "+req.To]
	if title == "" || req.ID == "" {
		fail(w, http.StatusBadRequest, "request")
		return
	}
	id, t, err := s.find(req.Kind, req.ID)
	switch {
	case err != nil:
	case t.locked:
		err = model.ErrCore
	case t.protected:
		err = model.ErrProtected
	}
	if err != nil {
		failWith(w, err)
		return
	}
	plan, err := s.opt.Source.Plan(req.Kind, id, req.To)
	if err != nil {
		failWith(w, err)
		return
	}
	others, err := s.others(plan, id)
	if err != nil {
		failWith(w, err)
		return
	}
	http.NewResponseController(w).SetReadDeadline(time.Time{})
	s.perform(w, title, ask(title, t, others)+note(req.Kind, req.To, t.category), entry{
		Title: title, Name: clip(engine.Clean(t.name)), Changes: plan,
	})
}

// others nêu tên các dịch vụ bị kéo theo. Có phần lõi trong đó thì từ chối cả việc.
func (s *Server) others(plan []model.Change, id string) ([]string, error) {
	if len(plan) < 2 {
		return nil, nil
	}
	list, err := s.opt.Source.Services()
	if err != nil {
		return nil, err
	}
	known := map[string]target{}
	for i := range list {
		engine.Service(&list[i])
		known[list[i].Name] = serviceTarget(&list[i])
	}
	var out []string
	for _, c := range plan {
		if c.ID == id {
			continue
		}
		t, ok := known[c.ID]
		if !ok {
			t.name = c.ID
		}
		if t.locked || t.protected {
			return nil, model.ErrNeeded
		}
		out = append(out, t.name)
	}
	return out, nil
}

func note(kind, to, category string) string {
	words := lang.Now()
	b := words.Notes[kind+" "+to]
	if to != "on" && to != "running" && category == engine.CatSecurity {
		b = words.Security + "\n\n" + b
	}
	if (to == "on" || to == "running") && category == engine.CatUnknown {
		b = words.Unknown + "\n\n" + b
	}
	return strings.TrimSpace(b+"\n\n"+words.Admin) + " " + words.CanUndo
}

func ask(title string, t target, others []string) string {
	b := title + "?\n\n" + clip(engine.Clean(t.name)) + "\n"
	if t.path != "" && t.path != t.name {
		b += clip(engine.Clean(t.path)) + "\n"
	}
	if len(others) > 0 {
		b += "\n" + lang.Now().Dependents + "\n"
		const most = 12
		for i, name := range others {
			if i == most {
				b += fmt.Sprintf(lang.Now().MoreOthers, len(others)-most) + "\n"
				break
			}
			b += "- " + clip(engine.Clean(name)) + "\n"
		}
	}
	return b + "\n"
}

// clip cắt tên quá dài, để kẻ xấu không đẩy được phần cảnh báo ra khỏi hộp thoại.
func clip(s string) string {
	const most = 200
	if utf8.RuneCountInString(s) <= most {
		return s
	}
	return string([]rune(s)[:most]) + "..."
}

// perform hỏi người dùng, ghi trạng thái cũ xuống đĩa rồi mới thay đổi. Nhờ vậy dù S-ware bị tắt ngang
// giữa chừng thì vẫn còn đường hoàn tác.
func (s *Server) perform(w http.ResponseWriter, title, text string, e entry) {
	switch ok, busy := s.confirm(title, text); {
	case busy:
		fail(w, http.StatusConflict, "busy")
		return
	case !ok:
		fail(w, http.StatusConflict, "cancelled")
		return
	}
	id, err := s.history.add(e)
	if err != nil {
		fail(w, http.StatusInternalServerError, "history") // không lưu được đường về thì không đi
		return
	}
	s.autoruns.own(e.Changes, s.now())
	done, err := s.opt.Source.Apply(e.Changes)
	s.history.finish(id, done, err)
	if err != nil {
		if done > 0 {
			fail(w, http.StatusConflict, "partial")
			return
		}
		failWith(w, err)
		return
	}
	s.autoruns.handled(e.Changes)
	reply(w, map[string]int{"id": id})
}

// changes trả về nhật ký, mới nhất trước.
func (s *Server) changes(w http.ResponseWriter, _ *http.Request) {
	list := s.history.list()
	for i := range list {
		list[i].Title = lang.Title(list[i].Title)
	}
	reply(w, list)
}

// undo đưa một thay đổi về trạng thái cũ, theo thứ tự ngược lại.
func (s *Server) undo(w http.ResponseWriter, r *http.Request) {
	var req struct {
		ID int `json:"id"`
	}
	if !decode(w, r, &req) {
		return
	}
	e, ok := s.history.get(req.ID)
	if !ok || e.Undone {
		failWith(w, model.ErrGone)
		return
	}
	words := lang.Now()
	back := make([]model.Change, 0, len(e.Changes))
	text := fmt.Sprintf(words.UndoAsk, lang.Title(e.Title)) + "\n\n"
	const most = 20 // dài hơn thì hộp thoại tràn khỏi màn hình
	for i := len(e.Changes) - 1; i >= 0; i-- {
		c := e.Changes[i]
		back = append(back, model.Change{Kind: c.Kind, ID: c.ID, From: c.To, To: c.From})
		// Nhật ký nằm trong thư mục của người dùng nên chương trình khác sửa được. Nêu đúng mục sẽ bị
		// đổi, không dựa vào tên đã lưu.
		if len(back) <= most {
			text += clip(engine.Clean(c.ID)) + ": " + describe(c.Kind, c.From) + "\n"
		}
	}
	if len(back) > most {
		text += fmt.Sprintf(words.MoreItems, len(back)-most) + "\n"
	}
	http.NewResponseController(w).SetReadDeadline(time.Time{})
	switch ok, busy := s.confirm(words.Undo, text+"\n"+words.Admin); {
	case busy:
		fail(w, http.StatusConflict, "busy")
		return
	case !ok:
		fail(w, http.StatusConflict, "cancelled")
		return
	}
	if err := s.allowed(back); err != nil {
		failWith(w, err)
		return
	}
	s.autoruns.own(back, s.now())
	done, err := s.opt.Source.Apply(back)
	if err == nil {
		s.history.undone(req.ID)
		w.WriteHeader(http.StatusNoContent)
		return
	}
	if done > 0 && !errors.Is(err, model.ErrChanged) {
		fail(w, http.StatusConflict, "partial")
		return
	}
	failWith(w, err)
}

// allowed chặn việc mượn nút Hoàn tác để đổi phần lõi của Windows bằng một nhật ký bị sửa.
func (s *Server) allowed(list []model.Change) error {
	lists := &catalog{s: s}
	for _, c := range list {
		if c.To == "running" || c.To == "on" {
			continue
		}
		_, t, err := lists.find(c.Kind, engine.Clean(c.ID))
		if err != nil {
			return err
		}
		if t.locked {
			return model.ErrCore
		}
	}
	return nil
}

func describe(kind, state string) string {
	words := lang.Now()
	switch kind {
	case "startup":
		return words.PastStartup
	case "mode":
		return fmt.Sprintf(words.StartType, words.StartTypes[state])
	}
	return words.States[state]
}
