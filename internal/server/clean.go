package server

import (
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"slices"
	"strings"
	"sync/atomic"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/engine"
	"github.com/MoanKi-studycode/s-ware/internal/lang"
	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// follow chạy một việc lâu và gửi tiến độ về trang, mỗi dòng một gói JSON. Người dùng đóng trang hoặc bấm Ngừng thì việc cũng
// dừng, vì ctx đi theo kết nối.
func (s *Server) follow(w http.ResponseWriter, r *http.Request, do func(context.Context, func(int)) (any, error)) {
	if !s.sweeping.TryLock() {
		fail(w, http.StatusConflict, "sweeping")
		return
	}
	defer s.sweeping.Unlock()
	rc := http.NewResponseController(w)
	rc.SetReadDeadline(time.Time{})
	w.Header().Set("Content-Type", "application/x-ndjson")
	type result struct {
		Seen  int64  `json:"seen"`
		Done  any    `json:"done,omitempty"`
		Error string `json:"error,omitempty"`
	}
	var seen atomic.Int64
	done := make(chan result, 1)
	go func() {
		out, err := do(r.Context(), func(n int) { seen.Store(int64(n)) })
		res := result{Seen: seen.Load(), Done: out}
		if err != nil {
			_, res.Error = codeOf(err)
			res.Done = nil
		}
		done <- res
	}()
	tick := time.NewTicker(300 * time.Millisecond)
	defer tick.Stop()
	out := json.NewEncoder(w)
	for {
		select {
		case res := <-done: // luôn chờ việc kết thúc thật, để hai lần quét không chạy chồng lên nhau
			out.Encode(res)
			return
		case <-tick.C:
			out.Encode(result{Seen: seen.Load()})
			rc.Flush()
		}
	}
}

// junk đo các loại file thừa.
func (s *Server) junk(w http.ResponseWriter, r *http.Request) {
	s.follow(w, r, func(ctx context.Context, seen func(int)) (any, error) {
		list, err := s.opt.Source.Junk(ctx, seen)
		if err != nil {
			return nil, err
		}
		s.mu.Lock()
		s.found = list
		s.mu.Unlock()
		return append([]model.Junk{}, list...), nil
	})
}

// clean xóa hẳn các loại file thừa đã chọn.
func (s *Server) clean(w http.ResponseWriter, r *http.Request) {
	var req struct {
		Kinds []string `json:"kinds"`
	}
	if !decode(w, r, &req) {
		return
	}
	s.mu.Lock()
	found := s.found
	s.mu.Unlock()
	words := lang.Now()
	var kinds, lines []string
	total := uint64(0)
	for _, x := range found { // chỉ nhận loại đã đo và đã hiện cho người dùng xem
		if slices.Contains(req.Kinds, x.Kind) && x.Bytes > 0 {
			kinds, total = append(kinds, x.Kind), total+x.Bytes
			lines = append(lines, "- "+words.Junk[x.Kind]+": "+size(x.Bytes))
		}
	}
	if len(kinds) == 0 {
		fail(w, http.StatusBadRequest, "request")
		return
	}
	if !s.sweeping.TryLock() {
		fail(w, http.StatusConflict, "sweeping")
		return
	}
	defer s.sweeping.Unlock()
	http.NewResponseController(w).SetReadDeadline(time.Time{})
	switch ok, busy := s.confirm(words.Clean, fmt.Sprintf(words.CleanAsk, size(total))+"\n\n"+strings.Join(lines, "\n")+"\n\n"+words.CleanNote); {
	case busy:
		fail(w, http.StatusConflict, "busy")
		return
	case !ok:
		fail(w, http.StatusConflict, "cancelled")
		return
	}
	freed, err := s.opt.Source.Clean(r.Context(), kinds)
	if err != nil && freed == 0 {
		failWith(w, err)
		return
	}
	reply(w, map[string]uint64{"freed": freed})
}

func size(n uint64) string {
	units, v, i := []string{"B", "KB", "MB", "GB", "TB"}, float64(n), 0
	for v >= 1024 && i < len(units)-1 {
		v, i = v/1024, i+1
	}
	text := fmt.Sprintf("%.0f", v)
	if v < 10 && i > 0 {
		text = strings.Replace(fmt.Sprintf("%.1f", v), ".", lang.Now().Decimal, 1)
	}
	return text + " " + units[i]
}

// hunt tìm file chạy được ở những chỗ mã độc hay nấp, kể cả thứ chưa từng chạy nên các tab khác không thấy.
func (s *Server) hunt(w http.ResponseWriter, r *http.Request) {
	s.follow(w, r, func(ctx context.Context, seen func(int)) (any, error) {
		list, err := s.opt.Source.Hunt(ctx, seen)
		if err != nil {
			return nil, err
		}
		out, paths, labels, strays := []model.Stray{}, map[string]string{}, map[string]string{}, map[string]model.Stray{}
		for _, x := range list {
			engine.StrayRisk(&x, s.Trusted)
			if !worth(x.Risk) {
				continue
			}
			real := x
			x.File = tidyFile(x.File)
			tidy(&x.Path)
			if _, twice := strays[x.Path]; twice {
				delete(paths, x.Path) // hai đường dẫn khác nhau mà trông giống nhau: chỉ cho xem, không đoán
				strays[x.Path] = model.Stray{}
			} else {
				paths[x.Path], strays[x.Path] = real.Path, real
			}
			labels[x.Risk.Key] = clip(x.Path)
			out = append(out, x)
		}
		slices.SortStableFunc(out, func(a, b model.Stray) int { return b.Risk.Score - a.Risk.Score })
		s.remember("hunt", paths)
		s.mu.Lock()
		s.strays, s.labels["hunt"] = strays, labels
		s.mu.Unlock()
		return out, nil
	})
}

// trash đưa một file vừa tìm thấy vào Thùng rác, để người dùng còn lấy lại được nếu nhầm.
func (s *Server) trash(w http.ResponseWriter, r *http.Request) {
	var req struct {
		Path string `json:"path"`
	}
	if !decode(w, r, &req) {
		return
	}
	s.mu.Lock()
	x, ok := s.strays[req.Path]
	s.mu.Unlock()
	if !ok || x.Path == "" {
		failWith(w, model.ErrGone)
		return
	}
	words := lang.Now()
	http.NewResponseController(w).SetReadDeadline(time.Time{})
	switch ok, busy := s.confirm(words.Bin, fmt.Sprintf(words.BinAsk, clip(req.Path))); {
	case busy:
		fail(w, http.StatusConflict, "busy")
		return
	case !ok:
		fail(w, http.StatusConflict, "cancelled")
		return
	}
	if err := s.opt.Source.Trash(x); err != nil {
		failWith(w, err)
		return
	}
	s.mu.Lock()
	delete(s.strays, req.Path)
	s.mu.Unlock()
	w.WriteHeader(http.StatusNoContent)
}

// settings mở một trang của Windows. Giống reveal, không có gì bị thay đổi nên không hỏi.
func (s *Server) settings(w http.ResponseWriter, r *http.Request) {
	var req struct {
		Page string `json:"page"`
	}
	if !decode(w, r, &req) {
		return
	}
	if req.Page != "storage" && req.Page != "defender" {
		fail(w, http.StatusBadRequest, "request")
		return
	}
	if err := s.opt.Source.Settings(req.Page); err != nil {
		failWith(w, err)
		return
	}
	w.WriteHeader(http.StatusNoContent)
}
