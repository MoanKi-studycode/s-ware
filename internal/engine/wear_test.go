package engine

import (
	"testing"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

func TestLifespan(t *testing.T) {
	now := time.UnixMilli(1_800_000_000_000)
	ago := func(days int, written uint64) Reading {
		return Reading{At: now.Add(-time.Duration(days) * 24 * time.Hour).UnixMilli(), Written: written}
	}
	const gb = 1_000_000_000
	for _, c := range []struct {
		why    string
		wear   int
		past   []Reading
		daily  uint64
		days   int
		left   int
		leftOn uint64
	}{
		// 50 TB đã ghi là một nửa tuổi thọ, nên còn 50 TB. Mỗi ngày 50 GB thì còn 1000 ngày.
		{"đủ số liệu", 50, []Reading{ago(20, 49_000*gb), ago(1, 49_990*gb)}, 50 * gb, 20, 1000, 10000},
		{"chỉ tính 30 ngày gần nhất", 50, []Reading{ago(80, 1*gb), ago(10, 49_500*gb)}, 50 * gb, 10, 1000, 10000},
		{"mới theo dõi 3 ngày", 50, []Reading{ago(3, 49_900*gb)}, 0, 3, 0, 10000},
		{"mới hao 1%, chưa nói được gì", 1, []Reading{ago(20, 49_000*gb)}, 50 * gb, 20, 0, 0},
		{"đã hết tuổi thọ", 104, []Reading{ago(20, 49_000*gb)}, 50 * gb, 20, 0, 0},
		{"ổ khác cùng tên, số đã ghi lớn hơn", 50, []Reading{ago(20, 90_000*gb)}, 0, 0, 0, 10000},
		{"không ghi gì", 50, []Reading{ago(20, 50_000*gb)}, 0, 20, 0, 10000},
	} {
		p := model.Part{Kind: "disk", Wear: &c.wear, Written: 50_000 * gb, Hours: 10000}
		Lifespan(&p, c.past, now)
		if p.Daily != c.daily || p.Days != c.days || p.Left != c.left || p.LeftOn != c.leftOn {
			t.Errorf("%s: %d byte mỗi ngày trong %d ngày, còn %d ngày, %d giờ", c.why, p.Daily, p.Days, p.Left, p.LeftOn)
		}
	}
	p := model.Part{Kind: "disk", Written: gb}
	Lifespan(&p, []Reading{ago(20, 0)}, now)
	if p.Left != 0 || p.Daily != 0 {
		t.Error("ổ không cho biết độ hao thì không được đoán")
	}
}
