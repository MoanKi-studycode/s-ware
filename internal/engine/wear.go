package engine

import (
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// Reading là số liệu của một ổ trong một ngày.
type Reading struct {
	At      int64  `json:"t"` // mili giây Unix
	Written uint64 `json:"w"`
	Wear    int    `json:"u"` // phần trăm đã dùng
}

const (
	WearDays = 30 // ước tính theo chừng này ngày gần nhất
	WearMin  = 7  // ít hơn thì một ngày chép phim cũng làm lệch hẳn kết quả

	// Ổ chỉ báo độ hao theo từng phần trăm tròn. Mới hao một hai phần trăm thì con số tính ra sai gấp đôi là chuyện thường.
	wearClear = 5
	mostDays  = 100 * 365
)

// Lifespan ước tính bao lâu nữa ổ hết tuổi thọ mà nhà sản xuất tính, dựa vào lượng ghi mỗi ngày trên chính máy này.
func Lifespan(p *model.Part, past []Reading, now time.Time) {
	p.Daily, p.Days, p.Left, p.LeftOn = 0, 0, 0, 0
	if p.Kind != "disk" || p.Wear == nil || p.Written == 0 {
		return
	}
	wear := *p.Wear
	known := wear >= wearClear && wear < 100
	if known {
		p.LeftOn = p.Hours * uint64(100-wear) / uint64(wear)
	}
	for _, r := range past { // cũ trước
		days := now.Sub(time.UnixMilli(r.At)).Hours() / 24
		if days > WearDays+1 || days <= 0 || r.Written > p.Written {
			continue
		}
		p.Days = int(days)
		if days < WearMin {
			return
		}
		p.Daily = uint64(float64(p.Written-r.Written) / days)
		break
	}
	if known && p.Daily > 0 {
		left := float64(p.Written) * float64(100-wear) / float64(wear)
		p.Left = max(int(min(left/float64(p.Daily), mostDays)), 1)
	}
}
