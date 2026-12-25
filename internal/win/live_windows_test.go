package win

import (
	"errors"
	"os"
	"os/exec"
	"strings"
	"syscall"
	"testing"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// Các test tên TestLive đọc máy thật và dừng một tiến trình do chính test tạo ra.

func TestMain(m *testing.M) {
	if os.Getenv("SWARE_TEST_CHILD") != "" {
		if dll := os.Getenv("SWARE_TEST_DLL"); dll != "" {
			syscall.LoadLibrary(dll)
		}
		time.Sleep(time.Minute)
		return
	}
	os.Exit(m.Run())
}

func find(t *testing.T, m *Machine, pid int) *model.Proc {
	t.Helper()
	s, err := m.Sample()
	if err != nil {
		t.Fatal(err)
	}
	for i := range s.Procs {
		if s.Procs[i].ID.PID == uint32(pid) {
			return &s.Procs[i]
		}
	}
	return nil
}

func TestLiveSample(t *testing.T) {
	if windowsNT == "" {
		t.Fatal(`không tìm được thư mục Windows qua \SystemRoot`)
	}
	m := NewMachine()
	self := find(t, m, os.Getpid())
	exe, _ := os.Executable()
	if self == nil || !strings.EqualFold(self.Path, exe) || self.System || !self.Locked || self.Mem == 0 {
		t.Fatalf("đọc sai chính mình: %+v, muốn %s", self, exe)
	}
	if m.out.CPUTotal <= 0 || m.out.CPUIdle > m.out.CPUTotal || m.out.MemUsed == 0 || m.out.MemUsed >= m.out.MemTotal {
		t.Fatalf("số liệu máy không hợp lý: CPU %v/%v, RAM %v/%v", m.out.CPUIdle, m.out.CPUTotal, m.out.MemUsed, m.out.MemTotal)
	}
	core := 0
	for _, p := range m.out.Procs {
		if name := strings.ToLower(p.Name); name == "lsass.exe" || name == "csrss.exe" || name == "services.exe" {
			core++
			if !p.System || !p.Locked {
				t.Errorf("tiến trình lõi không được nhận ra: %+v", p)
			}
		}
	}
	if core < 3 {
		t.Errorf("chỉ thấy %d tiến trình lõi", core)
	}
}

// TestLiveIdentity chỉ đọc: chữ ký, dịch vụ, mục khởi động và phần cứng của máy đang chạy test.
func TestLiveIdentity(t *testing.T) {
	kernel := inspect(windowsNT+`\System32\kernel32.dll`, nil)
	if kernel.Sig.State != model.SigValid || !kernel.Sig.Microsoft {
		t.Errorf("kernel32.dll phải được nhận là của Microsoft: %+v", kernel)
	}
	exe, _ := os.Executable()
	if self := inspect(drivesNow().nt(exe), nil); self.Sig.State != model.SigNone || self.Sig.Microsoft {
		t.Errorf("chương trình test không có chữ ký: %+v", self)
	}
	m := NewMachine()
	list, err := m.Services()
	if err != nil {
		t.Fatal(err)
	}
	found := false
	for _, s := range list {
		if s.Name == "RpcSs" {
			found = s.State == "running" && s.System && strings.EqualFold(s.Path, sysDir+`\rpcss.dll`)
		}
	}
	if !found || len(list) < 50 {
		t.Errorf("đọc %d dịch vụ, RpcSs đúng: %v", len(list), found)
	}
	if _, err := m.Startup(); err != nil {
		t.Error(err)
	}
	find(t, m, os.Getpid())
	if m.out.HW.CPU == "" || m.out.HW.Cores == 0 || len(m.out.Cores) == 0 || m.out.Commit == 0 || m.out.Uptime == 0 {
		t.Errorf("thiếu thông tin phần cứng: %+v", m.out.HW)
	}
}

func TestLiveActions(t *testing.T) {
	cmd := exec.Command(os.Args[0])
	cmd.Env = append(os.Environ(), "SWARE_TEST_CHILD=1")
	if err := cmd.Start(); err != nil {
		t.Fatal(err)
	}
	defer cmd.Process.Kill()
	time.Sleep(300 * time.Millisecond)

	m := NewMachine()
	pid := cmd.Process.Pid
	child := find(t, m, pid)
	if child == nil || child.Suspended {
		t.Fatalf("không thấy tiến trình con đang chạy: %+v", child)
	}
	id := child.ID
	stale := model.ID{PID: id.PID, Start: id.Start - 1}
	for _, do := range []func(model.ID) error{m.Stop, m.Suspend, m.Resume} {
		if err := do(stale); !errors.Is(err, model.ErrGone) {
			t.Fatalf("PID đúng nhưng thời điểm tạo sai phải bị từ chối, được %v", err)
		}
	}
	if err := m.Stop(find(t, m, os.Getpid()).ID); !errors.Is(err, model.ErrLocked) {
		t.Fatalf("không được tự dừng mình, được %v", err)
	}
	if err := m.Suspend(id); err != nil {
		t.Fatal(err)
	}
	time.Sleep(100 * time.Millisecond)
	if p := find(t, m, pid); p == nil || !p.Suspended {
		t.Fatalf("chưa thấy trạng thái tạm dừng: %+v", p)
	}
	if err := m.Resume(id); err != nil {
		t.Fatal(err)
	}
	time.Sleep(100 * time.Millisecond)
	if p := find(t, m, pid); p == nil || p.Suspended {
		t.Fatalf("chưa chạy tiếp: %+v", p)
	}
	if err := m.Stop(id); err != nil {
		t.Fatal(err)
	}
	cmd.Wait()
	if err := m.Stop(id); !errors.Is(err, model.ErrGone) {
		t.Fatalf("đã dừng rồi thì phải báo ErrGone, được %v", err)
	}
}
