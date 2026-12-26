package win

import (
	"strings"
	"testing"
	"unicode/utf16"

	"github.com/MoanKi-studycode/s-ware/internal/lang"
)

func TestGlanceChoice(t *testing.T) {
	if got := len(chosen("")); got != len(panelChoices) {
		t.Errorf("chưa chọn gì phải hiện hết, được %d mục", got)
	}
	if got := strings.Join(chosen("net la cpu"), " "); got != "cpu net" {
		t.Errorf("phải bỏ mục lạ và giữ đúng thứ tự, được %q", got)
	}
	if got := toggled("cpu", "cpu"); got != nothing || len(chosen(got)) != 0 {
		t.Errorf("bỏ mục cuối cùng thì không hiện mục nào, được %q", got)
	}
	if got := chosen(toggled("cpu", "net")); len(got) != 2 {
		t.Errorf("thêm một mục, được %v", got)
	}
	if v := toggled(toggled("", "cpu"), "cpu"); len(v) > 40 {
		t.Errorf("giá trị %q dài hơn mức file lựa chọn nhận", v)
	}
}

func TestGlanceText(t *testing.T) {
	defer lang.Set("vi")
	g := Glance{CPU: 100, Mem: 100, GPU: 100, Disk: 100, Recv: 1.2e10, Sent: 1.2e10, Top: []Program{{"a", 3.14}}}
	for _, code := range []string{"vi", "en"} {
		lang.Set(code)
		if n := len(utf16.Encode([]rune(g.tip(panelChoices)))); n > 127 {
			t.Errorf("%s: chữ rê chuột dài %d, Windows chỉ nhận 127", code, n)
		}
		for _, l := range g.lines(panelChoices) {
			if l.name == "" || l.name == lang.Now().Metrics["temp"] {
				t.Errorf("%s: dòng %+v không được hiện khi chưa biết nhiệt độ", code, l)
			}
		}
	}
	if got := len(g.lines([]string{"top"})); got != 2 {
		t.Errorf("tiêu đề và một chương trình, được %d dòng", got)
	}
}

// Vẽ thật bằng GDI nhưng không hiện gì lên màn hình.
func TestPickIconNumber(t *testing.T) {
	for _, v := range []float64{0, 7, 42, 100, 250} {
		for _, dark := range []bool{true, false} {
			h := numberIcon(v, dark)
			if h == 0 {
				t.Fatalf("không vẽ được số %v", v)
			}
			procDestroyIcon.Call(h)
		}
	}
}
