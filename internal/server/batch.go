package server

import (
	"errors"
	"fmt"
	"net/http"
	"slices"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/engine"
	"github.com/MoanKi-studycode/s-ware/internal/lang"
	"github.com/MoanKi-studycode/s-ware/internal/model"
)

const mostBatch = 60

// batch tắt nhiều mục trong tab Kiểm tra máy với một lần hỏi, và ghi thành một dòng nhật ký để hoàn tác được cả loạt. Trang chỉ
// nêu mục nào; tắt bằng cách nào do máy chủ quyết định.
func (s *Server) batch(w http.ResponseWriter, r *http.Request) {
	var req struct {
		Items []struct {
			Kind string `json:"kind"` // startup, svc
			ID   string `json:"id"`
		} `json:"items"`
	}
	if !decode(w, r, &req) {
		return
	}
	if len(req.Items) == 0 || len(req.Items) > mostBatch {
		fail(w, http.StatusBadRequest, "request")
		return
	}
	words := lang.Now()
	var names []string
	steps := map[string][]model.Change{}
	security := false
	lists := &catalog{s: s}
	for _, x := range req.Items {
		kinds := [][2]string{{"startup", "off"}}
		switch x.Kind {
		case "startup":
		case "svc":
			kinds = [][2]string{{"mode", "manual"}, {"run", "stopped"}}
		default:
			fail(w, http.StatusBadRequest, "request")
			return
		}
		id, t, err := lists.find(kinds[0][0], x.ID)
		switch {
		case errors.Is(err, model.ErrGone):
			continue // vừa được gỡ hoặc tắt ở chỗ khác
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
		touched := false
		for _, k := range kinds {
			plan, err := s.opt.Source.Plan(k[0], id, k[1])
			if errors.Is(err, model.ErrSame) || errors.Is(err, model.ErrGone) {
				continue
			}
			if err != nil {
				failWith(w, err)
				return
			}
			others, err := s.others(plan, id)
			if err != nil {
				failWith(w, err)
				return
			}
			for _, c := range plan {
				if !slices.ContainsFunc(steps[k[0]], func(o model.Change) bool { return o.ID == c.ID }) {
					steps[k[0]], touched = append(steps[k[0]], c), true
				}
			}
			for _, o := range others {
				names = append(names, fmt.Sprintf(words.AlsoStops, o))
			}
		}
		if touched {
			names = append(names, t.name)
			security = security || t.category == engine.CatSecurity
		}
	}
	// Dừng dịch vụ xếp cuối, vì chỉ bước này có thể bị dịch vụ từ chối và làm dở cả loạt.
	all := slices.Concat(steps["startup"], steps["mode"], steps["run"])
	if len(all) == 0 {
		failWith(w, model.ErrSame)
		return
	}
	title := words.Titles["batch off"]
	text := fmt.Sprintf(words.BatchAsk, len(names)) + "\n\n" + bullets(names, 18) + "\n"
	if security {
		text += words.Security + "\n\n"
	}
	http.NewResponseController(w).SetReadDeadline(time.Time{})
	s.perform(w, title, text+words.Admin+" "+words.CanUndo, entry{Title: title, Name: clip(engine.Clean(summary(names))), Changes: all})
}

func summary(names []string) string {
	const most = 3
	out := ""
	for i, n := range names[:min(len(names), most)] {
		if i > 0 {
			out += ", "
		}
		out += n
	}
	if len(names) > most {
		out += " " + fmt.Sprintf(lang.Now().MoreItems, len(names)-most)
	}
	return out
}
