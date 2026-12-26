package engine

import (
	"crypto/sha256"
	"encoding/hex"
	"fmt"
	"regexp"
	"strings"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// Ngưỡng của tổng điểm.
const (
	Suspicious = 35
	Dangerous  = 70
)

// Rule là một dấu hiệu. Câu chữ hiện cho người dùng nằm trong web/app.js, theo Key.
type Rule struct {
	Key    string
	Points int
	Hard   bool // bằng chứng mà việc bấm "tin cậy" không xóa được
}

// Rules xếp cùng thứ tự với bảng điểm trong README; test đối chiếu hai bên với nhau.
var Rules = []Rule{
	{"unsigned", 10, false},
	{"temp", 15, false},
	{"replaced", 20, false},
	{"relay", 20, false},
	{"busy", 25, false},
	{"lair", 25, false},
	{"stash", 25, false},
	{"dodge", 30, false},
	{"com", 30, false},
	{"sideload", 30, false},
	{"proxy", 40, false},
	{"fetch", 45, false},
	{"weakened", 50, false},
	{"hijack", 50, false},
	{"trick", 50, false},
	{"driver", 50, true},
	{"pasted", 60, false},
	{"posing", 60, false},
	{"concealed", 60, true},
	{"broken", 70, true},
	{"swapped", 70, true},
	{"fake", 80, true},
}

func sign(key, detail string) model.Sign {
	for _, r := range Rules {
		if r.Key == key {
			return model.Sign{Key: key, Points: r.Points, Hard: r.Hard, Detail: Clean(short(detail))}
		}
	}
	panic("luật không có trong bảng: " + key)
}

func short(s string) string {
	const most = 300
	if r := []rune(s); len(r) > most {
		return string(r[:most]) + "..."
	}
	return s
}

// Judge cộng điểm. Mục được người dùng tin cậy chỉ còn tính các dấu hiệu cứng. Không có dấu hiệu nào
// thì trả về nil.
func Judge(key string, signs []model.Sign, trusted func(string) bool) *model.Risk {
	if len(signs) == 0 {
		return nil
	}
	sum := sha256.Sum256([]byte(key))
	r := &model.Risk{Key: hex.EncodeToString(sum[:16]), Signs: signs}
	r.Trusted = trusted != nil && trusted(r.Key)
	for _, s := range signs {
		if s.Hard || !r.Trusted {
			r.Score += s.Points
		}
	}
	r.Score = min(r.Score, 100)
	switch {
	case r.Score >= Dangerous:
		r.Level = "danger"
	case r.Score >= Suspicious:
		r.Level = "warn"
	}
	return r
}

// fileKey gắn việc tin cậy với đúng nội dung file: file bị thay thì phải tin lại từ đầu.
func fileKey(path string, f *model.FileInfo) string {
	if f == nil {
		return strings.ToLower(path)
	}
	return fmt.Sprintf("%s|%d|%d", strings.ToLower(path), f.Size, f.Modified)
}

func genuine(system bool, f *model.FileInfo) bool {
	return system && f != nil && f.Sig.State == model.SigValid && f.Sig.Microsoft
}

// ---- Dấu hiệu của file ----

// systemNames chỉ gồm các tên đặc trưng của Windows mà phần mềm khác không có lý do gì để dùng.
var systemNames = names("svchost.exe csrss.exe smss.exe wininit.exe winlogon.exe lsass.exe lsaiso.exe dwm.exe conhost.exe sihost.exe " +
	"taskhostw.exe runtimebroker.exe spoolsv.exe ctfmon.exe fontdrvhost.exe dllhost.exe rundll32.exe regsvr32.exe explorer.exe services.exe " +
	"searchindexer.exe audiodg.exe wudfhost.exe werfault.exe taskmgr.exe userinit.exe wmiprvse.exe msmpeng.exe securityhealthservice.exe")

// sharers là phần mềm trả tiền để dùng đường mạng của bạn. Chúng có chữ ký hợp lệ, nhưng kẻ xấu hay lén cài
// vào máy người khác để lấy tiền. Người dùng tự cài thì bấm tin cậy.
var sharers = []string{"honeygain", "pawns-cli", "iproyal", "earnapp", "packetstream", "peer2profit", "traffmonetizer", "repocket", "proxyrack", "infatica", "digitalpulse"}

// Đuôi tài liệu nằm ngay trước đuôi chạy được, như "hoadon.pdf.exe".
var doubled = regexp.MustCompile(`(?i)\.(pdf|docx?|xlsx?|pptx?|jpe?g|png|gif|txt|mp[34]|zip|rar)\s*\.(exe|scr|com|pif|bat|cmd|js|vbs)$`)

// turned là các ký tự làm chữ hiện theo chiều ngược lại.
const turned = "\u202a\u202b\u202c\u202d\u202e\u2066\u2067\u2068\u2069\u200e\u200f"

func fileSigns(path string, f *model.FileInfo) []model.Sign {
	var out []model.Sign
	name, low := path[strings.LastIndexByte(path, '\\')+1:], strings.ToLower(path)
	if strings.ContainsAny(name, turned) || doubled.MatchString(name) {
		out = append(out, sign("trick", name))
	}
	for _, s := range sharers {
		if strings.HasPrefix(strings.ToLower(name), s) {
			out = append(out, sign("proxy", name))
			break
		}
	}
	if f == nil {
		return out
	}
	official := f.Sig.State == model.SigValid && f.Sig.Microsoft
	switch f.Sig.State {
	case model.SigNone, model.SigUntrusted:
		out = append(out, sign("unsigned", path))
	case model.SigBroken:
		out = append(out, sign("broken", path))
	}
	if !official && f.Sig.State != model.SigUnknown && systemNames[strings.ToLower(name)] {
		out = append(out, sign("fake", path))
	}
	if !official {
		for _, dir := range []string{`\appdata\local\temp\`, `\windows\temp\`, `\downloads\`, `\users\public\`, `\$recycle.bin\`} {
			if strings.Contains(low, dir) {
				out = append(out, sign("temp", path))
				break
			}
		}
	}
	return out
}

// StrayRisk xét một file tìm thấy khi quét ổ đĩa. Không kiểm tra được chữ ký thì chỉ tính những gì tự thấy ở tên và nội dung.
func StrayRisk(x *model.Stray, trusted func(string) bool) {
	signs := fileSigns(x.Path, x.File)
	if x.Posing {
		signs = append(signs, sign("posing", x.Path))
	}
	if f := x.File; f != nil && f.Sig.State != model.SigValid && f.Sig.State != model.SigUnknown {
		if x.Lair {
			signs = append(signs, sign("lair", x.Path))
		}
		if x.Hidden {
			signs = append(signs, sign("stash", x.Path))
		}
	}
	x.Risk = Judge("file|"+fileKey(x.Path, x.File), signs, trusted)
}

// ---- Dấu hiệu của dòng lệnh ----

var (
	runners = regexp.MustCompile(`(?i)\b(powershell|pwsh|mshta|cmd|curl|certutil|bitsadmin|msiexec|rundll32|regsvr32|wscript|cscript|conhost|forfiles|wmic|ssh|finger|hh)(\.exe)?\b`)
	fetches = regexp.MustCompile(`(?i)https?:|\b(iwr|irm|curl|wget|invoke-webrequest|invoke-restmethod|downloadstring|downloadfile|downloaddata|start-bitstransfer|frombase64string|net\.webclient)\b|\s[-/]e(n|nc|nco|ncod|ncode|ncoded|ncodedc\w*|c)?\s+[a-z0-9+/=]{20,}`)
	// Ký tự chèn vào giữa chữ để che lệnh, shell bỏ qua khi chạy.
	stuffing = strings.NewReplacer("^", "", "`", "", `"`, "", "'", "", "+", "")
)

// fetching nhận ra lệnh nhờ công cụ có sẵn của Windows tải mã từ mạng, hoặc giấu nội dung lệnh.
func fetching(cmd string) bool {
	plain := strings.NewReplacer("^", "", "`", "", `"`, "", "'", "").Replace(cmd)
	return runners.MatchString(plain) && (fetches.MatchString(plain) || fetches.MatchString(stuffing.Replace(cmd)))
}

// ---- Dịch vụ, tác vụ, mục khởi động ----

func itemRisk(kind, id, path, cmd string, system bool, f *model.FileInfo, trusted func(string) bool) *model.Risk {
	signs := fileSigns(path, f)
	if fetching(cmd) {
		signs = append(signs, sign("fetch", cmd))
	}
	return Judge(kind+"|"+id+"|"+cmd+"|"+fileKey(path, f), signs, trusted)
}

func ServiceRisk(s *model.Service, trusted func(string) bool) {
	s.Risk = itemRisk("service", s.Name, s.Path, s.Command, s.System, s.File, trusted)
}

func StartupRisk(s *model.Startup, trusted func(string) bool) {
	s.Risk = itemRisk("startup", s.ID, s.Path, s.Command, s.System, s.File, trusted)
}

// TaskRisk xét mọi lệnh của tác vụ và lấy lệnh có điểm cao nhất.
func TaskRisk(t *model.Task, trusted func(string) bool) {
	t.Risk = nil
	for _, s := range t.Steps {
		r := itemRisk("task", t.Path, s.Program, s.Command, s.System, s.File, trusted)
		if r != nil && (t.Risk == nil || r.Score > t.Risk.Score) {
			t.Risk = r
		}
	}
}

// ---- Những chỗ bám khác ----

// Các công cụ mở được ngay ở màn hình đăng nhập. Gắn chương trình khác vào chúng là lối vào máy không
// cần mật khẩu.
var loginTools = names("sethc.exe utilman.exe osk.exe magnify.exe narrator.exe displayswitch.exe atbroker.exe")

// Các chuỗi có trong tên miền của phần mềm bảo mật và Windows Update. Không có tên miền thu thập số
// liệu, vì danh sách chặn quảng cáo hay chặn chúng.
var guardHosts = []string{
	"windowsupdate.com", "update.microsoft.com", "wdcp.microsoft.com", "definitionupdates.microsoft.com", "smartscreen.microsoft.com", "virustotal.com", "malwarebytes.com",
	"kaspersky.com", "bitdefender.com", "eset.com", "avast.com", "avg.com", "avira.com", "norton.com", "symantec.com", "mcafee.com", "trendmicro.com",
	"sophos.com", "f-secure.com", "drweb.com", "bkav.com", "cmccloud.vn", "hybrid-analysis.com", "any.run", "bleepingcomputer.com",
}

// blocked trả về các trang bảo mật bị file hosts chuyển hướng.
func blocked(hosts string) []string {
	var out []string
	for line := range strings.Lines(strings.TrimPrefix(hosts, "\ufeff")) {
		line, _, _ = strings.Cut(line, "#")
		words := strings.Fields(strings.ToLower(line))
		if len(words) < 2 {
			continue
		}
		for _, host := range words[1:] {
			for _, g := range guardHosts {
				if host == g || strings.HasSuffix(host, "."+g) {
					out = append(out, host)
					break
				}
			}
		}
	}
	return out
}

// broad cho biết vùng loại trừ có rộng tới mức mã độc nào cũng núp được không. Loại trừ một thư mục mã
// nguồn cụ thể là việc bình thường của lập trình viên.
func broad(what, value string) bool {
	low := strings.TrimRight(strings.ToLower(strings.TrimSpace(value)), `\*`)
	switch what {
	case "extension":
		return names("exe dll scr com bat cmd ps1 vbs js msi sys")[strings.TrimPrefix(low, ".")]
	case "process":
		name := baseName(low)
		return names("powershell.exe pwsh.exe cmd.exe mshta.exe wscript.exe cscript.exe rundll32.exe regsvr32.exe msiexec.exe svchost.exe explorer.exe")[name]
	}
	if len(low) <= 2 { // cả ổ đĩa
		return true
	}
	parts := strings.Split(low, `\`)
	last := parts[len(parts)-1]
	switch {
	case len(parts) == 2: // ngay dưới gốc ổ đĩa
		return names("windows users programdata temp")[last] || last == "program files" || last == "program files (x86)"
	case len(parts) == 3 && parts[1] == "users":
		return true
	}
	return names("temp appdata roaming local locallow downloads desktop documents system32 syswow64 public")[last]
}

// FindingRisk xét một chỗ bám mà nguồn dữ liệu tìm thấy. Chưa kiểm tra xong chữ ký thì chưa kết luận.
func FindingRisk(f *model.Finding, trusted func(string) bool) {
	var signs []model.Sign
	official := f.File != nil && f.File.Sig.State == model.SigValid && f.File.Sig.Microsoft
	switch f.Kind {
	case "ifeo", "winlogon", "appinit":
		switch {
		case f.Kind == "ifeo" && loginTools[strings.ToLower(f.Name)], f.Via != "":
			signs = append(signs, sign("hijack", f.Value))
		case f.File == nil, official: // Process Explorer thay Task Manager, trình gỡ lỗi của Visual Studio
		case f.File.Sig.State == model.SigValid, f.File.Sig.State == model.SigUnknown:
			signs = append(signs, sign("replaced", f.Value))
		default:
			signs = append(signs, sign("hijack", f.Value))
		}
	case "com":
		if f.File != nil && f.File.Sig.State != model.SigValid && f.File.Sig.State != model.SigUnknown {
			if f.Shadows {
				signs = append(signs, sign("hijack", f.Value))
			} else {
				signs = append(signs, sign("com", f.Value))
			}
		}
	case "path", "extension", "process":
		if broad(f.Kind, f.Value) {
			signs = append(signs, sign("weakened", f.Value))
		}
	case "policy":
		signs = append(signs, sign("weakened", f.Value))
	case "hosts":
		if list := blocked(f.Value); len(list) > 0 {
			signs = append(signs, sign("weakened", strings.Join(list, ", ")))
		}
		f.Value = ""
	case "service":
		// Windows cũng giấu vài dịch vụ của chính nó khỏi tài khoản thường.
		if f.Via != "" || f.File != nil && !genuine(f.System, f.File) {
			signs = append(signs, sign("concealed", f.Where))
		}
	case "task":
		signs = append(signs, sign("concealed", f.Where))
	case "driver":
		if f.File != nil && f.File.Blocked {
			signs = append(signs, sign("driver", f.Path))
		} else if f.File != nil && f.File.Sig.State == model.SigBroken {
			signs = append(signs, sign("broken", f.Path))
		}
	case "run":
		if fetching(f.Value) {
			signs = append(signs, sign("pasted", f.Value))
		}
	}
	if len(signs) > 0 && f.File != nil && f.Path != "" && f.Kind != "driver" {
		for _, s := range fileSigns(f.Path, f.File) {
			if s.Hard || s.Key == "trick" {
				signs = append(signs, s)
			}
		}
	}
	f.Risk = Judge(f.Kind+"|"+f.Where+"|"+f.Name+"|"+f.Value+"|"+fileKey(f.Path, f.File), signs, trusted)
}
