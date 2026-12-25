package engine

import (
	"strings"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// Nhóm của chương trình và dịch vụ.
const (
	CatPending = "pending" // chưa kiểm tra xong chữ ký
	CatUnknown = "unknown" // không ký, chữ ký hỏng hoặc không kiểm tra được
	CatWindows = "windows"
	CatDriver  = "driver"
	CatRemote  = "remote" // phần mềm điều khiển từ xa
	CatApp     = "app"
)

// Công cụ điều khiển từ xa hợp pháp mà kẻ lừa đảo hay nhờ nạn nhân cài. Chữ ký của chúng luôn
// hợp lệ nên phải nhận ra bằng tên file; người dùng tự trả lời "mình có cài nó không".
var remoteTools = []string{
	"anydesk", "teamviewer", "tv_w32", "tv_x64", "ultraviewer", "rustdesk", "screenconnect", "connectwisecontrol",
	"splashtop", "srserver", "srservice", "logmein", "lmiguardian", "parsecd", "supremo", "aeroadmin", "ammyy",
	"dwagent", "dwservice", "remoting_host", "vncserver", "winvnc", "tvnserver", "radmin", "rserver3", "atera",
	"nxservice", "getscreen", "meshagent", "quickassist",
}

// Category xếp nhóm một file. system là file nằm trong thư mục được Windows bảo vệ.
func Category(path string, system bool, f *model.FileInfo) string {
	switch {
	case f == nil:
		return CatPending
	case f.Sig.State != model.SigValid:
		return CatUnknown
	}
	name := strings.ToLower(path[strings.LastIndexByte(path, '\\')+1:])
	for _, tool := range remoteTools {
		if strings.HasPrefix(name, tool) {
			return CatRemote
		}
	}
	switch {
	case strings.Contains(strings.ToLower(path), `\driverstore\filerepository\`):
		return CatDriver
	case f.Sig.Microsoft && system:
		return CatWindows
	}
	return CatApp
}
