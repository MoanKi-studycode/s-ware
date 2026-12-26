package server

import (
	"encoding/json"
	"os"
	"slices"
	"sync"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

const (
	slowKeep = 7 * 24 * time.Hour
	slowMost = 300
)

// slowLog là nhật ký máy nặng trong 7 ngày. Chỉ ghi đĩa khi một đợt bắt đầu, kết thúc, hoặc đã kéo dài thêm 5 phút.
type slowLog struct {
	file string
	in   chan model.Episode

	mu  sync.Mutex
	all []model.Episode
}

func openSlow(file string) *slowLog {
	l := &slowLog{file: file, in: make(chan model.Episode, 16)}
	if b, err := os.ReadFile(file); file != "" && err == nil && json.Unmarshal(b, &l.all) != nil {
		l.all = nil
	}
	for i := range l.all {
		l.all[i].Live = false // lần trước S-ware đóng giữa chừng
	}
	return l
}

// note không bao giờ chờ, vì được gọi từ vòng lấy mẫu.
func (l *slowLog) note(list []model.Episode) {
	for _, e := range list {
		select {
		case l.in <- e:
		default:
		}
	}
}

func (l *slowLog) add(e model.Episode, now time.Time) {
	l.mu.Lock()
	defer l.mu.Unlock()
	if i := slices.IndexFunc(l.all, func(x model.Episode) bool { return x.Kind == e.Kind && x.Start == e.Start }); i >= 0 {
		l.all[i] = e
	} else {
		l.all = append(l.all, e)
	}
	l.all = slices.DeleteFunc(l.all, func(x model.Episode) bool { return now.UnixMilli()-x.End > slowKeep.Milliseconds() })
	l.all = l.all[max(0, len(l.all)-slowMost):]
	if l.file == "" {
		return
	}
	if b, err := json.Marshal(l.all); err == nil {
		writeFile(l.file, b)
	}
}

// list trả về các đợt trong 7 ngày, mới nhất trước.
func (l *slowLog) list(now time.Time) []model.Episode {
	l.mu.Lock()
	defer l.mu.Unlock()
	out := []model.Episode{}
	for i := len(l.all) - 1; i >= 0; i-- {
		if e := l.all[i]; now.UnixMilli()-e.End <= slowKeep.Milliseconds() {
			e.Top = slices.Clone(e.Top)
			out = append(out, e)
		}
	}
	return out
}
