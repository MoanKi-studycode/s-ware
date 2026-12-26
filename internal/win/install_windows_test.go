package win

import (
	"errors"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

func TestLnkCreate(t *testing.T) {
	link := filepath.Join(t.TempDir(), "S-ware thử.lnk")
	exe := filepath.Join(sysDir, "notepad.exe")
	if err := shortcut(link, exe, sysDir); err != nil {
		t.Fatal(err)
	}
	b, err := os.ReadFile(link)
	if err != nil {
		t.Fatal(err)
	}
	if got := lnkTarget(b); !strings.EqualFold(got, exe) {
		t.Errorf("lối tắt trỏ tới %q, muốn %q", got, exe)
	}
}

// Không có quyền quản trị thì không được bắt đầu cài hay gỡ, để không dở dang giữa chừng.
func TestShellInstallNeedsAdmin(t *testing.T) {
	if isElevated() {
		t.Skip("đang chạy bằng quyền quản trị")
	}
	for _, job := range []string{jobInstall, jobUninstall, jobClean} {
		if _, err := readExit(uint32(RunJob(installJob{Dir: `C:\S-ware`}.arg(job), "0.0.0")), 0); !errors.Is(err, model.ErrDenied) {
			t.Errorf("%s: %v", job, err)
		}
	}
}

func TestShellInstallTarget(t *testing.T) {
	for text, want := range map[string]string{
		`E:\Programs`: `E:\Programs\S-ware`, `E:/Programs/`: `E:\Programs\S-ware`, `"D:\a b"`: `D:\a b\S-ware`,
		`E:\`: `E:\S-ware`, `E:\x\s-WARE`: `E:\x\s-WARE`, `E:\a\..\b`: `E:\b\S-ware`,
	} {
		if got, ok := cleanTarget(text); !ok || got != want {
			t.Errorf("%s thành %q, muốn %q", text, got, want)
		}
	}
	for _, text := range []string{"", "E:", `Programs`, `\\may\chung`, `\\?\E:\x`, `E:x\y`, `E:\a:b`, `E:\a*`, `E:\a. \b`, "E:\\a\nb", `E:\` + strings.Repeat("a", 300)} {
		if got, ok := cleanTarget(text); ok {
			t.Errorf("%q phải bị từ chối, lại thành %q", text, got)
		}
	}
	if got := CheckTarget(winDir()); got.Problem != "windows" {
		t.Errorf("cài vào thư mục Windows: %+v", got)
	}
	if got := CheckTarget(programFiles()); got.Weak {
		t.Errorf("Program Files: %+v", got)
	}
}

func TestShellInstallVacant(t *testing.T) {
	dir := t.TempDir()
	if !vacant(dir, false) || !vacant(filepath.Join(dir, "chưa có"), false) {
		t.Error("thư mục trống hoặc chưa có thì phải cài được")
	}
	os.WriteFile(filepath.Join(dir, exeName), nil, 0o644)
	if vacant(dir, false) || !vacant(dir, true) {
		t.Error("S-ware.exe có sẵn chỉ được chấp nhận ở nơi đã cài")
	}
	os.WriteFile(filepath.Join(dir, "version.dll"), nil, 0o644)
	if vacant(dir, true) {
		t.Error("DLL đặt sẵn cạnh S-ware phải bị từ chối")
	}
}

// TestLiveInstall cài, chuyển chỗ rồi gỡ thật, nên chỉ chạy trên máy ảo của GitHub.
func TestLiveInstall(t *testing.T) {
	if os.Getenv("GITHUB_ACTIONS") != "true" || !isElevated() {
		t.Skip("chỉ chạy trên máy ảo của GitHub")
	}
	run := func(arg, version string) {
		t.Helper()
		if _, err := readExit(uint32(RunJob(arg, version)), 0); err != nil {
			t.Fatal(err)
		}
	}
	gone := func(paths ...string) {
		t.Helper()
		for _, path := range paths {
			if _, err := os.Stat(path); !errors.Is(err, os.ErrNotExist) {
				t.Errorf("còn sót %s", path)
			}
		}
	}
	const outer = `C:\S-ware-thu`
	defer os.Remove(outer)
	first, second := CheckTarget("").Dir, outer+`\S-ware`
	for i, dir := range []string{first, first, second} { // cài, cập nhật, chuyển chỗ
		version := "0.0." + string(rune('1'+i))
		run(installJob{Dir: dir, Desktop: i != 1}.arg(jobInstall), version)
		if InstalledVersion() != version || !strings.EqualFold(InstalledDir(), dir) {
			t.Fatalf("Windows ghi %q ở %q", InstalledVersion(), InstalledDir())
		}
		if _, err := os.Stat(desktopLink()); (err == nil) != (i != 1) {
			t.Errorf("lần %d, lối tắt trên màn hình nền: %v", i, err)
		}
		b, err := os.ReadFile(menuLink())
		if exe := filepath.Join(dir, exeName); err != nil || !strings.EqualFold(lnkTarget(b), exe) || uninstallInfo("UninstallString") != `"`+exe+`" --go-bo` {
			t.Errorf("lối tắt %q, lệnh gỡ %q, %v", lnkTarget(b), uninstallInfo("UninstallString"), err)
		}
		// Chỉ Windows và quản trị viên được ghi, và không có quyền nào lấy từ thư mục mẹ.
		acl, err := exec.Command(filepath.Join(sysDir, "icacls.exe"), dir).Output()
		if text := string(acl); err != nil || strings.Contains(text, "(I)") || strings.Count(text, ":(OI)(CI)") != 3 || strings.Count(text, "(F)") != 2 || strings.Count(text, "(RX)") != 1 {
			t.Errorf("quyền của %s: %v\n%s", dir, err, acl)
		}
	}
	gone(first)
	run(installJob{}.arg(jobUninstall), "")
	gone(second, menuLink(), desktopLink())
	if InstalledVersion() != "" {
		t.Error("vẫn còn trong danh sách ứng dụng của Windows")
	}
}
