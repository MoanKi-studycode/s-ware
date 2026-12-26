package server

import (
	"context"
	"encoding/json"
	"fmt"
	"os"
	"sync"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/engine"
	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// wearLog ghi mỗi ổ một dòng mỗi ngày, đủ để biết máy ghi bao nhiêu và ổ còn dùng được bao lâu.
type wearLog struct {
	file string

	mu  sync.Mutex
	all map[string][]engine.Reading // cũ trước
}

func openWear(file string) *wearLog {
	l := &wearLog{file: file, all: map[string][]engine.Reading{}}
	if b, err := os.ReadFile(file); file != "" && err == nil && (json.Unmarshal(b, &l.all) != nil || l.all == nil) {
		l.all = map[string][]engine.Reading{}
	}
	return l
}

// Số thứ tự của ổ đổi khi cắm thêm ổ, nên nhận ra ổ bằng tên và dung lượng.
func wearKey(p *model.Part) string { return fmt.Sprintf("%s|%d", p.Model, p.Size) }

const wearGap = 20 * time.Hour

func (l *wearLog) add(parts []model.Part, now time.Time) {
	l.mu.Lock()
	defer l.mu.Unlock()
	changed := false
	for i := range parts {
		p := &parts[i]
		if p.Kind != "disk" || p.Wear == nil || p.Written == 0 {
			continue
		}
		key := wearKey(p)
		past := l.all[key]
		if n := len(past); n > 0 && now.UnixMilli()-past[n-1].At < wearGap.Milliseconds() {
			continue
		}
		past = append(past, engine.Reading{At: now.UnixMilli(), Written: p.Written, Wear: *p.Wear})
		l.all[key], changed = past[max(0, len(past)-2*engine.WearDays):], true
	}
	if !changed || l.file == "" {
		return
	}
	if b, err := json.Marshal(l.all); err == nil {
		writeFile(l.file, b)
	}
}

func (l *wearLog) fill(parts []model.Part, now time.Time) {
	l.mu.Lock()
	defer l.mu.Unlock()
	for i := range parts {
		engine.Lifespan(&parts[i], l.all[wearKey(&parts[i])], now)
	}
}

// watchWear đọc số liệu ổ đĩa mỗi ngày một lần.
func (s *Server) watchWear(ctx context.Context) {
	wait := time.NewTimer(2 * time.Minute)
	defer wait.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-wait.C:
		}
		if h, err := s.opt.Source.Health(); err == nil {
			s.wear.add(h.Parts, s.now())
		}
		wait.Reset(wearGap + time.Hour)
	}
}
