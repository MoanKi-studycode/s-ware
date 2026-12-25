package engine

import (
	"fmt"
	"slices"
	"strings"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

const (
	busyCPU   = 15.0            // phần trăm của cả máy
	busyGPU   = 50.0            // phần trăm của card đồ họa
	busyFor   = 5 * time.Minute // tổng thời gian bận trước khi coi là kéo dài
	dodgeFor  = 20 * time.Second
	relayRate = 20 << 10         // byte mỗi giây
	relayFor  = 10 * time.Minute // lâu hơn hẳn một lần tải bản cập nhật thông thường
	dodges    = 2                // một lần có thể chỉ là trùng hợp với lúc công việc vừa xong
)

// watchers là các công cụ mà trình đào coin hay né.
var watchers = names("taskmgr.exe procexp.exe procexp64.exe procexp64a.exe processhacker.exe systeminformer.exe perfmon.exe resmon.exe")

// habit nhớ cách một chương trình phản ứng khi người dùng mở Task Manager. Nhớ theo đường dẫn, vì có
// loại tắt hẳn rồi tự chạy lại.
type habit struct {
	cpu, gpu float64 // mức tải ngay trước khi mở
	until    time.Time
	waiting  bool
	drops    int
}

type load struct{ cpu, gpu float64 }

func (l load) heavy() bool { return l.cpu >= busyCPU || l.gpu >= busyGPU }

// before chụp lại mức tải đúng lúc công cụ theo dõi vừa mở, dùng số liệu của nhịp trước.
func (e *Engine) before(s *model.Sample) {
	open := slices.ContainsFunc(s.Procs, func(p model.Proc) bool { return watchers[strings.ToLower(p.Name)] })
	was := e.watching
	e.watching = open
	if !open || was {
		return
	}
	loads := map[string]load{}
	for _, t := range e.procs {
		if t.path == "" || t.exempt || t.seen != e.turn-1 {
			continue
		}
		l := loads[t.path]
		loads[t.path] = load{l.cpu + t.cpu, l.gpu + t.gpu}
	}
	for path, l := range loads {
		h := e.habits[path]
		if !l.heavy() {
			continue
		}
		if h == nil {
			h = &habit{}
			e.habits[path] = h
		}
		h.cpu, h.gpu, h.until, h.waiting = l.cpu, l.gpu, s.At.Add(dodgeFor), true
	}
}

// after xem tải có tụt sau khi mở không. now là tải tức thời theo đường dẫn, không lấy trung bình.
func (e *Engine) after(at time.Time, now map[string]load) {
	for path, h := range e.habits {
		if !h.waiting {
			continue
		}
		l := now[path]
		const left = 0.25
		dropped := (h.cpu < busyCPU || l.cpu < h.cpu*left) && (h.gpu < busyGPU || l.gpu < h.gpu*left)
		switch {
		case dropped:
			h.drops, h.waiting = h.drops+1, false
		case at.After(h.until):
			delete(e.habits, path) // vẫn chạy như thường, không né
		}
	}
}

// worn cộng dồn thời gian bận. Nghỉ thì trừ dần thay vì về 0 ngay, để loại chạy ngắt quãng không thoát.
func worn(sum time.Duration, active bool, dt, most time.Duration) time.Duration {
	dt = min(dt, 10*time.Second) // máy vừa ngủ dậy thì khoảng này không có nghĩa
	if active {
		return min(sum+dt, most)
	}
	return max(sum-2*dt, 0)
}

// shown cho biết người dùng có đang thấy chương trình này không: chính nó hoặc chương trình đã mở nó có
// cửa sổ. Trò chơi, trình dựng phim và lệnh chạy trong cửa sổ dòng lệnh đều thuộc trường hợp này.
func shown(p *model.Proc, find func(uint32) *model.Proc) bool {
	for range 8 {
		if p.Window != "" {
			return true
		}
		up := find(p.ParentPID)
		if up == nil || up.ID == p.ID || up.ID.Start > p.ID.Start {
			return false
		}
		switch strings.ToLower(up.Name) {
		case "explorer.exe", "services.exe", "svchost.exe":
			return false
		}
		p = up
	}
	return false
}

// risk chấm điểm một tiến trình. Dùng lại kết quả cũ nếu không có gì đổi, để máy chủ không gửi lại dòng đó.
func (e *Engine) risk(p *model.Proc, t *track) *model.Risk {
	signs := fileSigns(rawPath(p), p.File)
	loose := p.File != nil && (p.File.Sig.State == model.SigNone || p.File.Sig.State == model.SigUntrusted || p.File.Sig.State == model.SigBroken)
	if loose && !t.exempt && t.busy >= busyFor {
		signs = append(signs, sign("busy", fmt.Sprintf("%d", int(busyFor/time.Minute))))
	}
	if loose && !t.exempt && t.relay >= relayFor {
		signs = append(signs, sign("relay", fmt.Sprintf("%d", int(relayFor/time.Minute))))
	}
	if h := e.habits[t.path]; h != nil && h.drops >= dodges && !t.exempt && t.path != "" {
		signs = append(signs, sign("dodge", fmt.Sprintf("%d", h.drops)))
	}
	key := "file|" + fileKey(p.Path, p.File)
	if p.Swapped {
		signs = append(signs, sign("swapped", rawPath(p)))
	}
	if m := planted(p); m != nil {
		signs = append(signs, sign("sideload", m.Path))
		key += "|" + fileKey(m.Path, m.File) // tin ứng dụng không có nghĩa là tin mọi DLL được đặt cạnh nó sau này
	}
	r := Judge(key, signs, e.Trusted)
	if old := t.risk; old != nil && r != nil && old.Key == r.Key && old.Trusted == r.Trusted && slices.Equal(old.Signs, r.Signs) {
		return old
	}
	return r
}

// planted tìm DLL không có chữ ký được tin mà một chương trình có chữ ký đã nạp từ chính thư mục của nó.
func planted(p *model.Proc) *model.Module {
	if p.File == nil || p.File.Sig.State != model.SigValid {
		return nil
	}
	for i := range p.Side {
		if f := p.Side[i].File; f != nil {
			switch f.Sig.State {
			case model.SigNone, model.SigUntrusted, model.SigBroken:
				return &p.Side[i]
			}
		}
	}
	return nil
}

func rawPath(p *model.Proc) string {
	if p.Path == "" {
		return p.Name
	}
	return p.Path
}
