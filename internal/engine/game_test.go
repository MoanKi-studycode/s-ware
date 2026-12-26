package engine

import (
	"testing"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

func TestSleepers(t *testing.T) {
	row := func(pid uint32, root, name, cat string, edit func(*model.Row)) model.Row {
		r := model.Row{ID: model.ID{PID: pid, Start: uint64(pid)}, Root: root, Name: name, Path: `C:\` + name, Category: cat, User: "An", Mem: 10}
		if edit != nil {
			edit(&r)
		}
		return r
	}
	got := Sleepers([]model.Row{
		row(1, "1-1", "dongbo.exe", CatApp, nil),
		row(2, "1-1", "phu.exe", CatBackground, nil),
		row(3, "3-3", "game.exe", CatApp, func(r *model.Row) { r.Window = "Game" }),
		row(4, "4-4", "UniKeyNT.exe", CatApp, nil),
		row(5, "5-5", "steam.exe", CatApp, nil),
		row(6, "6-6", "MsMpEng.exe", CatSecurity, nil),
		row(7, "7-7", "explorer.exe", CatWindows, nil),
		row(8, "8-8", "mysqld.exe", CatApp, func(r *model.Row) { r.User = "NETWORK SERVICE" }),
		row(9, "9-9", "cao.exe", CatApp, func(r *model.Row) { r.Elevated = true }),
		row(10, "10-10", "dung.exe", CatApp, func(r *model.Row) { r.Suspended = true }),
		row(11, "11-11", "anydesk.exe", CatRemote, nil),
		row(12, "12-12", "S-ware.exe", CatUnknown, func(r *model.Row) { r.Locked = true }),
		// Một tiến trình con không được đụng tới thì cả nhóm được để yên.
		row(13, "13-13", "me.exe", CatApp, nil),
		row(14, "13-13", "con.exe", CatApp, func(r *model.Row) { r.Window = "Đang mở" }),
	})
	if len(got) != 1 || got[0].Path != `C:\dongbo.exe` || got[0].Count != 2 || got[0].Mem != 20 {
		t.Errorf("chỉ được có dongbo.exe cùng tiến trình con của nó: %+v", got)
	}
}
