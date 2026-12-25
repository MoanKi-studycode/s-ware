package win

import (
	"path/filepath"
	"strings"
	"syscall"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// guardKey là nơi Windows ghi các phần mềm diệt virus đã đăng ký. Chỉ quản trị viên ghi được.
const guardKey = `SOFTWARE\Microsoft\Security Center\Provider\Av`

// guardDirs trả về thư mục của phần mềm diệt virus, dạng đường dẫn thiết bị viết thường, có dấu \ ở cuối.
func guardDirs(p *paths) []string {
	found := []string{p.vars["programdata"] + `\Microsoft\Windows Defender`, p.vars["programfiles"] + `\Windows Defender`,
		p.vars["programfiles"] + `\Windows Defender Advanced Threat Protection`}
	if k, ok := openKey(syscall.HKEY_LOCAL_MACHINE, guardKey); ok {
		for _, id := range k.keys() {
			if av, ok := openKey(syscall.Handle(k), id); ok {
				for _, name := range []string{"PRODUCTEXE", "REPORTINGEXE"} {
					if exe := av.text(name); strings.Contains(exe, `:\`) {
						found = append(found, filepath.Dir(p.program(`"`+strings.Trim(exe, `"`)+`"`)))
					}
				}
				av.close()
			}
		}
		k.close()
	}
	var out []string
	for _, dir := range found {
		// Thư mục quá rộng như "C:\Program Files" sẽ biến mọi chương trình thành phần mềm diệt virus.
		if strings.Count(dir, `\`) < 2 {
			continue
		}
		if nt := p.drv.nt(dir); nt != "" && !strings.EqualFold(dir, sysDir) {
			out = append(out, strings.ToLower(nt)+`\`)
		}
	}
	return out
}

func inGuard(dirs []string, nt string) bool {
	low := strings.ToLower(nt)
	for _, d := range dirs {
		if strings.HasPrefix(low, d) {
			return true
		}
	}
	return false
}

func (m *Machine) watchGuards() {
	for {
		dirs := guardDirs(newPaths())
		m.mu.Lock()
		m.guards = dirs
		for _, i := range m.known {
			i.guard = inGuard(dirs, i.nt)
		}
		m.mu.Unlock()
		time.Sleep(10 * time.Minute)
	}
}

// origin là những gì cần biết về file của một dịch vụ, tác vụ hoặc mục khởi động để xếp nhóm.
func (m *Machine) origin(p *paths, path string) (f *model.FileInfo, system, guard bool) {
	nt := p.drv.nt(path)
	m.mu.Lock()
	guard = inGuard(m.guards, nt)
	m.mu.Unlock()
	return m.file(nt), inSystem(windowsNT, nt), guard
}
