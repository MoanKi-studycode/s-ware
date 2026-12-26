package engine

import (
	"testing"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// strained chạy phần nhật ký với mức CPU cho sẵn ở mỗi nhịp 5 giây và gom các đợt đã báo.
func strained(e *Engine, at time.Time, cpu []float64) (out []model.Episode) {
	for i, v := range cpu {
		e.cpu = v
		st := &model.State{Now: model.Point{CPU: v, Mem: 50}, Rows: []model.Row{
			{ID: model.ID{PID: 1, Start: 1}, Root: "1-1", Name: "game.exe", CPU: v * 0.8},
			{ID: model.ID{PID: 2, Start: 2}, Root: "1-1", Name: "phu.exe", CPU: v * 0.1},
			{ID: model.ID{PID: 3, Start: 3}, Root: "3-3", Name: "nhe.exe", CPU: 0.2},
		}}
		e.slow(&model.Sample{At: at.Add(time.Duration(i) * 5 * time.Second)}, st)
		out = append(out, st.Slow...)
	}
	return out
}

func repeat(v float64, n int) []float64 {
	out := make([]float64, n)
	for i := range out {
		out[i] = v
	}
	return out
}

func TestSlowEpisode(t *testing.T) {
	at := time.UnixMilli(1_800_000_000_000)
	got := strained(New(), at, append(append(repeat(95, 10), 99, 75, 60), repeat(20, 6)...))
	if len(got) != 2 || !got[0].Live || got[1].Live || got[0].Start != at.UnixMilli() || got[1].Start != at.UnixMilli() {
		t.Fatalf("phải có lúc bắt đầu và lúc kết thúc của cùng một đợt: %+v", got)
	}
	if last := got[1]; last.Peak != 99 || last.End != at.Add(55*time.Second).UnixMilli() {
		t.Errorf("đỉnh hoặc lúc kết thúc sai: %+v", last)
	}
	if top := got[1].Top; len(top) != 1 || top[0].Name != "game.exe" || top[0].Value < 80 {
		t.Errorf("phải gộp cả nhóm và bỏ thứ không đáng kể: %+v", top)
	}
}

func TestSlowIgnoresShortAndSleep(t *testing.T) {
	at := time.UnixMilli(1_800_000_000_000)
	if got := strained(New(), at, append(repeat(99, 4), repeat(10, 10)...)); len(got) != 0 {
		t.Errorf("mở một ứng dụng làm bận 20 giây là chuyện thường: %+v", got)
	}
	// Dao động quanh ngưỡng thì vẫn là một đợt.
	if got := strained(New(), at, []float64{90, 90, 60, 90, 90, 75, 90, 90, 90, 20, 20, 20, 20, 20}); len(got) != 2 {
		t.Errorf("một đợt bị tách thành nhiều đợt: %+v", got)
	}
	e := New()
	first := strained(e, at, repeat(95, 10))
	after := strained(e, at.Add(8*time.Hour), repeat(95, 3))
	if len(first) != 1 || len(after) != 1 || after[0].Live || after[0].End-after[0].Start > 60_000 {
		t.Errorf("máy ngủ 8 giờ không phải là nặng 8 giờ: %+v %+v", first, after)
	}
}

func TestSlowSavesLongEpisode(t *testing.T) {
	if got := strained(New(), time.UnixMilli(1_800_000_000_000), repeat(95, 12*11)); len(got) != 3 {
		t.Errorf("11 phút phải ghi lúc đầu và mỗi 5 phút, được %d lần", len(got))
	}
}

func TestFaces(t *testing.T) {
	rows := []model.Row{
		{ID: model.ID{PID: 1, Start: 1}, Root: "1-1", Name: "Docker Desktop.exe", Title: "Docker Desktop Launcher", Signer: "Docker Inc"},
		{ID: model.ID{PID: 2, Start: 2}, Root: "1-1", Name: "Docker Desktop.exe", Title: "Docker Desktop", Signer: "Docker Inc"},
		{ID: model.ID{PID: 3, Start: 3}, Root: "1-1", Name: "la.exe", Window: "Ngân hàng"},
		{ID: model.ID{PID: 4, Start: 4}, Root: "4-4", Name: "svc.exe", Title: "Service", Signer: "A"},
		{ID: model.ID{PID: 5, Start: 5}, Root: "4-4", Name: "app.exe", Title: "App", Signer: "A", Window: "App"},
	}
	got := Faces(rows)
	if a, b := Called(got["1-1"]), Called(got["4-4"]); a != "Docker Desktop" || b != "App" {
		t.Errorf("được %q và %q", a, b)
	}
}
