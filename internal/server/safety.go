package server

import (
	"encoding/json"
	"errors"
	"fmt"
	"io/fs"
	"net/http"
	"os"
	"sync"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/engine"
	"github.com/MoanKi-studycode/s-ware/internal/lang"
	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// trust là danh sách mục người dùng đã bấm tin cậy.
type trust struct {
	file string // trống thì chỉ giữ trong RAM

	mu  sync.RWMutex
	all map[string]trusted
}

type trusted struct {
	Name string `json:"name"`
	At   int64  `json:"at"`
}

func openTrust(file string) (*trust, error) {
	t := &trust{file: file, all: map[string]trusted{}}
	if file == "" {
		return t, nil
	}
	b, err := os.ReadFile(file)
	if errors.Is(err, fs.ErrNotExist) {
		return t, nil
	} else if err != nil {
		return nil, err
	}
	if json.Unmarshal(b, &t.all) != nil || t.all == nil {
		t.all = map[string]trusted{} // mất danh sách này thì chỉ phải bấm tin cậy lại
	}
	return t, nil
}

func (t *trust) has(key string) bool {
	t.mu.RLock()
	defer t.mu.RUnlock()
	_, ok := t.all[key]
	return ok
}

func (t *trust) set(key, name string, on bool) error {
	t.mu.Lock()
	defer t.mu.Unlock()
	old, had := t.all[key]
	if on {
		t.all[key] = trusted{Name: name, At: time.Now().UnixMilli()}
	} else {
		delete(t.all, key)
	}
	if t.file == "" {
		return nil
	}
	b, err := json.MarshalIndent(t.all, "", " ")
	if err == nil {
		err = writeFile(t.file, b)
	}
	if err != nil { // giao diện không được nói khác với những gì còn lại sau khi mở lại
		if delete(t.all, key); had {
			t.all[key] = old
		}
	}
	return err
}

// Trusted cho engine biết người dùng đã tin cậy mục nào.
func (s *Server) Trusted(key string) bool { return s.trust.has(key) }

// worth cho biết có nên đưa một mục vào tab An toàn không. Mục đã tin cậy vẫn hiện, để còn bỏ tin cậy được.
func worth(r *model.Risk) bool {
	if r == nil {
		return false
	}
	total := 0
	for _, x := range r.Signs {
		total += x.Points
	}
	return total >= engine.Suspicious
}

// safety gom mọi dấu hiệu lạ trên máy vào một danh sách.
func (s *Server) safety(w http.ResponseWriter, _ *http.Request) {
	audit, err := s.opt.Source.Audit()
	if err != nil {
		failWith(w, err)
		return
	}
	out := struct {
		Items   []model.Finding `json:"items"`
		Blind   []string        `json:"blind"`
		Pending bool            `json:"pending"`
		Seen    map[string]int  `json:"seen"` // đã xét bao nhiêu thứ mỗi loại, để người dùng biết "chưa thấy gì" dựa trên đâu
	}{Items: []model.Finding{}, Blind: audit.Blind, Seen: map[string]int{}}
	if out.Blind == nil {
		out.Blind = []string{}
	}
	add := func(f model.Finding) { out.Items = append(out.Items, f) }

	seen := map[string]bool{}
	for _, r := range s.hub.rowsNow() {
		out.Pending = out.Pending || r.Sig == "" && r.Path != ""
		out.Seen["procs"]++
		if worth(r.Risk) && !seen[r.Risk.Key] {
			seen[r.Risk.Key] = true
			add(model.Finding{Kind: "proc", Name: r.Name, Where: r.ID.String(), Path: r.Path, Risk: r.Risk, System: r.System})
		}
	}
	for i := range audit.Findings {
		f := &audit.Findings[i]
		engine.FindingRisk(f, s.Trusted)
		out.Pending = out.Pending || f.File == nil && f.Path != ""
		if f.Risk != nil {
			add(*f)
		}
	}
	// Một danh sách đọc không được thì vẫn báo những gì đã tìm thấy, nhưng phải nói là còn thiếu.
	if list, err := s.opt.Source.Services(); err != nil {
		out.Blind = append(out.Blind, "services")
	} else {
		out.Seen["services"] = len(list)
		for i := range list {
			v := &list[i]
			if engine.ServiceRisk(v, s.Trusted); worth(v.Risk) {
				add(model.Finding{Kind: "svc", Name: serviceTarget(v).name, Where: v.Name, Value: v.Command, Path: v.Path, File: v.File, Risk: v.Risk})
			}
		}
	}
	if list, err := s.opt.Source.Startup(); err != nil {
		out.Blind = append(out.Blind, "startup")
	} else {
		out.Seen["startup"] = len(list)
		for i := range list {
			v := &list[i]
			if engine.StartupRisk(v, s.Trusted); worth(v.Risk) {
				add(model.Finding{Kind: "startup", Name: v.Name, Where: v.ID, Value: v.Command, Path: v.Path, File: v.File, Risk: v.Risk})
			}
		}
	}
	if list, err := s.opt.Source.Tasks(); err != nil {
		out.Blind = append(out.Blind, "tasklist")
	} else {
		out.Seen["tasks"] = len(list)
		for i := range list {
			v := &list[i]
			engine.Task(v)
			if engine.TaskRisk(v, s.Trusted); worth(v.Risk) {
				add(model.Finding{Kind: "tasks", Name: v.Path, Where: v.Path, Value: v.Command, Path: v.Program, File: v.File, Risk: v.Risk})
			}
		}
	}

	paths, labels := map[string]string{}, map[string]string{}
	for i := range out.Items {
		f := &out.Items[i]
		real := f.Path
		f.File = tidyFile(f.File)
		tidy(&f.Name, &f.Where, &f.Value, &f.Path)
		paths[f.Path], labels[f.Risk.Key] = real, clip(f.Name)+"\n"+clip(firstOf(f.Path, f.Value, f.Where))
	}
	s.remember("safety", paths)
	s.mu.Lock()
	s.labels["safety"] = labels
	s.mu.Unlock()
	reply(w, out)
}

func firstOf(list ...string) string {
	for _, v := range list {
		if v != "" {
			return v
		}
	}
	return ""
}

// setTrust bật hoặc bỏ tin cậy một mục đang có trong tab An toàn.
func (s *Server) setTrust(w http.ResponseWriter, r *http.Request) {
	var req struct {
		Key string `json:"key"`
		On  bool   `json:"on"`
	}
	if !decode(w, r, &req) {
		return
	}
	s.mu.Lock()
	label, ok := s.labels["safety"][req.Key]
	if !ok {
		label, ok = s.labels["hunt"][req.Key]
	}
	s.mu.Unlock()
	if !ok {
		failWith(w, model.ErrGone)
		return
	}
	if req.On { // bỏ tin cậy chỉ làm S-ware cảnh báo trở lại nên không cần hỏi
		http.NewResponseController(w).SetReadDeadline(time.Time{})
		switch ok, busy := s.confirm(lang.Now().Trust, fmt.Sprintf(lang.Now().TrustAsk, label)); {
		case busy:
			fail(w, http.StatusConflict, "busy")
			return
		case !ok:
			fail(w, http.StatusConflict, "cancelled")
			return
		}
	}
	if err := s.trust.set(req.Key, label, req.On); err != nil {
		fail(w, http.StatusInternalServerError, "history")
		return
	}
	w.WriteHeader(http.StatusNoContent)
}
