// Lệnh dong-goi tạo bản phát hành trong thư mục dist: S-ware.exe có biểu tượng, thông tin
// phiên bản và manifest, kèm SHA256SUMS.txt. Chạy ở thư mục gốc của dự án:
//
//	go run ./scripts/dong-goi
package main

import (
	"crypto/sha256"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"

	"github.com/MoanKi-studycode/s-ware/assets"
	"github.com/MoanKi-studycode/s-ware/internal/server"
)

// Go tự ghép file .syso nằm cạnh main.go vào chương trình có đúng hệ điều hành và kiến trúc trong tên.
const sysoPath = "rsrc_windows_amd64.syso"

func main() {
	if err := pack(); err != nil {
		fmt.Fprintln(os.Stderr, "Đóng gói không xong:", err)
		os.Exit(1)
	}
}

func pack() error {
	if _, err := os.Stat("main_windows.go"); err != nil {
		return fmt.Errorf("hãy chạy ở thư mục gốc của dự án: %w", err)
	}
	obj, err := resources(assets.Icon, server.Version)
	if err != nil {
		return err
	}
	if err := os.WriteFile(sysoPath, obj, 0o644); err != nil {
		return err
	}
	// Để lại thì lần build sau có thể mang số phiên bản cũ.
	defer os.Remove(sysoPath)

	if err := os.MkdirAll("dist", 0o755); err != nil {
		return err
	}
	exe := filepath.Join("dist", "S-ware.exe")
	cmd := exec.Command("go", "build", "-trimpath", "-ldflags", "-s -w -H windowsgui", "-o", exe, ".")
	cmd.Env = append(os.Environ(), "GOOS=windows", "GOARCH=amd64", "CGO_ENABLED=0")
	cmd.Stdout, cmd.Stderr = os.Stdout, os.Stderr
	if err := cmd.Run(); err != nil {
		return fmt.Errorf("go build: %w", err)
	}
	b, err := os.ReadFile(exe)
	if err != nil {
		return err
	}
	// Định dạng của sha256sum, để kiểm tra được bằng "sha256sum -c".
	sum := fmt.Sprintf("%x  S-ware.exe\n", sha256.Sum256(b))
	if err := os.WriteFile(filepath.Join("dist", "SHA256SUMS.txt"), []byte(sum), 0o644); err != nil {
		return err
	}
	fmt.Printf("S-ware %s, %d byte\n%s", server.Version, len(b), sum)
	return nil
}
