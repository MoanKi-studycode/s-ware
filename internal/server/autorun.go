package server

import (
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"os"
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/engine"
	"github.com/MoanKi-studycode/s-ware/internal/lang"
	"github.com/MoanKi-studycode/s-ware/internal/model"
)

const (
	autorunSettle = 4 * time.Second // bộ cài thường ghi vài mục liền nhau
	autorunGap    = 30 * time.Second
	autorunSweep  = 30 * time.Minute // Windows không báo khi một dịch vụ có sẵn chuyển sang tự động
	autorunForget = 30 * 24 * time.Hour
	autorunNews   = 50
	autorunMine   = time.Minute
)

var autorunKinds = []string{"startup", "service", "task"}

// newcomer là một mục vừa tự thêm mình vào chỗ tự chạy.
type newcomer struct {
	engine.Autorun
	At int64 `json:"at"`
}

// autoruns nhớ những gì đã biết là tự chạy, để nhận ra thứ mới, kể cả thứ được thêm vào lúc S-ware đang tắt.
type autoruns struct {
	file string

	mu    sync.Mutex
	Known map[string]engine.Seen `json:"known"`
	Ready map[string]bool        `json:"ready"` // loại đã đọc lần đầu; lần đầu thì ghi nhớ chứ không báo
	News  []newcomer             `json:"news"`
	mine  map[string]time.Time   // mục người dùng vừa bật bằng chính S-ware
}

func openAutoruns(file string) *autoruns {
	a := &autoruns{file: file}
	if b, err := os.ReadFile(file); file != "" && err == nil && json.Unmarshal(b, a) != nil {
		a = &autoruns{file: file} // hỏng thì học lại từ đầu, tối đa là lỡ một lần báo
	}
	if a.Known == nil {
		a.Known = map[string]engine.Seen{}
	}
	if a.Ready == nil {
		a.Ready = map[string]bool{}
	}
	a.mine = map[string]time.Time{}
	return a
}

// save ghi xuống đĩa. Gọi khi đang giữ a.mu.
func (a *autoruns) save() {
	if a.file == "" {
		return
	}
	if b, err := json.Marshal(a); err == nil {
		writeFile(a.file, b) // không ghi được thì lần mở sau báo lại, không hại gì
	}
}

// learn cập nhật những gì đã biết về một loại và trả về phần mới.
func (a *autoruns) learn(kind string, now []engine.Autorun, at time.Time) []engine.Autorun {
	a.mu.Lock()
	defer a.mu.Unlock()
	var fresh []engine.Autorun
	if a.Ready[kind] {
		for _, x := range engine.Fresh(now, a.Known, at) {
			if at.Sub(a.mine[x.Key()]) > autorunMine {
				fresh = append(fresh, x)
			}
		}
	}
	changed := !a.Ready[kind] || len(fresh) > 0
	a.Ready[kind] = true
	here := map[string]bool{}
	for _, x := range now {
		key := x.Key()
		here[key] = true
		if v := (engine.Seen{Mark: x.Mark, Signer: x.Signer}); a.Known[key] != v {
			a.Known[key], changed = v, true
		}
	}
	for key, v := range a.Known {
		switch {
		case !strings.HasPrefix(key, kind+"|") || here[key]:
		case v.Gone == 0:
			v.Gone = at.UnixMilli()
			a.Known[key], changed = v, true
		case at.UnixMilli()-v.Gone > autorunForget.Milliseconds():
			delete(a.Known, key)
			changed = true
		}
	}
	// Mục đã bị tắt hoặc gỡ thì không còn là tin nữa.
	n := len(a.News)
	a.News = slices.DeleteFunc(a.News, func(x newcomer) bool { return x.Kind == kind && !here[x.Key()] })
	changed = changed || n != len(a.News)
	for _, x := range fresh {
		a.News = slices.DeleteFunc(a.News, func(old newcomer) bool { return old.Key() == x.Key() })
		a.News = append(a.News, newcomer{x, at.UnixMilli()})
	}
	a.News = a.News[max(0, len(a.News)-autorunNews):]
	if changed {
		a.save()
	}
	return fresh
}

// autorunOf đổi loại thay đổi thành loại mục tự chạy.
var autorunOf = map[string]string{"startup": "startup", "task": "task", "mode": "service"}

// own đánh dấu những mục do chính người dùng bật qua S-ware, để không báo lại cho họ việc họ vừa làm.
func (a *autoruns) own(list []model.Change, at time.Time) {
	a.mu.Lock()
	defer a.mu.Unlock()
	for _, c := range list {
		if kind := autorunOf[c.Kind]; kind != "" {
			a.mine[kind+"|"+c.ID] = at
		}
	}
}

// handled bỏ khỏi danh sách tin những mục người dùng vừa tự xử lý, không đợi tới lần đọc lại.
func (a *autoruns) handled(list []model.Change) {
	a.mu.Lock()
	defer a.mu.Unlock()
	n := len(a.News)
	a.News = slices.DeleteFunc(a.News, func(x newcomer) bool {
		return slices.ContainsFunc(list, func(c model.Change) bool { return autorunOf[c.Kind] == x.Kind && c.ID == x.ID })
	})
	if n != len(a.News) {
		a.save()
	}
}

func (a *autoruns) news() []newcomer {
	a.mu.Lock()
	defer a.mu.Unlock()
	out := slices.Clone(a.News)
	slices.Reverse(out)
	return out
}

func (a *autoruns) dismiss() {
	a.mu.Lock()
	defer a.mu.Unlock()
	if len(a.News) > 0 {
		a.News = nil
		a.save()
	}
}

// autorunsOf đọc các mục tự chạy của một loại. pending nghĩa là còn file chưa kiểm tra xong chữ ký.
func (s *Server) autorunsOf(kind string) (out []engine.Autorun, pending bool, err error) {
	add := func(a engine.Autorun, on bool) {
		if on {
			pending = pending || a.Category == engine.CatPending
			out = append(out, a)
		}
	}
	switch kind {
	case "startup":
		var list []model.Startup
		list, err = s.opt.Source.Startup()
		for i := range list {
			engine.Startup(&list[i])
			add(engine.StartupAutorun(&list[i]))
		}
	case "service":
		var list []model.Service
		list, err = s.opt.Source.Services()
		for i := range list {
			engine.Service(&list[i])
			add(engine.ServiceAutorun(&list[i]))
		}
	case "task":
		var list []model.Task
		list, err = s.opt.Source.Tasks()
		for i := range list {
			engine.Task(&list[i])
			add(engine.TaskAutorun(&list[i]))
		}
	}
	return out, pending, err
}

// watchAutoruns đọc lại đúng loại vừa bị đổi. Windows tự báo khi có thay đổi nên bình thường không tốn gì.
func (s *Server) watchAutoruns(ctx context.Context) {
	due, tries := map[string]time.Time{}, map[string]int{}
	for i, kind := range autorunKinds { // để máy yên sau khi đăng nhập rồi mới đọc
		due[kind] = s.now().Add(20*time.Second + time.Duration(i)*5*time.Second)
	}
	last := map[string]time.Time{}
	for {
		next := s.now().Add(time.Hour)
		for _, at := range due {
			if at.Before(next) {
				next = at
			}
		}
		timer := time.NewTimer(time.Until(next))
		select {
		case <-ctx.Done():
			timer.Stop()
			return
		case kind := <-s.opt.Source.Autoruns():
			timer.Stop()
			at := s.now().Add(autorunSettle)
			if soonest := last[kind].Add(autorunGap); at.Before(soonest) {
				at = soonest
			}
			if at.Before(due[kind]) {
				due[kind] = at
			}
			continue
		case <-timer.C:
		}
		for _, kind := range autorunKinds {
			now := s.now()
			if now.Before(due[kind]) {
				continue
			}
			last[kind], due[kind] = now, now.Add(autorunSweep)
			list, pending, err := s.autorunsOf(kind)
			if err != nil {
				continue
			}
			if tries[kind]++; pending && tries[kind] < 30 {
				due[kind] = now.Add(3 * time.Second)
				continue
			}
			tries[kind] = 0
			s.tellNew(s.autoruns.learn(kind, list, now))
		}
	}
}

// tellNew hiện thông báo cạnh đồng hồ. Tên do chương trình tự đặt nên phải làm sạch và cắt ngắn.
func (s *Server) tellNew(list []engine.Autorun) {
	if len(list) == 0 || s.opt.Tell == nil || s.prefs.get("tell.new") == "off" {
		return
	}
	words := lang.Now()
	x := list[0]
	name := engine.Clean(x.Name)
	if r := []rune(name); len(r) > 60 {
		name = string(r[:60]) + "..."
	}
	text := fmt.Sprintf(words.NewKinds[x.Kind], name)
	if len(list) > 1 {
		text = fmt.Sprintf(words.NewMany, name, len(list)-1)
	}
	if slices.ContainsFunc(list, func(a engine.Autorun) bool { return a.Category == engine.CatUnknown }) {
		text += "\n" + words.NewUnknown
	}
	s.opt.Tell(words.NewTitle, text, "check")
}

// seenNews xóa danh sách mục mới sau khi người dùng đã xem. Không đổi gì trên máy nên không cần hỏi.
func (s *Server) seenNews(w http.ResponseWriter, _ *http.Request) {
	s.autoruns.dismiss()
	w.WriteHeader(http.StatusNoContent)
}
