package win

import (
	"errors"
	"os"
	"path/filepath"
	"strings"
	"syscall"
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
	for _, job := range []string{jobInstall, jobUninstall} {
		if _, err := readExit(uint32(RunJob(job, "0.0.0")), 0); !errors.Is(err, model.ErrDenied) {
			t.Errorf("%s: %v", job, err)
		}
	}
}

// TestLiveInstall cài rồi gỡ thật, nên chỉ chạy trên máy ảo của GitHub.
func TestLiveInstall(t *testing.T) {
	if os.Getenv("GITHUB_ACTIONS") != "true" || !isElevated() {
		t.Skip("chỉ chạy trên máy ảo của GitHub")
	}
	for _, version := range []string{"0.0.1", "0.0.2"} { // lần hai là cập nhật
		if _, err := readExit(uint32(RunJob(jobInstall, version)), 0); err != nil {
			t.Fatal(err)
		}
		if InstalledVersion() != version {
			t.Fatalf("Windows ghi phiên bản %q", InstalledVersion())
		}
	}
	exe := filepath.Join(InstallDir(), exeName)
	k, _ := openKey(syscall.HKEY_LOCAL_MACHINE, uninstallKey)
	if got := k.text("UninstallString"); got != `"`+exe+`" --go-bo` {
		t.Errorf("lệnh gỡ: %q", got)
	}
	k.close()
	b, err := os.ReadFile(shortcutPath())
	if err != nil || !strings.EqualFold(lnkTarget(b), exe) {
		t.Errorf("lối tắt: %v %q", err, lnkTarget(b))
	}
	if _, err := readExit(uint32(RunJob(jobUninstall, "")), 0); err != nil {
		t.Fatal(err)
	}
	for _, path := range []string{InstallDir(), shortcutPath()} {
		if _, err := os.Stat(path); !errors.Is(err, os.ErrNotExist) {
			t.Errorf("gỡ rồi mà còn %s", path)
		}
	}
	if InstalledVersion() != "" {
		t.Error("vẫn còn trong danh sách ứng dụng của Windows")
	}
}
