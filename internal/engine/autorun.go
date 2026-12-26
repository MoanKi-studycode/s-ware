package engine

import (
	"crypto/sha256"
	"encoding/hex"
	"regexp"
	"slices"
	"strings"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// Autorun là một thứ đang tự chạy mà không cần người dùng bấm. Mục đã tắt hoặc chỉ chạy khi được gọi thì không tính, nhờ
// vậy một chương trình tự bật lại chính nó cũng bị coi là mới.
type Autorun struct {
	Kind     string `json:"kind"` // startup, service, task
	ID       string `json:"id"`
	Name     string `json:"name"`
	Path     string `json:"path,omitempty"`
	Category string `json:"cat"`

	Mark   string `json:"-"` // dấu của file hoặc lệnh được chạy
	Signer string `json:"-"` // trống nếu chữ ký không hợp lệ
}

// Seen là phần được nhớ của một mục đã biết.
type Seen struct {
	Mark   string `json:"m"`
	Signer string `json:"s,omitempty"`
	Gone   int64  `json:"g,omitempty"` // lúc mục này biến mất, mili giây Unix
}

// justGone: trình cập nhật thường xóa mục của mình rồi tạo lại ngay. Lâu hơn chừng này mà quay lại thì đáng báo, vì có thể
// chương trình đã tự bật lại thứ người dùng vừa tắt.
const justGone = 10 * time.Minute

func (a *Autorun) Key() string { return a.Kind + "|" + a.ID }

func (a *Autorun) fill(path, cmd string, inline bool, f *model.FileInfo) {
	what := strings.ToLower(path)
	if inline || what == "" {
		what = cmd // lệnh viết thẳng cho PowerShell: thứ được chạy chính là dòng lệnh
	}
	sum := sha256.Sum256([]byte(what))
	a.Path, a.Mark = path, hex.EncodeToString(sum[:8])
	if f != nil && f.Sig.State == model.SigValid && !inline {
		a.Signer = f.Sig.Signer
	}
}

func StartupAutorun(s *model.Startup) (Autorun, bool) {
	a := Autorun{Kind: "startup", ID: s.ID, Name: s.Name, Category: s.Category}
	a.fill(s.Path, s.Command, s.Inline, s.File)
	if a.Signer != "" && s.File.Title != "" {
		a.Name = s.File.Title
	}
	return a, s.Enabled
}

func ServiceAutorun(s *model.Service) (Autorun, bool) {
	a := Autorun{Kind: "service", ID: s.Name, Name: s.Display, Category: s.Category}
	if a.Name == "" {
		a.Name = s.Name
	}
	a.fill(s.Path, s.Command, false, s.File)
	return a, s.Start == "auto" || s.Start == "delayed" || s.Start == "trigger"
}

func TaskAutorun(t *model.Task) (Autorun, bool) {
	a := Autorun{Kind: "task", ID: t.Path, Name: t.Path[strings.LastIndexByte(t.Path, '\\')+1:], Category: t.Category}
	a.fill(t.Program, t.Command, t.Inline, t.File)
	return a, t.Enabled && len(t.Triggers) > 0
}

// Tên của trình cập nhật thường mang số phiên bản, còn dịch vụ theo người dùng mang mã của phiên đăng nhập.
var varying = regexp.MustCompile(`(?i)\{[0-9a-f-]{36}\}|_[0-9a-f]{4,}$|[0-9a-f]{16,}|\d+`)

func loose(key string) string { return varying.ReplaceAllString(strings.ToLower(key), "#") }

// Fresh trả về những mục đáng báo: mới xuất hiện, hoặc giữ tên cũ mà chạy file khác. Phần của Windows và driver có chữ ký
// thì bỏ qua, vì mỗi lần cập nhật Windows lại thêm vài mục.
func Fresh(now []Autorun, before map[string]Seen, at time.Time) []Autorun {
	names := map[string][]string{}
	for k, v := range before {
		if v.Signer != "" {
			like := loose(k) + "|" + v.Signer
			names[like] = append(names[like], k)
		}
	}
	var out []Autorun
	for _, a := range now {
		switch a.Category {
		case CatCore, CatWindows, CatSecurity:
			continue
		}
		key := a.Key()
		old, known := before[key]
		known = known && (old.Gone == 0 || at.UnixMilli()-old.Gone < justGone.Milliseconds())
		if known && old.Mark == a.Mark {
			continue
		}
		if a.Signer != "" && (known && old.Signer == a.Signer || !known && slices.ContainsFunc(names[loose(key)+"|"+a.Signer], func(k string) bool { return k != key })) {
			continue // bản mới của cùng một chương trình
		}
		out = append(out, a)
	}
	return out
}
