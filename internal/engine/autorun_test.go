package engine

import (
	"testing"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

func TestFresh(t *testing.T) {
	mark := func(kind, id, path, signer, cat string) Autorun {
		a := Autorun{Kind: kind, ID: id, Category: cat}
		f := &model.FileInfo{Sig: model.Signature{State: model.SigNone}}
		if signer != "" {
			f.Sig = model.Signature{State: model.SigValid, Signer: signer}
		}
		a.fill(path, path, false, f)
		return a
	}
	before := map[string]Seen{}
	for _, a := range []Autorun{
		mark("startup", "user|Zalo", `C:\Zalo\Zalo.exe`, "VNG", CatApp),
		mark("service", "GoogleUpdaterService150.0.1", `C:\G\150.0.1\updater.exe`, "Google LLC", CatBackground),
		mark("service", "CDPUserSvc_7bb6b", `C:\Windows\a.dll`, "Microsoft Windows", CatWindows),
		mark("startup", "user|Nho", `C:\Nho\nho.exe`, "", CatUnknown),
	} {
		before[a.Key()] = Seen{Mark: a.Mark, Signer: a.Signer}
	}
	at := time.UnixMilli(1_800_000_000_000)
	steam, one := mark("startup", "user|Steam", `C:\Steam\steam.exe`, "Valve", CatApp), mark("task", `\OneDrive`, `C:\O\o.exe`, "Microsoft Corporation", CatApp)
	before[steam.Key()] = Seen{steam.Mark, steam.Signer, at.Add(-24 * time.Hour).UnixMilli()}
	before[one.Key()] = Seen{one.Mark, one.Signer, at.Add(-time.Minute).UnixMilli()}
	for _, c := range []struct {
		why string
		a   Autorun
		new bool
	}{
		{"không đổi gì", mark("startup", "user|Zalo", `c:\zalo\ZALO.exe`, "VNG", CatApp), false},
		{"chương trình mới", mark("startup", "user|Ads", `C:\Ads\ads.exe`, "Ads Ltd", CatApp), true},
		{"chưa rõ nguồn gốc", mark("task", `\Updater`, `C:\Temp\u.exe`, "", CatUnknown), true},
		{"bản cập nhật đổi số trong tên", mark("service", "GoogleUpdaterService151.0.7", `C:\G\151.0.7\updater.exe`, "Google LLC", CatBackground), false},
		{"mượn tên của trình cập nhật", mark("service", "GoogleUpdaterService152.0.1", `C:\Temp\updater.exe`, "", CatUnknown), true},
		{"giữ tên cũ, đổi sang file không ký", mark("startup", "user|Zalo", `C:\Temp\z.exe`, "", CatUnknown), true},
		{"giữ tên cũ, đổi sang file của người khác", mark("startup", "user|Zalo", `C:\X\z.exe`, "Khác", CatApp), true},
		{"file không ký đổi chỗ", mark("startup", "user|Nho", `C:\Nho2\nho.exe`, "", CatUnknown), true},
		{"tự bật lại sau khi bị tắt", steam, true},
		{"xóa rồi tạo lại lúc cập nhật", one, false},
		{"dịch vụ theo phiên đăng nhập", mark("service", "CDPUserSvc_9ff12", `C:\Windows\a.dll`, "Microsoft Windows", CatWindows), false},
	} {
		if got := len(Fresh([]Autorun{c.a}, before, at)) == 1; got != c.new {
			t.Errorf("%s: báo = %v", c.why, got)
		}
	}
}

func TestAutorunCountsOnlyWhatRunsByItself(t *testing.T) {
	if _, on := StartupAutorun(&model.Startup{ID: "user|A"}); on {
		t.Error("mục đã tắt không tự chạy")
	}
	if _, on := ServiceAutorun(&model.Service{Name: "A", Start: "manual"}); on {
		t.Error("dịch vụ thủ công không tự chạy")
	}
	if _, on := TaskAutorun(&model.Task{Path: `\A`, Enabled: true}); on {
		t.Error("tác vụ không có lịch thì không tự chạy")
	}
	ps := `C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe`
	one, _ := StartupAutorun(&model.Startup{ID: "user|A", Path: ps, Command: "powershell a", Inline: true, Enabled: true})
	two, _ := StartupAutorun(&model.Startup{ID: "user|A", Path: ps, Command: "powershell b", Inline: true, Enabled: true})
	if one.Mark == two.Mark {
		t.Error("lệnh viết thẳng đổi nội dung mà không nhận ra")
	}
}
