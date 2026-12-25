package engine

import (
	"math"
	"testing"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

var t0 = time.Date(2026, 12, 25, 8, 0, 0, 0, time.UTC)

// sample dựng một lần chụp của máy 4 nhân sau n giây, trong đó máy bận busy giây CPU.
func sample(n int, busy time.Duration, procs ...model.Proc) *model.Sample {
	total := time.Duration(n) * 4 * time.Second
	return &model.Sample{At: t0.Add(time.Duration(n) * time.Second), CPUTotal: total, CPUIdle: total - busy, Procs: procs}
}

func proc(pid uint32, start uint64, cpu time.Duration) model.Proc {
	return model.Proc{ID: model.ID{PID: pid, Start: start}, Name: "a.exe", CPUTime: cpu}
}

func near(a, b float64) bool { return math.Abs(a-b) < 0.11 }

func TestFirstSampleIsNotReady(t *testing.T) {
	st := New().Feed(sample(100, 50*time.Second, proc(8, 1, 40*time.Second)))
	if st.Ready || st.CPU != 0 || st.Rows[0].CPU != 0 {
		t.Fatalf("một lần chụp chưa đủ để tính CPU: %+v", st)
	}
}

func TestCPUIsShareOfWholeMachine(t *testing.T) {
	e := New()
	e.Feed(sample(100, 0, proc(8, 1, 0)))
	// 2 giây trên 4 nhân là 8 giây CPU, tiến trình dùng 2 giây tức 25%.
	st := e.Feed(sample(102, 4*time.Second, proc(8, 1, 2*time.Second)))
	if !st.Ready || !near(st.Rows[0].CPU, 25) || !near(st.CPU, 50) {
		t.Fatalf("muốn 25%% và 50%%, được %v và %v", st.Rows[0].CPU, st.CPU)
	}
}

func TestCPUIsSmoothed(t *testing.T) {
	e := New()
	e.Feed(sample(100, 0, proc(8, 1, 0)))
	e.Feed(sample(102, 0, proc(8, 1, 0)))
	st := e.Feed(sample(104, 0, proc(8, 1, 8*time.Second))) // vọt lên 100% trong 2 giây
	if c := st.Rows[0].CPU; c < 20 || c > 50 {
		t.Fatalf("một nhịp vọt phải được làm mượt, được %v", c)
	}
	for n := 106; n < 140; n += 2 {
		st = e.Feed(sample(n, 0, proc(8, 1, time.Duration(n-102)*4*time.Second)))
	}
	if !near(st.Rows[0].CPU, 100) {
		t.Fatalf("chạy hết công suất lâu phải tới 100%%, được %v", st.Rows[0].CPU)
	}
}

func TestReusedPIDStartsOver(t *testing.T) {
	e := New()
	e.Feed(sample(100, 0, proc(8, 1, time.Hour)))
	st := e.Feed(sample(102, 0, proc(8, 2, 0)))
	if len(st.Rows) != 1 || st.Rows[0].CPU != 0 {
		t.Fatalf("PID cấp lại không được thừa hưởng số liệu cũ: %+v", st.Rows)
	}
	if len(e.procs) != 1 {
		t.Fatalf("phải quên tiến trình đã đóng, còn giữ %d", len(e.procs))
	}
}

func TestCountersGoingBackwards(t *testing.T) {
	e := New()
	e.Feed(sample(100, 0, proc(8, 1, 5*time.Second)))
	st := e.Feed(sample(102, -time.Second, proc(8, 1, 4*time.Second)))
	if st.Rows[0].CPU != 0 || st.CPU != 0 {
		t.Fatalf("bộ đếm lùi không được ra số âm: %+v", st)
	}
	// Hai lần chụp trùng thời điểm không được chia cho 0.
	st = e.Feed(sample(102, 0, proc(8, 1, 9*time.Second)))
	if math.IsNaN(st.Rows[0].CPU) || math.IsNaN(st.CPU) {
		t.Fatalf("CPU không hợp lệ: %+v", st)
	}
}

func TestParentMustBeOlder(t *testing.T) {
	child := proc(20, 50, 0)
	child.ParentPID = 8
	st := New().Feed(sample(100, 0, proc(8, 10, 0), child))
	if st.Rows[1].Parent != "8-10" {
		t.Fatalf("không nhận ra tiến trình cha: %q", st.Rows[1].Parent)
	}
	st = New().Feed(sample(100, 0, proc(8, 99, 0), child))
	if st.Rows[1].Parent != "" {
		t.Fatalf("PID 8 sinh sau con nên không thể là cha, được %q", st.Rows[1].Parent)
	}
}

func TestNameCannotReverseText(t *testing.T) {
	p := proc(8, 1, 0)
	p.Name = "anh\u202egpj.exe"
	p.Path = "C:\\a\nb.exe"
	st := New().Feed(sample(100, 0, p))
	if st.Rows[0].Name != "anh\ufffdgpj.exe" || st.Rows[0].Path != "C:\\a\ufffdb.exe" {
		t.Fatalf("còn ký tự đánh lừa: %q %q", st.Rows[0].Name, st.Rows[0].Path)
	}
}

func TestIDRoundTrip(t *testing.T) {
	in := model.ID{PID: 4242, Start: 134112345678901234}
	var out model.ID
	b, _ := in.MarshalText()
	if err := out.UnmarshalText(b); err != nil || out != in {
		t.Fatalf("%v khác %v (%v)", out, in, err)
	}
	for _, bad := range []string{"", "12", "-1-2", "12-", "a-b", "99999999999-1", "1-2-3"} {
		if out.UnmarshalText([]byte(bad)) == nil {
			t.Errorf("phải từ chối %q", bad)
		}
	}
}
