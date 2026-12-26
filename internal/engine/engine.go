// Package engine giữ lịch sử và tính số liệu. Nó không gọi hệ điều hành,
// nhờ vậy test được trên mọi máy.
package engine

import (
	"math"
	"strings"
	"time"
	"unicode"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// smooth là độ dài trung bình trượt. Đủ dài để danh sách không nhảy thứ tự liên tục,
// đủ ngắn để thấy ngay một chương trình vừa ngốn CPU.
const smooth = 5 * time.Second

// Giây từ 1601 (gốc thời gian của Windows) tới 1970 (gốc thời gian Unix).
const epochGap = 11644473600

type track struct {
	cpuTime time.Duration
	cpu     float64
	read    uint64
	written uint64
	rd, wr  float64
	sent    uint64  // tổng byte qua mạng ở lần chụp trước
	net     float64 // byte mỗi giây
	relay   time.Duration
	name    string
	path    string
	seen    uint64
	busy    time.Duration // thời gian bận đã cộng dồn
	gpu     float64
	exempt  bool // của Windows, hoặc người dùng đang thấy nó trên màn hình
	risk    *model.Risk
	family  family
	usage   usage
}

// Engine biến các lần chụp liên tiếp thành phần trăm CPU. Chỉ gọi từ một luồng.
type Engine struct {
	turn  uint64
	at    time.Time
	idle  time.Duration
	total time.Duration
	cpu   float64
	last  counters
	hist  []model.Point
	procs map[model.ID]*track
	index map[uint32]int // PID -> vị trí trong lần chụp đang xét

	habits   map[string]*habit
	watching bool // công cụ theo dõi như Task Manager đang mở

	// Trusted cho biết người dùng đã bấm tin cậy mục nào. Đặt trước lần Feed đầu tiên.
	Trusted func(key string) bool
	byPID   map[uint32]model.ID
	strains [3]strain
}

func New() *Engine {
	return &Engine{procs: map[model.ID]*track{}, byPID: map[uint32]model.ID{}, index: map[uint32]int{}, habits: map[string]*habit{}}
}

// Feed nhận một lần chụp và trả về trạng thái mới, không dùng chung vùng nhớ với s.
func (e *Engine) Feed(s *model.Sample) *model.State {
	first := e.turn == 0
	e.turn++

	// Chia cho tổng thời gian CPU của máy thay vì đồng hồ treo tường: máy ngủ rồi thức dậy
	// thì đồng hồ nhảy vài giờ còn thời gian CPU thì không.
	total := s.CPUTotal - e.total
	idle := s.CPUIdle - e.idle
	weight := 1 - math.Exp(-float64(s.At.Sub(e.at))/float64(smooth))
	if weight <= 0 || weight > 1 || e.turn == 2 {
		weight = 1 // lần đo đầu tiên không có gì để trung bình cùng
	}
	valid := !first && total > 0

	st := &model.State{Ready: valid || (!first && e.turn > 2), Rows: make([]model.Row, 0, len(s.Procs))}
	seconds := s.At.Sub(e.at).Seconds()
	if valid {
		e.cpu += weight * (percent(total-idle, total) - e.cpu)
	}
	st.CPU = round1(e.cpu)
	e.machine(s, st, valid, percent(total-idle, total), seconds)

	e.before(s)
	loads := map[string]load{}
	clear(e.byPID)
	clear(e.index)
	for i := range s.Procs {
		e.index[s.Procs[i].ID.PID] = i
		e.byPID[s.Procs[i].ID.PID] = s.Procs[i].ID
	}

	find := func(pid uint32) *model.Proc {
		if i, ok := e.index[pid]; ok {
			return &s.Procs[i]
		}
		return nil
	}

	for i := range s.Procs {
		p := &s.Procs[i]
		t := e.procs[p.ID]
		spent := p.CPUTime
		if t != nil {
			spent -= t.cpuTime
		}
		switch {
		case t == nil:
			t = &track{name: Clean(p.Name), path: Clean(p.Path), read: p.Read, written: p.Written, sent: p.Net}
			e.procs[p.ID] = t
			// Tiến trình sinh ra giữa hai lần chụp: toàn bộ CPU của nó thuộc khoảng này.
			if valid {
				t.cpu = percent(p.CPUTime, total)
			}
		case valid:
			t.cpu += weight * (percent(p.CPUTime-t.cpuTime, total) - t.cpu)
			t.rd += weight * (rate(p.Read, t.read, seconds) - t.rd)
			t.wr += weight * (rate(p.Written, t.written, seconds) - t.wr)
			t.net += weight * (rate(p.Net, t.sent, seconds) - t.net)
		}
		t.cpuTime, t.read, t.written, t.sent = p.CPUTime, p.Read, p.Written, p.Net
		t.seen, t.gpu = e.turn, p.GPU
		t.exempt = p.Locked || genuine(p.System, p.File) || shown(p, find)
		if valid {
			if t.path != "" {
				l := loads[t.path]
				loads[t.path] = load{l.cpu + percent(spent, total), l.gpu + p.GPU}
			}
			t.busy = worn(t.busy, load{t.cpu, t.gpu}.heavy(), s.At.Sub(e.at), 2*busyFor)
			t.relay = worn(t.relay, t.net >= relayRate, s.At.Sub(e.at), 2*relayFor)
		}
		t.risk = e.risk(p, t)
		if valid {
			t.usage.add(s.At.Sub(e.at), percent(spent, total), t.gpu, t.rd+t.wr, t.net)
		}
		st.Usage = append(st.Usage, t.usage.now())

		row := model.Row{
			ID: p.ID, Name: t.name, Path: t.path,
			System: p.System, Locked: p.Locked,
			// Bỏ dao động nhỏ để khỏi gửi lại cả bảng mỗi nhịp.
			CPU: round1(t.cpu), GPU: round1(p.GPU), Risk: t.risk, Mem: p.Mem &^ 0xffff, Working: p.Working &^ 0xffff, Commit: p.Commit &^ 0xffff,
			Read: uint64(t.rd) &^ 0x3ff, Write: uint64(t.wr) &^ 0x3ff, Net: uint64(t.net) &^ 0x3ff,
			CPUTime: int64(p.CPUTime / time.Second), Threads: p.Threads, Handles: p.Handles,
			Suspended: p.Suspended, Hung: p.Hung, User: Clean(p.User), Arch: p.Arch, Elevated: p.Elevated,
			Window: Clean(p.Window), Services: Clean(p.Services), Category: ofProc(p),
		}
		if f := p.File; f != nil {
			row.Sig, row.Signer, row.Microsoft = f.Sig.State, Clean(f.Sig.Signer), f.Sig.Microsoft
			if f.Sig.State == model.SigValid {
				row.Title = Clean(f.Title)
			}
		}
		if p.ID.Start > 0 {
			row.Started = int64(p.ID.Start/10_000) - epochGap*1000
		}
		// PID cha có thể đã được cấp cho chương trình khác. Cha thật luôn sinh trước con.
		if par, ok := e.byPID[p.ParentPID]; ok && par != p.ID && par.Start <= p.ID.Start {
			row.Parent = par.String()
		}
		st.Rows = append(st.Rows, row)
	}

	e.families(s, st.Rows)
	vmUsers(st.Rows)
	if valid {
		e.slow(s, st)
		e.after(s.At, loads)
	}
	for id, t := range e.procs {
		if t.seen != e.turn {
			delete(e.procs, id)
		}
	}
	e.at, e.idle, e.total = s.At, s.CPUIdle, s.CPUTotal
	return st
}

// percent chặn trong 0..100 vì hai bộ đếm của Windows không được đọc cùng một khoảnh khắc.
func percent(part, whole time.Duration) float64 {
	if part <= 0 || whole <= 0 {
		return 0
	}
	return min(100*float64(part)/float64(whole), 100)
}

func round1(v float64) float64 { return math.Round(v*10) / 10 }

// Clean thay ký tự điều khiển và ký tự đổi hướng chữ bằng dấu �. Kẻ xấu dùng chúng để
// "gpj.exe" hiện thành "exe.jpg".
func Clean(s string) string {
	return strings.Map(func(r rune) rune {
		if unicode.IsControl(r) || unicode.Is(unicode.Cf, r) || r == '\u2028' || r == '\u2029' {
			return unicode.ReplacementChar
		}
		return r
	}, s)
}

// counters là bộ đếm của lần chụp trước.
type counters struct {
	cores []model.CoreTime
	disks []model.Disk
	nets  []model.Net
}

const historySize = 90

func (e *Engine) machine(s *model.Sample, st *model.State, valid bool, cpu, seconds float64) {
	m := &st.Machine
	m.Hardware, m.Uptime, m.Procs = s.HW, int64(s.Uptime/time.Second), len(s.Procs)
	m.ThreadCount, m.Handles = s.Threads, s.Handles
	m.MemUsed, m.MemTotal, m.Cached = s.MemUsed, s.MemTotal, s.Cached
	m.Commit, m.CommitLimit, m.Paged, m.NonPaged = s.Commit, s.CommitLimit, s.Paged, s.NonPaged
	m.Disks, m.Nets = []model.DiskInfo{}, []model.NetInfo{}
	same := len(e.last.cores) == len(s.Cores) && len(e.last.disks) == len(s.Disks) && len(e.last.nets) == len(s.Nets)
	for i, d := range s.Disks {
		m.Disks = append(m.Disks, model.DiskInfo{Name: d.Name, Model: Clean(d.Model), Size: d.Size})
		same = same && e.last.disks[i].Name == d.Name
	}
	for i, n := range s.Nets {
		m.Nets = append(m.Nets, model.NetInfo{Name: Clean(n.Name), Model: Clean(n.Model), WiFi: n.WiFi, Speed: n.Speed})
		same = same && e.last.nets[i].Name == n.Name
	}

	if valid {
		p := model.Point{At: s.At.UnixMilli(), CPU: round1(cpu)}
		if s.MemTotal > 0 {
			p.Mem = round1(100 * float64(s.MemUsed) / float64(s.MemTotal))
		}
		if !same {
			e.hist = nil // vừa cắm hay rút thiết bị: đường cũ không còn thuộc về thiết bị ở cùng vị trí
		} else {
			for i, c := range s.Cores {
				total := c.Total - e.last.cores[i].Total
				p.Cores = append(p.Cores, round1(percent(total-(c.Idle-e.last.cores[i].Idle), total)))
			}
			for i, d := range s.Disks {
				o := e.last.disks[i]
				busy := 0.0
				if clock := d.Clock - o.Clock; clock > 0 {
					busy = round1(min(max(100-100*float64(d.Idle-o.Idle)/float64(clock), 0), 100))
				}
				p.Disks = append(p.Disks, [3]float64{busy, math.Round(rate(d.Read, o.Read, seconds)), math.Round(rate(d.Write, o.Write, seconds))})
			}
			for i, n := range s.Nets {
				o := e.last.nets[i]
				p.Nets = append(p.Nets, [2]float64{math.Round(rate(n.Recv, o.Recv, seconds)), math.Round(rate(n.Sent, o.Sent, seconds))})
			}
			// Bản sao mới mỗi lần, vì máy chủ đọc State cũ ở luồng khác.
			if len(e.hist) >= historySize {
				e.hist = e.hist[1:]
			}
			e.hist = append(e.hist[:len(e.hist):len(e.hist)], p)
		}
		st.Now = p
	}
	st.History = e.hist
	e.last = counters{append(e.last.cores[:0], s.Cores...), append(e.last.disks[:0], s.Disks...), append(e.last.nets[:0], s.Nets...)}
}

// rate là số byte mỗi giây giữa hai lần đọc bộ đếm.
func rate(now, before uint64, seconds float64) float64 {
	if now <= before || seconds <= 0 {
		return 0
	}
	return float64(now-before) / seconds
}
