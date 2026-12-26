package server

import (
	"encoding/json"
	"slices"
	"strings"
	"testing"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

func TestCheckup(t *testing.T) {
	f := manage(t)
	ask := func() (out model.Checkup) {
		res := f.call("GET", "/api/checkup", "", nil)
		defer res.Body.Close()
		if err := json.NewDecoder(res.Body).Decode(&out); err != nil || res.StatusCode != 200 {
			t.Fatal(res.Status, err)
		}
		return out
	}
	path := "C:\\Program Files\\A\\a.exe"
	f.src.services = []model.Service{
		{Name: "Kho", Display: "Kho \u202elieu", State: "running", Start: "auto", Path: path, PID: 50, File: signed(false)},
		{Name: "Tat", Display: "Tắt", State: "stopped", Start: "auto", Path: path, File: signed(false)},
	}
	row := model.Row{ID: model.ID{PID: 50, Start: 1}, Root: "50-1", Name: "a.exe", Services: "Kho", Mem: 300 << 20}
	f.hub.publish(&model.State{Ready: true, Rows: []model.Row{row}, Usage: []model.Usage{{}}})
	got := ask()
	if len(got.Spare) != 1 || got.Spare[0].ID != "Kho" || got.Spare[0].Mem != 300<<20 {
		t.Fatalf("chỉ dịch vụ đang chạy mới được gợi ý tắt: %+v", got)
	}
	x := got.Spare[0]
	if strings.Contains(x.Name+x.Path, "\u202e") {
		t.Errorf("tên và đường dẫn phải được làm sạch: %+v", x)
	}
	if len(f.asked)+len(f.src.did) != 0 {
		t.Errorf("kiểm tra không được hỏi hay làm gì: %v %v", f.asked, f.src.did)
	}
}

func TestChangedPrefIsReported(t *testing.T) {
	f := manage(t)
	var seen []string
	f.opt.Changed = func(k, v string) { seen = append(seen, k+"="+v) }
	f.call("POST", "/api/prefs", `{"key":"theme","value":"dark"}`, nil)
	f.call("POST", "/api/prefs", `{"key":"KHÔNG HỢP LỆ","value":"dark"}`, nil)
	if !slices.Equal(seen, []string{"theme=dark"}) || f.Pref("theme") != "dark" {
		t.Errorf("chỉ báo lựa chọn đã lưu, được %v", seen)
	}
	f.SetPref("tray.show", "cpu net")
	if f.Pref("tray.show") != "cpu net" {
		t.Error("khay hệ thống phải lưu được lựa chọn")
	}
}
