package engine

import (
	"strings"
	"testing"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

func TestHealth(t *testing.T) {
	n := func(v int) *int { return &v }
	for name, c := range map[string]struct {
		p      model.Part
		faults map[string]int
		want   string
	}{
		"ổ đang hỏng":              {p: model.Part{Kind: "disk", Reported: "bad"}, want: "bad failing"},
		"ổ tự khóa ghi":            {p: model.Part{Kind: "disk", Reported: "good", Wear: n(40), Critical: 8}, want: "bad readonly"},
		"ổ hết vùng dự phòng":      {p: model.Part{Kind: "disk", Wear: n(99), Spare: n(4), SpareMin: 10}, want: "bad spare worn"},
		"ổ mòn":                    {p: model.Part{Kind: "disk", Wear: n(105), Spare: n(100), SpareMin: 10}, want: "warn worn"},
		"ổ có lỗi đọc":             {p: model.Part{Kind: "disk", Reported: "good", Wear: n(3), Errors: 2}, want: "warn errors"},
		"ổ cơ quá nóng":            {p: model.Part{Kind: "disk", Reported: "good", Media: "hdd", Temp: 62}, want: "warn hot"},
		"ổ SSD ấm khi chép file":   {p: model.Part{Kind: "disk", Reported: "good", Media: "ssd", Temp: 68}, want: "good"},
		"ổ tốt":                    {p: model.Part{Kind: "disk", Reported: "good", Wear: n(68), Spare: n(100), SpareMin: 5, Temp: 43}, want: "good"},
		"ổ không có số liệu":       {p: model.Part{Kind: "disk"}, want: "unknown"},
		"pin chai":                 {p: model.Part{Kind: "battery", Design: 50000, Full: 30000}, want: "warn tired"},
		"pin hỏng":                 {p: model.Part{Kind: "battery", Design: 50000, Full: 15000}, want: "bad dead"},
		"pin tốt":                  {p: model.Part{Kind: "battery", Design: 50000, Full: 51000}, want: "good"},
		"pin không báo dung lượng": {p: model.Part{Kind: "battery"}, want: "unknown"},
		"RAM có lỗi":               {p: model.Part{Kind: "ram"}, faults: map[string]int{"memory": 1}, want: "warn memory"},
		"RAM không thấy lỗi":       {p: model.Part{Kind: "ram"}, faults: map[string]int{"memory": 0, "whea": 5}, want: "good"},
		"RAM không đọc được lỗi":   {p: model.Part{Kind: "ram"}, want: "unknown"},
		"card hay treo":            {p: model.Part{Kind: "gpu", Temp: 50}, faults: map[string]int{"display": 3}, want: "warn resets"},
		"card treo một lần":        {p: model.Part{Kind: "gpu", Temp: 83}, faults: map[string]int{"display": 1}, want: "good"},
	} {
		h := &model.Health{Parts: []model.Part{c.p}}
		for id, count := range c.faults {
			h.Parts = append(h.Parts, model.Part{Kind: "faults", ID: id, Count: count})
		}
		HealthOf(h)
		if got := strings.Join(append([]string{h.Parts[0].State}, h.Parts[0].Why...), " "); got != c.want {
			t.Errorf("%s: được %q, muốn %q", name, got, c.want)
		}
	}
}
