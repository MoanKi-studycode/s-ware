package win

import (
	"encoding/xml"
	"io"
	"math"
	"strconv"
	"strings"
	"syscall"
	"time"
	"unsafe"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// Vị trí hàm trong bảng COM của bộ lập lịch, theo taskschd.h.
const (
	taskGetFolder  = 7
	taskConnect    = 10
	folderFolders  = 10
	folderTask     = 13
	folderTasks    = 14
	folderPath     = 8
	collCount      = 7
	collItem       = 8
	taskPath       = 8
	taskState      = 9
	taskEnabled    = 10
	taskSetEnabled = 11
	taskLastRun    = 15
	taskResult     = 16
	taskNextRun    = 18
	taskXML        = 20
)

var taskStates = map[int32]string{1: "disabled", 2: "queued", 3: "ready", 4: "running"}

// withTasks nối tới bộ lập lịch của máy này.
func withTasks(do func(service *object) error) error {
	return withCOM(func() error {
		service, err := create(&clsidTaskService, &iidTaskService)
		if err != nil {
			return err
		}
		defer service.release()
		var none [4]variant
		if err := service.call(taskConnect, uintptr(unsafe.Pointer(&none[0])), uintptr(unsafe.Pointer(&none[1])),
			uintptr(unsafe.Pointer(&none[2])), uintptr(unsafe.Pointer(&none[3]))); err != nil {
			return err
		}
		return do(service)
	})
}

func (o *object) items(each func(*object)) {
	for i := int32(1); i <= o.number(collCount); i++ {
		at := variant{kind: 3, val: uint64(uint32(i))}
		if item, err := o.child(collItem, uintptr(unsafe.Pointer(&at))); err == nil {
			each(item)
			item.release()
		}
	}
}

func (m *Machine) Tasks() ([]model.Task, error) {
	p := newPaths()
	out := []model.Task{}
	err := withTasks(func(service *object) error {
		root := newBSTR(`\`)
		defer root.free()
		top, err := service.child(taskGetFolder, root.arg())
		if err != nil {
			return err
		}
		defer top.release()
		var walk func(folder *object, depth int)
		walk = func(folder *object, depth int) {
			const hidden = 1
			if list, err := folder.child(folderTasks, hidden); err == nil {
				list.items(func(t *object) { out = append(out, readTask(p, t)) })
				list.release()
			}
			if depth == 0 {
				return
			}
			if list, err := folder.child(folderFolders, 0); err == nil {
				list.items(func(f *object) { walk(f, depth-1) })
				list.release()
			}
		}
		walk(top, 16)
		return nil
	})
	if err != nil {
		return nil, err
	}
	for i := range out {
		if strings.HasPrefix(out[i].User, "S-1-") {
			m.mu.Lock()
			if name := m.userName(out[i].User); name != "" {
				out[i].User = name
			}
			m.mu.Unlock()
		}
		for j := range out[i].Steps {
			s := &out[i].Steps[j]
			s.File, s.System, s.Guard = m.origin(p, s.Program)
		}
	}
	return out, nil
}

func readTask(p *paths, o *object) model.Task {
	t := model.Task{Path: o.text(taskPath), State: taskStates[o.number(taskState)], LastResult: uint32(o.number(taskResult))}
	var on int16
	o.call(taskEnabled, uintptr(unsafe.Pointer(&on)))
	t.Enabled = on != 0
	t.LastRun, t.NextRun = o.date(taskLastRun), o.date(taskNextRun)
	parseTask([]byte(o.text(taskXML)), &t)
	for i := range t.Steps {
		s := &t.Steps[i]
		if class, ok := strings.CutPrefix(s.Command, "COM "); ok {
			class, _, _ = strings.Cut(class, " ")
			s.Program = p.comServer(class)
		} else if s.Command != "" {
			s.Program, s.Via, s.Inline = p.target(s.Command)
		}
	}
	return t
}

// date đổi kiểu DATE của COM (số ngày tính từ 30/12/1899, giờ địa phương) sang mili giây Unix.
func (o *object) date(method int) int64 {
	var d float64
	if o.call(method, uintptr(unsafe.Pointer(&d))) != nil {
		return 0
	}
	return fromDate(d)
}

func fromDate(d float64) int64 {
	if math.IsNaN(d) || d < 36526 { // trước năm 2000: Windows dùng 30/11/1999 để nói "chưa chạy lần nào"
		return 0
	}
	local := int64(math.Round((d - 25569) * 86400))
	return (local - localOffset(local)) * 1000
}

// localOffset là số giây giờ địa phương đi trước giờ quốc tế tại thời điểm đó.
func localOffset(local int64) int64 {
	t := time.Unix(local, 0).UTC()
	return local - time.Date(t.Year(), t.Month(), t.Day(), t.Hour(), t.Minute(), t.Second(), 0, time.Local).Unix()
}

const classesKey = `SOFTWARE\Classes\`

// comServer tìm file chạy bên trong một tác vụ kiểu COM. Chỉ đọc phần của máy, vì phần của người dùng
// thì ai cũng ghi được.
func (p *paths) comServer(class string) string {
	text := func(path, name string) string {
		k, ok := openKey(syscall.HKEY_LOCAL_MACHINE, classesKey+path)
		if !ok {
			return ""
		}
		defer k.close()
		return k.text(name)
	}
	for _, sub := range []string{`InprocServer32`, `LocalServer32`} {
		if path := text(`CLSID\`+class+`\`+sub, ""); path != "" {
			return p.program(path)
		}
	}
	// Lớp nằm trong một dịch vụ.
	if app := text(`CLSID\`+class, "AppID"); app != "" {
		if service := text(`AppID\`+app, "LocalService"); service != "" {
			return p.serviceFile(service)
		}
	}
	// Lớp nằm trong một gói ứng dụng. Bản cũ của gói vẫn còn tên trong danh sách, nên xét từ bản mới nhất.
	index, ok := openKey(syscall.HKEY_LOCAL_MACHINE, classesKey+`PackagedCom\ClassIndex\`+class)
	if !ok {
		return ""
	}
	defer index.close()
	all := index.keys()
	for i := len(all) - 1; i >= 0; i-- {
		root := packageRoot(all[i])
		pkg := `PackagedCom\Package\` + all[i] + `\`
		if root == "" {
			continue
		}
		file := text(pkg+`Class\`+class, "DllPath")
		if k, ok := openKey(syscall.HKEY_LOCAL_MACHINE, classesKey+pkg+`Class\`+class); ok && file == "" {
			file = text(pkg+`Server\`+strconv.Itoa(int(k.number("ServerId"))), "Executable")
			k.close()
		}
		if file != "" {
			return root + `\` + strings.ReplaceAll(file, "/", `\`)
		}
	}
	return ""
}

func packageRoot(full string) string {
	k, ok := openKey(syscall.HKEY_CURRENT_USER, packagesKey+`\`+full)
	if !ok {
		return ""
	}
	defer k.close()
	return k.text("PackageRootFolder")
}

type taskDef struct {
	Info struct {
		Author      string
		Description string
	} `xml:"RegistrationInfo"`
	Triggers struct {
		All []struct {
			XMLName xml.Name
		} `xml:",any"`
	}
	Principals struct {
		Principal []struct {
			UserId   string
			GroupId  string
			RunLevel string
		}
	}
	Settings struct{ Hidden string }
	Actions  struct {
		Exec []struct{ Command, Arguments string }
		COM  []struct{ ClassId, Data string } `xml:"ComHandler"`
	}
}

var triggers = map[string]string{
	"LogonTrigger": "logon", "BootTrigger": "boot", "TimeTrigger": "time", "CalendarTrigger": "time", "IdleTrigger": "idle",
	"EventTrigger": "event", "WnfStateChangeTrigger": "event", "RegistrationTrigger": "event", "SessionStateChangeTrigger": "session",
}

// parseTask đọc phần khai báo của tác vụ. Dữ liệu do chương trình khác viết nên thiếu gì thì bỏ trống.
func parseTask(b []byte, t *model.Task) {
	var d taskDef
	dec := xml.NewDecoder(strings.NewReader(string(b)))
	// Phần đầu ghi UTF-16 nhưng chuỗi đã được đổi sang UTF-8.
	dec.CharsetReader = func(_ string, r io.Reader) (io.Reader, error) { return r, nil }
	if dec.Decode(&d) != nil {
		return
	}
	t.Author, t.About, t.Hidden = resourceText(d.Info.Author), resourceText(d.Info.Description), d.Settings.Hidden == "true"
	seen := map[string]bool{}
	for _, x := range d.Triggers.All {
		kind := triggers[x.XMLName.Local]
		if kind == "" {
			kind = "other"
		}
		if !seen[kind] {
			seen[kind] = true
			t.Triggers = append(t.Triggers, kind)
		}
	}
	if len(d.Principals.Principal) > 0 {
		who := d.Principals.Principal[0]
		t.User, t.Elevated = who.UserId+who.GroupId, who.RunLevel == "HighestAvailable"
	}
	for _, a := range d.Actions.Exec {
		cmd := strings.TrimSpace(a.Command)
		if strings.Contains(cmd, " ") && !strings.HasPrefix(cmd, `"`) {
			cmd = `"` + cmd + `"`
		}
		t.Steps = append(t.Steps, model.Step{Command: strings.TrimSpace(cmd + " " + a.Arguments)})
	}
	for _, a := range d.Actions.COM {
		t.Steps = append(t.Steps, model.Step{Command: strings.TrimSpace("COM " + strings.TrimSpace(a.ClassId) + " " + strings.TrimSpace(a.Data))})
	}
}

// resourceText đổi "$(@%SystemRoot%\system32\x.dll,-100)" thành chữ thật.
func resourceText(s string) string {
	ref, ok := strings.CutPrefix(strings.TrimSpace(s), "$(")
	if !ok || !strings.HasPrefix(ref, "@") {
		return s
	}
	ref = strings.TrimSuffix(ref, ")")
	// Chỉ mở file trong thư mục hệ thống: chuỗi này do tác vụ tự khai, có thể trỏ sang máy khác.
	low := strings.ToLower(ref[1:])
	if !strings.HasPrefix(low, `%systemroot%\`) && !strings.HasPrefix(low, `%windir%\`) || strings.Contains(low, "..") {
		return ""
	}
	buf := make([]uint16, 1024)
	if r, _, _ := procLoadString.Call(uintptr(unsafe.Pointer(wide(ref))), uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)), 0); r != 0 {
		return ""
	}
	return syscall.UTF16ToString(buf)
}
