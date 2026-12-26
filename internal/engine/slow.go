package engine

import (
	"cmp"
	"slices"
	"strings"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// Nhật ký máy nặng trả lời câu "lúc nãy máy chậm là do cái gì", sau khi mọi thứ đã yên trở lại. Ngưỡng đặt ở mức người
// dùng thật sự thấy chậm, vì ghi quá nhiều thì không ai đọc.
const (
	strainHold   = 30 * time.Second // nặng liên tục chừng này mới ghi
	strainCalm   = 15 * time.Second // nhẹ lại chừng này mới coi là hết
	strainAgain  = 5 * time.Minute  // đợt kéo dài thì ghi lại chừng này một lần, phòng khi máy treo hẳn
	strainGap    = 30 * time.Second // hai lần đo cách nhau quá xa: máy vừa ngủ, không tính là vẫn nặng
	strainShown  = 3
	strainTooLow = 0.1 // chương trình góp dưới một phần mười so với kẻ nặng nhất thì không nêu tên
)

var strainKinds = [3]struct {
	kind    string
	on, off float64
}{{"cpu", 85, 70}, {"mem", 92, 88}, {"disk", 95, 80}}

// strain là một đợt nặng đang theo dõi.
type strain struct {
	since, calm, saved, last time.Time
	peak                     float64
	ticks                    float64
	sums                     map[string]*model.Culprit
}

func (e *Engine) slow(s *model.Sample, st *model.State) {
	disk := 0.0
	for _, d := range st.Now.Disks {
		disk = max(disk, d[0])
	}
	for i, now := range [3]float64{e.cpu, st.Now.Mem, disk} {
		k, x := strainKinds[i], &e.strains[i]
		end := func() {
			if !x.saved.IsZero() {
				st.Slow = append(st.Slow, x.episode(k.kind, false))
			}
			*x = strain{}
		}
		if !x.since.IsZero() && s.At.Sub(x.last) > strainGap {
			end()
		}
		switch {
		case x.since.IsZero():
			if now < k.on {
				continue
			}
			x.since, x.sums = s.At, map[string]*model.Culprit{}
		case now >= k.off:
			x.calm = time.Time{}
		case x.calm.IsZero():
			x.calm = s.At
			continue
		case s.At.Sub(x.calm) >= strainCalm:
			end()
			continue
		default:
			continue
		}
		x.last, x.peak = s.At, max(x.peak, now)
		x.blame(k.kind, st.Rows)
		if s.At.Sub(x.since) >= strainHold && (x.saved.IsZero() || s.At.Sub(x.saved) >= strainAgain) {
			x.saved = s.At
			st.Slow = append(st.Slow, x.episode(k.kind, true))
		}
	}
}

// blame cộng phần của từng nhóm chương trình vào đợt này.
func (x *strain) blame(kind string, rows []model.Row) {
	x.ticks++
	var faces map[string]*model.Row
	for i := range rows {
		r := &rows[i]
		v := r.CPU
		switch kind {
		case "mem":
			v = float64(r.Mem)
		case "disk":
			v = float64(r.Read + r.Write)
		}
		if v <= 0 {
			continue
		}
		c := x.sums[r.Root]
		if c == nil {
			if faces == nil {
				faces = Faces(rows)
			}
			c = &model.Culprit{Name: Called(faces[r.Root]), Path: faces[r.Root].Path}
			x.sums[r.Root] = c
		}
		c.Value += v
	}
}

func (x *strain) episode(kind string, live bool) model.Episode {
	out := model.Episode{Kind: kind, Start: x.since.UnixMilli(), End: x.last.UnixMilli(), Peak: round1(x.peak), Live: live, Top: []model.Culprit{}}
	// Một chương trình đóng rồi mở lại là hai nhóm, nhưng người dùng chỉ thấy một cái tên.
	same := map[string]*model.Culprit{}
	for _, c := range x.sums {
		key := c.Name + "|" + c.Path
		if same[key] == nil {
			same[key] = &model.Culprit{Name: c.Name, Path: c.Path}
		}
		same[key].Value += c.Value / x.ticks
	}
	for _, c := range same {
		c.Value = round1(c.Value)
		out.Top = append(out.Top, *c)
	}
	slices.SortFunc(out.Top, func(a, b model.Culprit) int {
		return cmp.Or(cmp.Compare(b.Value, a.Value), cmp.Compare(a.Name, b.Name))
	})
	n := 0
	for n < len(out.Top) && n < strainShown && out.Top[n].Value > 0 && out.Top[n].Value >= strainTooLow*out.Top[0].Value {
		n++
	}
	out.Top = out.Top[:n]
	return out
}

// Faces chọn tiến trình đại diện cho từng nhóm, cùng cách với faceOf trong web/app.js: ứng dụng có cửa sổ, nhưng chỉ khi
// cùng người ký với chương trình đứng đầu, để thứ lạ không mượn được tên của ứng dụng khác.
func Faces(rows []model.Row) map[string]*model.Row {
	heads := make(map[string]*model.Row, 128)
	for i := range rows {
		r := &rows[i]
		if h := heads[r.Root]; h == nil || h.ID.String() != r.Root && (r.ID.String() == r.Root || r.ID.Start < h.ID.Start) {
			heads[r.Root] = r
		}
	}
	short := map[string]*model.Row{}
	for i := range rows {
		r := &rows[i]
		h := heads[r.Root]
		if h == nil || h.Window != "" || h.Signer == "" || r.Signer != h.Signer {
			continue
		}
		switch old := short[r.Root]; {
		case r.Window != "" && (old == nil || old.Window == ""):
			short[r.Root] = r
		case old == nil && r.Title != "" && strings.HasPrefix(h.Title, r.Title+" "):
			short[r.Root] = r
		}
	}
	for root, r := range short {
		heads[root] = r
	}
	return heads
}

// Called là tên hiện cho người dùng. Tên do file tự khai chỉ có mặt trong Title khi chữ ký hợp lệ.
func Called(r *model.Row) string {
	if r.Title != "" {
		return r.Title
	}
	return r.Name
}
