package engine

import (
	"testing"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

func TestStrayRisk(t *testing.T) {
	const user = `C:\Users\An\`
	none, valid, unknown, broken := model.SigNone, model.SigValid, model.SigUnknown, model.SigBroken
	for _, c := range []struct {
		why, path, sig       string
		hidden, lair, posing bool
		level                string
	}{
		{"bộ cài không ký vừa tải về", user + `Downloads\caidat.exe`, none, false, false, false, ""},
		{"công cụ nhỏ không ký", user + `AppData\Roaming\CongCu\congcu.exe`, none, false, false, false, ""},
		{"file ẩn nhưng có chữ ký", user + `AppData\Local\app.exe`, valid, true, true, false, ""},
		{"không đọc được chữ ký", user + `AppData\Roaming\x.exe`, unknown, true, true, false, ""},
		{"nằm ngay trong AppData và không ký", user + `AppData\Roaming\x.exe`, none, false, true, false, "warn"},
		{"ẩn và không ký", user + `AppData\Roaming\Foo\x.exe`, none, true, false, false, "warn"},
		{"chương trình đội lốt ảnh", user + `Downloads\anh.jpg`, none, false, false, true, "danger"},
		{"giả đuôi tài liệu", user + `Downloads\hoadon.pdf.exe`, none, false, false, false, "danger"},
		{"bị sửa sau khi ký", user + `AppData\Local\Foo\x.exe`, broken, false, false, false, "danger"},
		{"mượn tên Windows", user + `AppData\Local\Temp\svchost.exe`, none, false, false, false, "danger"},
	} {
		x := model.Stray{Path: c.path, Hidden: c.hidden, Lair: c.lair, Posing: c.posing, File: &model.FileInfo{Sig: model.Signature{State: c.sig}}}
		StrayRisk(&x, nil)
		level := ""
		if x.Risk != nil {
			level = x.Risk.Level
		}
		if level != c.level {
			t.Errorf("%s: mức %q, cần %q (%+v)", c.why, level, c.level, x.Risk)
		}
	}
}
