package win

import (
	"slices"
	"strings"
	"syscall"
	"time"
)

const lxssKey = `Software\Microsoft\Windows\CurrentVersion\Lxss`

// Linux trả về tên các bản Linux đang chạy trong máy ảo WSL của người dùng này. Rỗng nghĩa là đã tắt hết.
func (m *Machine) Linux() ([]string, error) {
	k, ok := openKey(syscall.HKEY_CURRENT_USER, lxssKey)
	if !ok {
		return []string{}, nil
	}
	defer k.close()
	var known []string
	for _, id := range k.keys() {
		if d, ok := openKey(syscall.HKEY_CURRENT_USER, lxssKey+`\`+id); ok {
			known = append(known, d.text("DistributionName"))
			d.close()
		}
	}
	out, err := run(20*time.Second, "wsl.exe", "--list", "--running", "--quiet")
	if err != nil {
		return nil, err
	}
	return runningLinux(string(out), known), nil
}

// runningLinux chỉ nhận dòng trùng với một bản đã cài, vì có phiên bản wsl.exe in cả câu thông báo vào đây.
func runningLinux(out string, known []string) []string {
	list := []string{}
	for line := range strings.Lines(out) {
		if name := strings.TrimSpace(line); name != "" && slices.Contains(known, name) {
			list = append(list, name)
		}
	}
	return list
}

// StopLinux tắt mọi bản Linux và máy ảo WSL. Không cần quyền quản trị, dù phần bộ nhớ của máy ảo thuộc về Windows.
func (m *Machine) StopLinux() error {
	_, err := run(40*time.Second, "wsl.exe", "--shutdown")
	return err
}
