package engine

import (
	"cmp"
	"slices"
	"strings"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// Sleeper là một chương trình chạy ngầm mà chế độ chơi game có thể tạm dừng.
type Sleeper struct {
	Path  string     `json:"path"`
	Name  string     `json:"name"`
	CPU   float64    `json:"cpu"`
	Mem   uint64     `json:"mem"`
	Count int        `json:"n"`
	IDs   []model.ID `json:"-"`
}

// needed là phần mềm mà game cần trong lúc chơi. Bộ gõ và phần mềm chuột, bàn phím móc vào từng lần bấm phím: chúng đứng im
// thì cả máy bị trễ phím. Trình mở game và chống gian lận đứng im thì game bị văng.
// WebView2 vẽ giao diện cho nhiều ứng dụng, có cả S-ware, nên tạm dừng nó là làm đơ cửa sổ của ứng dụng khác.
var needed = []string{
	"unikey", "evkey", "openkey", "gotiengviet", "vietkey", "autohotkey", "powertoys", "sharpkeys", "karabiner",
	"xmousebutton", "lghub", "logi", "razer", "rzsynapse", "steelseries", "icue", "corsair", "armoury", "asus", "msi", "wooting", "hyperx", "ngenuity",
	"ds4windows", "rewasd", "joytokey", "betterjoy", "rtss", "nvidia", "nvcontainer", "nvsphelper", "radeonsoftware", "amdrs",
	"steam", "epicgames", "epicwebhelper", "riotclient", "vgtray", "vgc", "vanguard", "battle.net", "agent", "easyanticheat", "beservice", "upc", "ubisoft", "uplay",
	"msedgewebview2", "eadesktop", "eabackground", "origin", "galaxyclient", "xbox", "gameinput", "gamebar", "garena", "faceit", "bluestacks", "hd-player",
}

// Sleepers liệt kê các chương trình không có cửa sổ mà tạm dừng được không cần quyền quản trị. Phần của Windows, phần bảo vệ
// máy và điều khiển từ xa không bao giờ có mặt.
func Sleepers(rows []model.Row) []Sleeper {
	bad, faces := map[string]bool{}, Faces(rows)
	for i := range rows {
		r := &rows[i]
		switch r.Category {
		case CatApp, CatBackground, CatUnknown:
		default:
			bad[r.Root] = true
		}
		base := strings.ToLower(r.Name)
		if r.Window != "" || r.Locked || r.Elevated || r.Services != "" || r.Path == "" || r.User == "" || serviceUsers[r.User] ||
			slices.ContainsFunc(needed, func(n string) bool { return strings.HasPrefix(base, n) }) {
			bad[r.Root] = true
		}
	}
	byPath := map[string]*Sleeper{}
	for i := range rows {
		r := &rows[i]
		if bad[r.Root] || r.Suspended { // thứ người dùng tự tạm dừng thì để yên, kẻo lúc chơi xong lại chạy nó lên
			continue
		}
		f := faces[r.Root]
		key := strings.ToLower(f.Path)
		s := byPath[key]
		if s == nil {
			s = &Sleeper{Path: f.Path, Name: Called(f)}
			byPath[key] = s
		}
		s.CPU, s.Mem, s.Count, s.IDs = s.CPU+r.CPU, s.Mem+r.Mem, s.Count+1, append(s.IDs, r.ID)
	}
	out := make([]Sleeper, 0, len(byPath))
	for _, s := range byPath {
		s.CPU = round1(s.CPU)
		out = append(out, *s)
	}
	slices.SortFunc(out, func(a, b Sleeper) int { return cmp.Or(cmp.Compare(b.Mem, a.Mem), cmp.Compare(a.Path, b.Path)) })
	return out
}

var serviceUsers = map[string]bool{"SYSTEM": true, "LOCAL SERVICE": true, "NETWORK SERVICE": true}
