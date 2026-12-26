package win

import (
	"context"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strings"
	"syscall"
	"testing"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// Các test ở đây chỉ tạo và xóa file trong thư mục tạm của riêng chúng.

func put(t *testing.T, path, text string, age time.Duration) {
	t.Helper()
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, []byte(text), 0o600); err != nil {
		t.Fatal(err)
	}
	backdate(t, path, age)
}

// backdate đổi cả ngày tạo lẫn ngày sửa. Go chỉ có sẵn hàm đổi ngày sửa.
func backdate(t *testing.T, path string, age time.Duration) {
	t.Helper()
	const writeAttributes, backup = 0x100, 0x02000000
	h, err := syscall.CreateFile(wide(path), writeAttributes, 7, nil, syscall.OPEN_EXISTING, backup, 0)
	if err != nil {
		t.Fatal(err)
	}
	defer syscall.CloseHandle(h)
	ft := syscall.NsecToFiletime(time.Now().Add(-age).UnixNano())
	if err := syscall.SetFileTime(h, &ft, &ft, &ft); err != nil {
		t.Fatal(err)
	}
}

func there(path string) bool { _, err := os.Lstat(path); return err == nil }

func TestSweep(t *testing.T) {
	top := t.TempDir()
	dir, outside := filepath.Join(top, "tam"), filepath.Join(top, "tai-lieu")
	const old = 30 * day
	at := func(p string) string { return filepath.Join(dir, p) }
	put(t, filepath.Join(outside, "luan-van.docx"), "quý", old)
	put(t, at("cu.tmp"), "12345", old)
	put(t, at("moi.tmp"), "x", time.Hour)
	put(t, at(`cu\a\b.txt`), "123", old)
	put(t, at(`lan\cu.txt`), "x", old)
	put(t, at(`lan\moi.txt`), "x", time.Hour) // chương trình chạy từ đây vẫn đang ghi
	put(t, at(`mo\dang-mo.dll`), "x", old)
	put(t, at(`mo\du-lieu.txt`), "x", old)
	put(t, at(`noi\x.txt`), "x", old)
	for _, d := range []string{`cu\a`, "cu", "lan", "mo", "noi"} {
		backdate(t, at(d), old)
	}
	// Bản giải nén mang ngày sửa cũ, nhưng vừa được tạo hôm nay.
	put(t, at("giai-nen.txt"), "x", 0)
	os.Chtimes(at("giai-nen.txt"), time.Now(), time.Now().Add(-old))
	if out, err := exec.Command(sysDir+`\cmd.exe`, "/c", "mklink", "/J", at(`noi\ra-ngoai`), outside).CombinedOutput(); err != nil {
		t.Fatalf("%v: %s", err, out)
	}
	backdate(t, at("noi"), old)
	if out, err := exec.Command(sysDir+`\cmd.exe`, "/c", "mklink", "/J", at("ra-ngoai"), outside).CombinedOutput(); err != nil {
		t.Fatalf("%v: %s", err, out)
	}
	// Mở kiểu cho phép xóa, như trình duyệt và chương trình viết bằng Go hay làm: Windows sẽ không tự chặn việc xóa.
	h, err := syscall.CreateFile(wide(at(`mo\dang-mo.dll`)), syscall.GENERIC_READ, 7, nil, syscall.OPEN_EXISTING, 0, 0)
	if err != nil {
		t.Fatal(err)
	}
	defer syscall.CloseHandle(h)

	freed, err := sweep(context.Background(), dump{kind: "temp", dir: dir, age: tempAge})
	if err != nil || freed != 8 {
		t.Errorf("đã xóa %d byte, cần 8 (%v)", freed, err)
	}
	for _, p := range []string{"cu.tmp", "cu"} {
		if there(at(p)) {
			t.Errorf("còn sót %s", p)
		}
	}
	for _, p := range []string{at("moi.tmp"), at(`lan\cu.txt`), at(`lan\moi.txt`), at(`mo\dang-mo.dll`), at(`mo\du-lieu.txt`), at(`noi\x.txt`), at("giai-nen.txt"),
		filepath.Join(outside, "luan-van.docx"), dir} {
		if !there(p) {
			t.Errorf("xóa nhầm %s", p)
		}
	}
	// Chính thư mục gốc là điểm nối thì không vào.
	if freed, _ := sweep(context.Background(), dump{kind: "temp", dir: at("ra-ngoai")}); freed != 0 || !there(filepath.Join(outside, "luan-van.docx")) {
		t.Error("đi theo điểm nối ra ngoài")
	}
	stopped, cancel := context.WithCancel(context.Background())
	cancel()
	if _, err := sweep(stopped, dump{kind: "temp", dir: dir}); err == nil || !there(at("moi.tmp")) {
		t.Error("đã bấm ngừng mà vẫn xóa")
	}
}

func TestSweepPlaces(t *testing.T) {
	local := t.TempDir()
	for _, p := range []string{`Google\Chrome\User Data\Default`, `Google\Chrome\User Data\Profile 1`, `Mozilla\Firefox\Profiles\a.default`} {
		if err := os.MkdirAll(filepath.Join(local, p), 0o700); err != nil {
			t.Fatal(err)
		}
	}
	list := dumps(local, "")
	for _, d := range list {
		low := strings.ToLower(d.dir)
		if !strings.HasPrefix(d.dir, local+`\`) || strings.HasSuffix(low, "user data") || strings.HasSuffix(low, "default") || strings.HasSuffix(low, "profile 1") {
			t.Errorf("chỗ này quá rộng: %s", d.dir)
		}
		if d.age == 0 && d.exe == "" {
			t.Errorf("%s không có điều kiện nào để giữ file đang dùng", d.dir)
		}
	}
	if !slices.ContainsFunc(list, func(d dump) bool {
		return d.exe == "chrome.exe" && strings.HasSuffix(d.dir, `Profile 1\Cache\Cache_Data`)
	}) {
		t.Error("thiếu bộ nhớ đệm của hồ sơ thứ hai")
	}
	if len(dumps("", "")) != 0 {
		t.Error("Windows không cho biết thư mục thì không được đoán")
	}
}

func TestHuntFiles(t *testing.T) {
	dir := t.TempDir()
	self, err := os.ReadFile(os.Args[0])
	if err != nil {
		t.Fatal(err)
	}
	program := string(self[:min(len(self), 4096)]) // phần đầu của một file chạy thật
	for path, text := range map[string]string{
		"x.exe": "MZ", `con\y.exe`: "MZ", `con\sau\z.exe`: "MZ", "anh.jpg": program, "that.jpg": "MZ chỉ là chữ", "ghi.txt": "chào", "hoadon.pdf.js": "x", "ban-dung.js": "x",
		"Setup-1.1.0.tmp": program, "kho.dat": program, // bộ cài thật hay làm vậy
	} {
		put(t, filepath.Join(dir, path), text, 0)
	}
	hide := wide(filepath.Join(dir, `con\y.exe`))
	if err := syscall.SetFileAttributes(hide, syscall.FILE_ATTRIBUTE_HIDDEN); err != nil {
		t.Fatal(err)
	}
	got := map[string]model.Stray{}
	n := 0
	if err := huntIn(context.Background(), spot{dir, 2, true, true}, func(x model.Stray) { got[x.Path[len(dir)+1:]] = x }, func() { n++ }); err != nil {
		t.Fatal(err)
	}
	if len(got) != 4 || n != 9 {
		t.Errorf("thấy %d file trong %d file đã xem: %+v", len(got), n, got)
	}
	if x := got["x.exe"]; !x.Lair || x.Hidden || x.Posing {
		t.Errorf("x.exe: %+v", x)
	}
	if x := got[`con\y.exe`]; x.Lair || !x.Hidden {
		t.Errorf("y.exe: %+v", x)
	}
	if x := got["anh.jpg"]; !x.Posing {
		t.Errorf("chương trình đội lốt ảnh: %+v", x)
	}
}

// Windows phải báo ngay khi có mục được thêm, cho cả ba loại. Đổi cài đặt thật nên chỉ chạy trên máy ảo của GitHub.
func TestLiveAutoruns(t *testing.T) {
	m := onCI(t)
	time.Sleep(3 * time.Second) // chờ luồng canh đăng ký xong
	const name = "S-ware canh"
	run := `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
	for _, c := range []struct {
		kind     string
		add, del []string
	}{
		{"startup", []string{"reg.exe", "add", run, "/v", name, "/d", "notepad.exe", "/f"}, []string{"reg.exe", "delete", run, "/v", name, "/f"}},
		{"service", []string{"sc.exe", "create", "SwareCanh", "binPath=", sysDir + `\notepad.exe`, "start=", "demand"}, []string{"sc.exe", "delete", "SwareCanh"}},
		{"task", []string{"schtasks.exe", "/create", "/tn", name, "/tr", "notepad.exe", "/sc", "once", "/st", "23:59", "/f"}, []string{"schtasks.exe", "/delete", "/tn", name, "/f"}},
	} {
		tool(t, c.add[0], c.add[1:]...)
		defer tool(t, c.del[0], c.del[1:]...)
		for end := time.After(20 * time.Second); ; {
			var got string
			select {
			case got = <-m.Autoruns():
			case <-end:
				t.Errorf("thêm %s mà Windows không báo", c.kind)
				got = c.kind
			}
			if got == c.kind { // Windows của máy ảo cũng tự đổi loại khác trong lúc này
				break
			}
		}
	}
}

func TestLiveTrash(t *testing.T) {
	m := onCI(t)
	path := filepath.Join(t.TempDir(), "la.exe")
	put(t, path, "nội dung", 0)
	st, _ := os.Stat(path)
	x := model.Stray{Path: path, File: &model.FileInfo{Size: st.Size(), Modified: st.ModTime().UnixMilli()}}
	changed := x
	changed.File = &model.FileInfo{Size: 1, Modified: x.File.Modified}
	if err := m.Trash(changed); err != model.ErrChanged || !there(path) {
		t.Errorf("file đã đổi từ lúc quét thì phải để yên: %v", err)
	}
	before, _ := binSize()
	if err := m.Trash(x); err != nil || there(path) {
		t.Fatalf("%v", err)
	}
	after, _ := binSize()
	if after <= before {
		t.Error("file phải nằm trong Thùng rác để còn lấy lại được")
	}
	if freed, err := m.Clean(context.Background(), []string{"bin"}); err != nil || freed == 0 {
		t.Errorf("dọn Thùng rác: %d %v", freed, err)
	}
	if left, _ := binSize(); left != 0 {
		t.Errorf("Thùng rác còn %d byte", left)
	}
}
