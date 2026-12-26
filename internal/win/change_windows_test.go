package win

import (
	"encoding/hex"
	"errors"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"syscall"
	"testing"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

func TestStartupApprovedStates(t *testing.T) {
	run := slot{name: "x"}
	off, err := run.want(absent, false)
	if err != nil || len(off) != 24 || !strings.HasPrefix(off, "03000000") || strings.HasSuffix(off, "0000000000000000") {
		t.Fatalf("tắt phải ghi 12 byte kèm thời điểm: %q %v", off, err)
	}
	if on, err := run.want(off, true); err != nil || on != "020000000000000000000000" {
		t.Fatalf("%q %v", on, err)
	}
	for _, c := range []struct {
		s    slot
		now  string
		on   bool
		want error
	}{
		{run, absent, true, model.ErrSame},
		{run, off, false, model.ErrSame},
		{slot{store: true}, "02000000", true, model.ErrSame},
		{slot{store: true}, "03000000", true, model.ErrViewOnly},
		{slot{store: true}, "04000000", false, model.ErrViewOnly},
		{slot{store: true}, absent, false, model.ErrGone},
	} {
		if _, err := c.s.want(c.now, c.on); !errors.Is(err, c.want) {
			t.Errorf("%+v: %v", c, err)
		}
	}
	for id, want := range map[string]error{"": model.ErrGone, "user": model.ErrGone, "user|": model.ErrGone, "wmi|x": model.ErrViewOnly, `store|a!..\b`: model.ErrGone, "store|a": model.ErrGone} {
		if _, err := startupSlot(id); !errors.Is(err, want) {
			t.Errorf("%q: %v", id, err)
		}
	}
}

func TestStartupApprovedExitCodes(t *testing.T) {
	for _, want := range []error{nil, model.ErrGone, model.ErrDenied, model.ErrChanged, model.ErrRefused, model.ErrOff, model.ErrSlow} {
		if n, err := readExit(uint32(exitCode(3, want)), 5); !errors.Is(err, want) || n != 3 {
			t.Errorf("%v: được %d %v", want, n, err)
		}
	}
	if _, err := readExit(1, 5); !errors.Is(err, model.ErrSlow) {
		t.Error("bị dừng ngang thì không rõ kết quả, không được coi là chưa làm gì")
	}
	if _, err := readExit(uint32(exitCode(9, nil)), 5); err == nil {
		t.Error("số bước vô lý phải bị từ chối")
	}
	// Tiến trình có quyền cao không nhận việc ở phần của người dùng, vì có thể là tài khoản khác.
	for _, arg := range []string{"", "!!", "W10", "W3sia2luZCI6InN0YXJ0dXAiLCJpZCI6InVzZXJ8eCJ9XQ"} {
		if _, err := readExit(uint32(RunJob(arg, "")), 5); !errors.Is(err, model.ErrGone) {
			t.Errorf("%q: %v", arg, err)
		}
	}
}

// onCI cho biết test đang chạy trên máy ảo của GitHub, dùng xong là xóa. Các test bên dưới đổi cài đặt
// thật của Windows nên không bao giờ chạy trên máy đang dùng.
func onCI(t *testing.T) *Machine {
	if os.Getenv("GITHUB_ACTIONS") != "true" {
		t.Skip("chỉ chạy trên máy ảo của GitHub")
	}
	if !isElevated() {
		t.Fatal("máy ảo của GitHub phải có quyền quản trị")
	}
	return NewMachine()
}

// tool chạy công cụ có sẵn của Windows, để đối chiếu bằng thứ không phải mã của S-ware.
func tool(t *testing.T, name string, args ...string) string {
	t.Helper()
	out, err := exec.Command(filepath.Join(sysDir, name), args...).CombinedOutput()
	if err != nil {
		t.Fatalf("%s %q: %v\n%s", name, args, err, out)
	}
	return string(out)
}

func reverse(list []model.Change) []model.Change {
	var out []model.Change
	for i := len(list) - 1; i >= 0; i-- {
		c := list[i]
		c.From, c.To = c.To, c.From
		out = append(out, c)
	}
	return out
}

// roundTrip làm một thay đổi, kiểm tra nó có tác dụng, hoàn tác, rồi so nguyên trạng bằng công cụ của Windows.
func roundTrip(t *testing.T, m *Machine, kind, id, to string, look func() string) {
	t.Helper()
	before := look()
	plan, err := m.Plan(kind, id, to)
	if err != nil {
		t.Fatalf("%s %s %s: %v", kind, id, to, err)
	}
	if n, err := m.Apply(plan); err != nil || n != len(plan) {
		t.Fatalf("%s %s %s: %d %v", kind, id, to, n, err)
	}
	if look() == before {
		t.Fatalf("%s %s %s không có tác dụng", kind, id, to)
	}
	if _, err := m.Plan(kind, id, to); !errors.Is(err, model.ErrSame) {
		t.Errorf("%s %s: phải báo đã ở trạng thái này, được %v", kind, id, err)
	}
	if _, err := m.Apply(reverse(plan)); err != nil {
		t.Fatalf("hoàn tác %s %s: %v", kind, id, err)
	}
	if after := look(); after != before {
		t.Errorf("%s %s chưa về nguyên trạng.\ntrước:\n%s\nsau:\n%s", kind, id, before, after)
	}
}

func TestLiveUndoStartup(t *testing.T) {
	m := onCI(t)
	const name = "S-ware test"
	for _, c := range []struct{ hive, id string }{{"HKCU", "user|" + name}, {"HKLM", "machine|" + name}} {
		run := c.hive + `\Software\Microsoft\Windows\CurrentVersion\Run`
		tool(t, "reg.exe", "add", run, "/v", name, "/d", sysDir+`\notepad.exe`, "/f")
		defer tool(t, "reg.exe", "delete", run, "/v", name, "/f")
		root := syscall.Handle(syscall.HKEY_CURRENT_USER)
		if c.hive == "HKLM" {
			root = syscall.HKEY_LOCAL_MACHINE
		}
		look := func() string {
			k, ok := openKey(root, approvedKey+"Run")
			if !ok {
				return "không có khóa"
			}
			defer k.close()
			for _, v := range k.values() {
				if v == name {
					_, b := k.raw(name)
					return hex.EncodeToString(b)
				}
			}
			return "không có khóa" // khóa rỗng và chưa có khóa là như nhau với Windows
		}
		roundTrip(t, m, "startup", c.id, "off", look)
		list, err := m.Startup()
		if err != nil {
			t.Fatal(err)
		}
		found := false
		for _, s := range list {
			found = found || s.ID == c.id && s.Enabled
		}
		if !found {
			t.Errorf("không thấy %s trong danh sách", c.id)
		}
		// Có người đổi sau khi S-ware đọc: phải dừng lại.
		plan, _ := m.Plan("startup", c.id, "off")
		m.Apply([]model.Change{{Kind: "startup", ID: c.id, From: absent, To: "030000000000000000000001"}})
		if _, err := m.Apply(plan); !errors.Is(err, model.ErrChanged) {
			t.Errorf("muốn ErrChanged, được %v", err)
		}
		m.Apply([]model.Change{{Kind: "startup", ID: c.id, From: "030000000000000000000001", To: absent}})
	}
}

func TestLiveUndoTask(t *testing.T) {
	m := onCI(t)
	const name = `\S-ware test`
	tool(t, "schtasks.exe", "/create", "/tn", name, "/tr", sysDir+`\notepad.exe`, "/sc", "once", "/st", "23:59", "/f")
	defer tool(t, "schtasks.exe", "/delete", "/tn", name, "/f")
	look := func() string { return tool(t, "schtasks.exe", "/query", "/tn", name, "/xml") }
	roundTrip(t, m, "task", name, "off", look)
	if _, err := m.Plan("task", `\Không có`, "off"); !errors.Is(err, model.ErrGone) {
		t.Errorf("được %v", err)
	}
	list, err := m.Tasks()
	if err != nil {
		t.Fatal(err)
	}
	for _, x := range list {
		if x.Path == name {
			if len(x.Steps) != 1 || !strings.EqualFold(x.Steps[0].Program, sysDir+`\notepad.exe`) || x.Triggers[0] != "time" {
				t.Errorf("%+v", x)
			}
			return
		}
	}
	t.Error("không thấy tác vụ vừa tạo")
}

func TestLiveUndoService(t *testing.T) {
	m := onCI(t)
	const name = "Spooler"
	// Đổi kiểu khởi động trên một dịch vụ do chính test tạo ra.
	const own = "S-ware-test"
	tool(t, "sc.exe", "create", own, "binPath=", sysDir+`\svchost.exe -k S-ware-test`, "start=", "auto")
	defer tool(t, "sc.exe", "delete", own)
	config := func() string { return tool(t, "reg.exe", "query", `HKLM\SYSTEM\CurrentControlSet\Services\`+own) }
	roundTrip(t, m, "mode", own, "manual", config)
	roundTrip(t, m, "mode", own, "disabled", config)
	for _, from := range []string{"auto", "delayed", "manual", "disabled"} {
		if now, _ := serviceMode(own); now != from {
			if err := setServiceMode(own, from); err != nil {
				t.Fatal(err)
			}
		}
		for _, to := range []string{"auto", "delayed", "manual", "disabled"} {
			if from == to {
				continue
			}
			plan, err := m.Plan("mode", own, to)
			if err != nil {
				t.Fatal(from, to, err)
			}
			if _, err := m.Apply(plan); err != nil {
				t.Fatal(from, to, err)
			}
			if now, _ := serviceMode(own); now != to {
				t.Fatalf("muốn %s, được %s", to, now)
			}
			if _, err := m.Apply(reverse(plan)); err != nil {
				t.Fatal(from, to, err)
			}
			if now, _ := serviceMode(own); now != from {
				t.Fatalf("hoàn tác %s: muốn %s, được %s", to, from, now)
			}
		}
	}

	tool(t, "sc.exe", "config", name, "start=", "demand")
	// Spooler thuộc một nhóm khởi động theo thứ tự nên Windows không cho nó chạy trễ.
	late, err := m.Plan("mode", name, "delayed")
	if err != nil {
		t.Fatal(err)
	}
	if _, err := m.Apply(late); !errors.Is(err, model.ErrNoDelay) {
		t.Errorf("muốn ErrNoDelay, được %v", err)
	}
	if now, _ := serviceMode(name); now != "manual" {
		t.Errorf("đổi không được thì phải còn nguyên, được %s", now)
	}
	tool(t, "sc.exe", "config", name, "start=", "auto")
	if s, _ := serviceRun(name); s != "running" {
		if err := setServiceRun(name, "running"); err != nil {
			t.Fatal(err)
		}
	}
	roundTrip(t, m, "run", name, "stopped", func() string { s, _ := serviceRun(name); return s })

	// Dịch vụ đang bị vô hiệu hóa thì Windows không cho chạy, phải nói rõ lý do.
	stop, _ := m.Plan("run", name, "stopped")
	off, _ := m.Plan("mode", name, "disabled")
	m.Apply(append(stop, off...))
	start, err := m.Plan("run", name, "running")
	if err != nil {
		t.Fatal(err)
	}
	if _, err := m.Apply(start); !errors.Is(err, model.ErrOff) {
		t.Errorf("muốn ErrOff, được %v", err)
	}
	if _, err := m.Apply(reverse(append(stop, off...))); err != nil {
		t.Errorf("trả dịch vụ về như cũ: %v", err)
	}
	if deps, err := dependents("RpcSs"); err != nil || len(deps) < 5 {
		t.Errorf("RpcSs phải có nhiều dịch vụ phụ thuộc: %q %v", deps, err)
	}
	if _, err := m.Plan("run", "Khong co dich vu nay", "stopped"); !errors.Is(err, model.ErrGone) {
		t.Errorf("được %v", err)
	}
}

func TestGPULoads(t *testing.T) {
	got := gpuLoads(map[string]float64{
		"pid_12_luid_0x0_0x1_phys_0_eng_0_engtype_3D": 30, "pid_12_luid_0x0_0x1_phys_0_eng_1_engtype_3D": 20, "pid_12_luid_0x0_0x1_phys_0_eng_5_engtype_Compute": 45,
		"pid_7_luid_0x0_0x1_phys_0_eng_0_engtype_Compute": 170, "_Total": 9, "pid_x_engtype_3D": 5,
	})
	if len(got) != 2 || got[12] != 50 || got[7] != 100 {
		t.Fatalf("%v", got)
	}
}

func TestShellEntries(t *testing.T) {
	p := newPaths()
	normal := winDir() + `\explorer.exe`
	for value, want := range map[string]int{"": 0, "explorer.exe": 0, "Explorer.exe,": 0, `"%SystemRoot%\explorer.exe"`: 0, `explorer.exe, C:\x\a.exe`: 1, `C:\x\explorer.exe`: 1} {
		if got := extraShell(p, value, normal); len(got) != want {
			t.Errorf("%q: %q", value, got)
		}
	}
}

func TestLiveAudit(t *testing.T) {
	m := onCI(t)
	const name = "S-ware-hidden"
	const ifeo = `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\s-ware-test.exe`
	look := func() (service, debugger bool) {
		a, err := m.Audit()
		if err != nil {
			t.Fatal(err)
		}
		for _, f := range a.Findings {
			service = service || f.Kind == "service" && f.Name == name
			debugger = debugger || f.Kind == "ifeo" && f.Name == "s-ware-test.exe" && strings.HasSuffix(f.Path, `\notepad.exe`)
		}
		return
	}
	tool(t, "sc.exe", "create", name, "binPath=", sysDir+`\notepad.exe`)
	defer exec.Command(filepath.Join(sysDir, "sc.exe"), "delete", name).Run()
	tool(t, "reg.exe", "add", ifeo, "/v", "Debugger", "/d", sysDir+`\notepad.exe`, "/f")
	defer tool(t, "reg.exe", "delete", ifeo, "/f")
	if service, debugger := look(); service || !debugger {
		t.Fatalf("dịch vụ chưa giấu bị báo: %v, IFEO được thấy: %v", service, debugger)
	}
	// Cách giấu dịch vụ mà mã độc hay dùng: cấm mọi tài khoản hỏi trạng thái.
	tool(t, "sc.exe", "sdset", name, "D:(D;;DCLCWPDTSD;;;IU)(D;;DCLCWPDTSD;;;SU)(D;;DCLCWPDTSD;;;BA)(A;;CCLCSWLOCRRC;;;IU)(A;;CCLCSWRPWPDTLOCRSDRCWDWO;;;BA)(A;;CCLCSWRPWPDTLOCRRC;;;SY)")
	if service, _ := look(); !service {
		t.Error("không thấy dịch vụ bị giấu")
	}
}
