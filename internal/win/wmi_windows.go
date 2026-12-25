package win

import (
	"strings"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// consumers liệt kê các bộ kích hoạt WMI có chạy chương trình hoặc kịch bản. Chúng không hiện trong
// Task Manager hay danh sách tác vụ, nên là chỗ bám quen thuộc của mã độc. Loại chỉ ghi nhật ký thì bỏ qua.
func consumers(p *paths) []model.Startup {
	var out []model.Startup
	withCOM(func() error {
		for _, space := range []string{`root\subscription`, `root\default`} {
			list, err := wmi(space, "SELECT * FROM __EventConsumer", "__CLASS", "Name", "CommandLineTemplate", "ExecutablePath", "ScriptText", "ScriptFileName")
			if err != nil || len(list) == 0 {
				continue
			}
			links, _ := wmi(space, "SELECT * FROM __FilterToConsumerBinding", "Consumer")
			for _, r := range list {
				s, ok := consumer(p, r)
				if !ok {
					continue
				}
				for _, l := range links {
					// Đường dẫn dạng CommandLineEventConsumer.Name="..."
					if strings.Contains(strings.ToLower(l.text("Consumer")), `.name="`+strings.ToLower(escapeWMI(r.text("Name")))+`"`) {
						s.Enabled = true
					}
				}
				out = append(out, s)
			}
		}
		return nil
	})
	return out
}

func escapeWMI(s string) string { return strings.NewReplacer(`\`, `\\`, `"`, `\"`).Replace(s) }

func consumer(p *paths, r record) (model.Startup, bool) {
	s := model.Startup{ID: "wmi|" + r.text("Name"), Name: r.text("Name"), From: "wmi"}
	switch r.text("__CLASS") {
	case "CommandLineEventConsumer":
		s.Command = r.text("CommandLineTemplate")
		if exe := r.text("ExecutablePath"); exe != "" {
			if args := splitArgs(s.Command); len(args) > 1 {
				s.Command = `"` + exe + `" ` + strings.Join(args[1:], " ")
			} else {
				s.Command = `"` + exe + `"`
			}
		}
		s.Path, s.Via, s.Inline = p.target(s.Command)
	case "ActiveScriptEventConsumer":
		s.Via = "scrcons.exe"
		if s.Path = r.text("ScriptFileName"); s.Path == "" {
			s.Command, s.Inline = r.text("ScriptText"), true
		} else {
			s.Command = s.Path
		}
	default:
		return s, false
	}
	return s, true
}
