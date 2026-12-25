package server

import (
	"errors"
	"net/http"
	"strconv"
	"strings"
	"time"
	"unicode/utf8"

	"github.com/MoanKi-studycode/s-ware/internal/engine"
	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// target là đúng một mục mà người dùng đang trỏ vào, đọc lại từ Windows ngay trước khi hỏi.
type target struct {
	name, path string
	category   string
	locked     bool
	protected  bool
}

// find đọc lại danh sách rồi tìm mục theo mã đang hiện trên giao diện. Mã đã được làm sạch nên hai mục
// khác nhau có thể trông giống nhau; khi đó từ chối, không đoán.
func (s *Server) find(kind, shown string) (id string, t target, err error) {
	var found []string
	add := func(real string, v target) {
		if engine.Clean(real) == shown {
			found, t = append(found, real), v
		}
	}
	switch kind {
	case "startup":
		list, err := s.opt.Source.Startup()
		if err != nil {
			return "", t, err
		}
		for i := range list {
			v := &list[i]
			engine.Startup(v)
			add(v.ID, target{name: v.Name, path: v.Path, category: v.Category})
		}
	case "task":
		list, err := s.opt.Source.Tasks()
		if err != nil {
			return "", t, err
		}
		for i := range list {
			v := &list[i]
			engine.Task(v)
			add(v.Path, target{name: v.Path, path: v.Program, category: v.Category, locked: v.Locked})
		}
	case "run", "mode":
		list, err := s.opt.Source.Services()
		if err != nil {
			return "", t, err
		}
		for i := range list {
			v := &list[i]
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
	title := titles[req.Kind+" "+req.To]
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

var titles = map[string]string{
	"startup on": "Bật khi đăng nhập", "startup off": "Tắt khi đăng nhập",
	"task on": "Bật tác vụ", "task off": "Tắt tác vụ",
	"run running": "Chạy dịch vụ", "run stopped": "Dừng dịch vụ",
	"mode auto": "Đặt dịch vụ tự động chạy", "mode delayed": "Đặt dịch vụ tự động chạy trễ",
	"mode manual": "Đặt dịch vụ chạy thủ công", "mode disabled": "Vô hiệu hóa dịch vụ",
}

func note(kind, to, category string) string {
	b := ""
	switch kind + " " + to {
	case "startup on":
		b = "Chương trình này sẽ tự chạy mỗi lần bạn đăng nhập."
	case "startup off":
		b = "Chương trình vẫn còn trên máy và vẫn mở được như thường."
	case "task on":
		b = "Tác vụ sẽ chạy theo lịch của nó."
	case "task off":
		b = "Tác vụ vẫn còn trên máy nhưng không tự chạy nữa."
	case "run stopped":
		b = "Dịch vụ có thể tự chạy lại ở lần khởi động sau, tùy kiểu khởi động."
	case "mode disabled":
		b = "Không chương trình nào chạy được dịch vụ này nữa. Nếu nó đang chạy thì vẫn chạy tới khi bạn dừng nó hoặc khởi động lại máy."
	}
	if to != "on" && to != "running" && category == engine.CatSecurity {
		b = "CẢNH BÁO: phần này bảo vệ máy hoặc điều khiển phần cứng. Máy có thể mất lớp bảo vệ hoặc thiết bị ngừng hoạt động.\n\n" + b
	}
	if (to == "on" || to == "running") && category == engine.CatUnknown {
		b = "CẢNH BÁO: S-ware không xác nhận được ai làm ra chương trình này.\n\n" + b
	}
	return strings.TrimSpace(b+"\n\nWindows có thể hỏi thêm quyền quản trị.") + " Bạn hoàn tác được trong tab Đã thay đổi."
}

func ask(title string, t target, others []string) string {
	b := title + "?\n\n" + clip(engine.Clean(t.name)) + "\n"
	if t.path != "" && t.path != t.name {
		b += clip(engine.Clean(t.path)) + "\n"
	}
	if len(others) > 0 {
		b += "\nCác dịch vụ sau cần tới nó nên cũng sẽ dừng:\n"
		const most = 12
		for i, name := range others {
			if i == most {
				b += "và " + strconv.Itoa(len(others)-most) + " dịch vụ khác\n"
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
	reply(w, map[string]int{"id": id})
}

// changes trả về nhật ký, mới nhất trước.
func (s *Server) changes(w http.ResponseWriter, _ *http.Request) { reply(w, s.history.list()) }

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
	back := make([]model.Change, 0, len(e.Changes))
	text := "Hoàn tác: " + e.Title + "?\n\n"
	for i := len(e.Changes) - 1; i >= 0; i-- {
		c := e.Changes[i]
		back = append(back, model.Change{Kind: c.Kind, ID: c.ID, From: c.To, To: c.From})
		// Nhật ký nằm trong thư mục của người dùng nên chương trình khác sửa được. Nêu đúng mục sẽ bị
		// đổi, không dựa vào tên đã lưu.
		text += clip(engine.Clean(c.ID)) + ": " + describe(c.Kind, c.From) + "\n"
	}
	http.NewResponseController(w).SetReadDeadline(time.Time{})
	switch ok, busy := s.confirm("Hoàn tác", text+"\nWindows có thể hỏi thêm quyền quản trị."); {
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
	for _, c := range list {
		if c.To == "running" || c.To == "on" {
			continue
		}
		_, t, err := s.find(c.Kind, engine.Clean(c.ID))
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
	switch kind {
	case "startup":
		return "trả lại trạng thái khởi động trước đó"
	case "mode":
		return "kiểu khởi động " + map[string]string{"auto": "Tự động", "delayed": "Tự động (trễ)", "manual": "Thủ công", "disabled": "Vô hiệu hóa"}[state]
	}
	return map[string]string{"on": "bật", "off": "tắt", "running": "chạy lại", "stopped": "dừng"}[state]
}
