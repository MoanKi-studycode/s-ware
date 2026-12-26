// Lệnh dong-goi tạo bản phát hành trong thư mục dist: S-ware.exe chạy ngay và S-ware-Setup.exe để cài, có
// biểu tượng, thông tin phiên bản và manifest, kèm SHA256SUMS.txt. Chạy ở thư mục gốc của dự án:
//
//	go run ./scripts/dong-goi
//	go run ./scripts/dong-goi -tag v0.1.0-rc.1
package main

import (
	"crypto/sha256"
	"flag"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"strings"

	"github.com/MoanKi-studycode/s-ware/assets"
	"github.com/MoanKi-studycode/s-ware/internal/server"
)

// Go tự ghép file .syso nằm cạnh main.go vào chương trình có đúng hệ điều hành và kiến trúc trong tên.
const sysoPath = "rsrc_windows_amd64.syso"

func main() {
	tag := flag.String("tag", "", "tag phát hành, phải khớp số phiên bản trong mã")
	flag.Parse()
	version, err := versionFor(*tag, server.Version)
	if err == nil {
		err = pack(version)
	}
	if err != nil {
		fmt.Fprintln(os.Stderr, "Đóng gói không xong:", err)
		os.Exit(1)
	}
}

var candidate = regexp.MustCompile(`^-rc\.[1-9][0-9]*$`)

// versionFor đổi tag thành số phiên bản. Tag sai thì dừng, để không phát hành bản mang số khác với mã.
func versionFor(tag, code string) (string, error) {
	if tag == "" || tag == "v"+code {
		return code, nil
	}
	if rest, ok := strings.CutPrefix(tag, "v"+code); ok && candidate.MatchString(rest) {
		return tag[1:], nil
	}
	return "", fmt.Errorf("tag %q không khớp phiên bản %s trong mã", tag, code)
}

func pack(version string) error {
	if _, err := os.Stat("main_windows.go"); err != nil {
		return fmt.Errorf("hãy chạy ở thư mục gốc của dự án: %w", err)
	}
	if err := os.MkdirAll("dist", 0o755); err != nil {
		return err
	}
	var sums string
	for _, file := range []struct{ name, setup string }{{"S-ware.exe", ""}, {"S-ware-Setup.exe", "1"}} {
		b, err := build(version, file.name, file.setup)
		if err != nil {
			return err
		}
		// Định dạng của sha256sum, để kiểm tra được bằng "sha256sum -c".
		sums += fmt.Sprintf("%x  %s\n", sha256.Sum256(b), file.name)
	}
	if err := os.WriteFile(filepath.Join("dist", "SHA256SUMS.txt"), []byte(sums), 0o644); err != nil {
		return err
	}
	fmt.Printf("S-ware %s\n%s", version, sums)
	return nil
}

// build tạo một file trong dist. Bản cài đặt là cùng một chương trình, chỉ khác là mở lên thì tự cài.
func build(version, name, setup string) ([]byte, error) {
	obj, err := resources(assets.Icon, version, name)
	if err != nil {
		return nil, err
	}
	if err := os.WriteFile(sysoPath, obj, 0o644); err != nil {
		return nil, err
	}
	// Để lại thì lần build sau có thể mang số phiên bản cũ.
	defer os.Remove(sysoPath)

	exe := filepath.Join("dist", name)
	cmd := exec.Command("go", "build", "-trimpath", "-ldflags",
		"-s -w -H windowsgui -X main.setup="+setup+" -X github.com/MoanKi-studycode/s-ware/internal/server.Version="+version, "-o", exe, ".")
	cmd.Env = append(os.Environ(), "GOOS=windows", "GOARCH=amd64", "CGO_ENABLED=0")
	cmd.Stdout, cmd.Stderr = os.Stdout, os.Stderr
	if err := cmd.Run(); err != nil {
		return nil, fmt.Errorf("go build: %w", err)
	}
	return os.ReadFile(exe)
}
