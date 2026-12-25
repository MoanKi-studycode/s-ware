package engine

import "github.com/MoanKi-studycode/s-ware/internal/model"

// Ngưỡng cảnh báo phần cứng. Chọn cao hơn mức nóng bình thường khi máy làm việc nặng, vì cảnh báo quá sớm thì
// người dùng sẽ bỏ qua cả lúc nguy hiểm thật.
const (
	hotSSD, hotHDD, hotGPU = 75, 60, 95
	wornOut                = 90 // phần trăm tuổi thọ ổ đã dùng
	batteryTired           = 70 // phần trăm dung lượng còn lại so với lúc mới
	batteryDead            = 40
	manyResets             = 3 // card đồ họa treo rồi được Windows khởi động lại, trong 30 ngày
)

// HealthOf xét từng phần cứng. Không có số liệu thì ghi "unknown", không coi là tốt.
func HealthOf(h *model.Health) {
	faults, read := map[string]int{}, false
	for _, p := range h.Parts {
		if p.Kind == "faults" {
			faults[p.ID], read = p.Count, true
		}
	}
	for i := range h.Parts {
		p := &h.Parts[i]
		p.State, p.Why = "unknown", nil
		known := func(ok bool) {
			if ok && p.State == "unknown" {
				p.State = "good"
			}
		}
		flag := func(when bool, state, why string) {
			if when {
				if p.Why = append(p.Why, why); p.State != "bad" {
					p.State = state
				}
			}
		}
		switch p.Kind {
		case "disk":
			disk(p, known, flag)
		case "battery":
			if p.Design > 0 && p.Full > 0 {
				left := 100 * uint64(p.Full) / uint64(p.Design)
				known(true)
				flag(left < batteryDead, "bad", "dead")
				flag(left >= batteryDead && left < batteryTired, "warn", "tired")
			}
		case "ram":
			known(read)
			flag(faults["memory"] > 0, "warn", "memory")
		case "gpu":
			known(p.Temp > 0 || read)
			flag(p.Temp >= hotGPU, "warn", "hot")
			flag(faults["display"] >= manyResets, "warn", "resets")
		case "faults":
			known(true)
			flag(p.Count > 0 && (p.ID != "display" || p.Count >= manyResets), "warn", p.ID)
		}
	}
}

func disk(p *model.Part, known func(bool), flag func(bool, string, string)) {
	const lowSpare, unreliable, readOnly = 1, 4, 8
	known(p.Reported != "" || p.Wear != nil)
	flag(p.Reported == "bad" || p.Critical&unreliable != 0, "bad", "failing")
	flag(p.Critical&readOnly != 0, "bad", "readonly")
	flag(p.Critical&lowSpare != 0 || p.Spare != nil && p.SpareMin > 0 && *p.Spare < p.SpareMin, "bad", "spare")
	flag(p.Reported == "warn", "warn", "windows")
	flag(p.Errors > 0, "warn", "errors")
	flag(p.Wear != nil && *p.Wear >= wornOut, "warn", "worn")
	hot := float64(hotSSD)
	if p.Media == "hdd" {
		hot = hotHDD
	}
	flag(p.Temp >= hot, "warn", "hot")
}
