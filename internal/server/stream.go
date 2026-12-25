package server

import (
	"encoding/json"
	"net/http"
	"sync"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// frame là một gói gửi cho giao diện. Gói đầy đủ có mọi dòng, gói thường chỉ có phần đã đổi.
type frame struct {
	Full    bool          `json:"full,omitempty"`
	Version string        `json:"v,omitempty"`
	Demo    bool          `json:"demo,omitempty"`
	Ready   bool          `json:"ready"`
	CPU     float64       `json:"cpu"`
	Machine model.Machine `json:"machine"`
	Now     model.Point   `json:"now"`
	History []model.Point `json:"hist,omitempty"` // chỉ có trong gói đầy đủ
	Rows    []model.Row   `json:"rows,omitempty"`
	Gone    []model.ID    `json:"gone,omitempty"`
}

// hub giữ trạng thái mới nhất và phần chênh so với lần trước. Người xem bị chậm một nhịp
// thì nhận gói đầy đủ thay vì bắt vòng lấy mẫu chờ.
type hub struct {
	mu    sync.Mutex
	seq   uint64
	state *model.State
	delta frame
	rows  map[model.ID]model.Row
	views map[chan struct{}]struct{}
	wake  chan struct{}
}

func (h *hub) init() {
	h.rows = map[model.ID]model.Row{}
	h.views = map[chan struct{}]struct{}{}
	h.wake = make(chan struct{}, 1)
}

func (h *hub) publish(st *model.State) {
	h.mu.Lock()
	defer h.mu.Unlock()
	d := frame{Ready: st.Ready, CPU: st.CPU, Machine: st.Machine, Now: st.Now}
	next := make(map[model.ID]model.Row, len(st.Rows))
	for _, r := range st.Rows {
		next[r.ID] = r
		if old, ok := h.rows[r.ID]; !ok || old != r {
			d.Rows = append(d.Rows, r)
		}
	}
	for id := range h.rows {
		if _, ok := next[id]; !ok {
			d.Gone = append(d.Gone, id)
		}
	}
	h.seq++
	h.state, h.rows, h.delta = st, next, d
	for v := range h.views {
		select {
		case v <- struct{}{}:
		default:
		}
	}
}

func (h *hub) find(id model.ID) (model.Row, bool) {
	h.mu.Lock()
	defer h.mu.Unlock()
	r, ok := h.rows[id]
	return r, ok
}

func (h *hub) rowsNow() []model.Row {
	h.mu.Lock()
	defer h.mu.Unlock()
	if h.state == nil {
		return nil
	}
	return h.state.Rows
}

func (h *hub) hasPath(path string) bool {
	h.mu.Lock()
	defer h.mu.Unlock()
	for _, r := range h.rows {
		if r.Path == path {
			return true
		}
	}
	return false
}

func (h *hub) watched() bool {
	h.mu.Lock()
	defer h.mu.Unlock()
	return len(h.views) > 0
}

func (h *hub) join() chan struct{} {
	v := make(chan struct{}, 1)
	h.mu.Lock()
	h.views[v] = struct{}{}
	h.mu.Unlock()
	select {
	case h.wake <- struct{}{}:
	default:
	}
	return v
}

func (h *hub) leave(v chan struct{}) {
	h.mu.Lock()
	delete(h.views, v)
	h.mu.Unlock()
}

// after trả về gói cần gửi cho người đã xem tới gói số seen.
func (h *hub) after(seen uint64) (frame, uint64, bool) {
	h.mu.Lock()
	defer h.mu.Unlock()
	switch {
	case h.state == nil || seen == h.seq:
		return frame{}, seen, false
	case seen != 0 && seen == h.seq-1:
		return h.delta, h.seq, true
	}
	st := h.state
	return frame{Full: true, Ready: st.Ready, CPU: st.CPU, Machine: st.Machine, Now: st.Now, History: st.History, Rows: st.Rows}, h.seq, true
}

func (s *Server) stream(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "text/event-stream")
	rc := http.NewResponseController(w)
	rc.SetReadDeadline(time.Time{}) // luồng này sống lâu hơn ReadTimeout của máy chủ
	view := s.hub.join()
	defer s.hub.leave(view)

	var seen uint64
	for {
		if f, seq, ok := s.hub.after(seen); ok {
			if f.Full {
				f.Version, f.Demo = Version, s.opt.Demo
			}
			body, err := json.Marshal(f)
			if err != nil {
				return
			}
			// Trình duyệt bị treo thì bỏ kết nối thay vì giữ mãi.
			rc.SetWriteDeadline(time.Now().Add(10 * time.Second))
			w.Write([]byte("data: "))
			w.Write(body)
			w.Write([]byte("\n\n"))
			if rc.Flush() != nil {
				return
			}
			seen = seq
		}
		select {
		case <-r.Context().Done():
			return
		case <-view:
		}
	}
}
