package win

import (
	"encoding/asn1"
	"encoding/binary"
	"encoding/hex"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strings"
	"syscall"
	"testing"
	"time"
	"unsafe"
)

// policyWriter dựng chính sách nhị phân theo đúng thứ tự mà Windows dùng.
type policyWriter struct{ b []byte }

func (w *policyWriter) n(list ...uint32) *policyWriter {
	for _, v := range list {
		w.b = binary.LittleEndian.AppendUint32(w.b, v)
	}
	return w
}
func (w *policyWriter) v(v uint64) *policyWriter {
	w.b = binary.LittleEndian.AppendUint64(w.b, v)
	return w
}
func (w *policyWriter) data(b []byte) *policyWriter {
	w.n(uint32(len(b)))
	w.b = append(w.b, b...)
	w.b = append(w.b, make([]byte, (4-len(b)%4)%4)...)
	return w
}
func (w *policyWriter) text(list ...string) *policyWriter {
	for _, s := range list {
		u, _ := syscall.UTF16FromString(s)
		b := make([]byte, 2*(len(u)-1))
		for i := range len(u) - 1 {
			binary.LittleEndian.PutUint16(b[2*i:], u[i])
		}
		w.data(b).n(0)
	}
	return w
}

func ver(a, b, c, d uint64) uint64 { return a<<48 | b<<32 | c<<16 | d }

func samplePolicy() []byte {
	w := &policyWriter{}
	w.n(11)
	w.b = append(w.b, make([]byte, 36)...)
	w.n(0, 5, 4, 2).v(0).n(64)
	w.n(0).text("").v(0).data([]byte{1, 2, 3}) // 0: chặn theo mã băm
	w.n(0).text("cu.sys").v(0).data(nil)       // 1: chặn theo tên, tới bản 2.0
	w.n(2).text("Quat.sys").v(0).data(nil)     // 2: thuộc tính, tới bản 4.6
	w.n(1).text("*").v(0).data(nil)            // 3: cho phép
	w.n(0).text("").v(0).data([]byte{9, 9})    // 4: chặn ở chế độ người dùng, không phải driver
	signer := func(root byte, publisher, oem string, attribs ...uint32) {
		w.n(0).data([]byte{root}).n(0).text("", publisher, oem).n(uint32(len(attribs))).n(attribs...)
	}
	signer(0xa1, "", "", 2)        // chỉ chặn vài file
	signer(0xa2, "Hang Xau", "")   // chặn cả hãng
	signer(0xa3, "", "Cheat Tool") // điều kiện S-ware không kiểm tra được
	signer(0xa4, "", "", 3)        // thuộc tính lạ
	w.n(0, 0)
	w.n(131, 0, 0x800c).n(0).n(4, 0, 0, 1, 0, 2, 0, 3, 0).n(3, 0, 1, 3).n(0, 0, 0).n(0, 0, 0)
	w.n(12, 0, 0x800c).n(0, 0).n(1, 4).n(0, 0, 0).n(0, 0, 0)
	w.n(0, 1).text("PolicyInfo", "Information", "Id").n(3).text("10.0")
	w.n(3).v(0).n(0).v(ver(2, 0, 0, 0)).n(0).v(ver(4, 6, 0, 0)).n(0).v(0).n(0).v(0).n(0)
	w.v(0).v(0).v(0).v(0)
	w.n(4)
	for range 5 {
		w.text("", "", "")
	}
	return w.n(5).b
}

func TestDriverBlocklist(t *testing.T) {
	type raw = asn1.RawValue
	pack := func(v any) []byte { b, _ := asn1.Marshal(v); return b }
	wrap := func(b []byte) raw { return raw{Class: 2, Tag: 0, IsCompound: true, Bytes: b} }
	oid := asn1.ObjectIdentifier{1, 3, 6}
	inner := pack([]any{oid, wrap(pack(samplePolicy()))})
	signed := pack([]any{1, raw{Tag: 17, IsCompound: true}, raw{FullBytes: inner}})
	policy, err := signedContent(pack([]any{oid, wrap(signed)}))
	if err != nil {
		t.Fatal(err)
	}
	list, err := parsePolicy(policy)
	if err != nil {
		t.Fatal(err)
	}
	for name, c := range map[string]struct {
		d    driverFacts
		want bool
	}{
		"mã băm":                 {driverFacts{hashes: []string{"ff", "010203"}}, true},
		"tên cũ":                 {driverFacts{original: "CU.SYS", version: ver(1, 9, 0, 0)}, true},
		"tên cũ, bản đã sửa":     {driverFacts{original: "cu.sys", version: ver(2, 0, 0, 1)}, false},
		"hãng và file":           {driverFacts{certs: []string{"00", "a1"}, original: "quat.sys", version: ver(4, 6, 0, 0)}, true},
		"đúng hãng, bản đã sửa":  {driverFacts{certs: []string{"a1"}, original: "quat.sys", version: ver(4, 7, 0, 0)}, false},
		"đúng hãng, file khác":   {driverFacts{certs: []string{"a1"}, original: "chuot.sys"}, false},
		"trùng tên, khác hãng":   {driverFacts{certs: []string{"b1"}, original: "quat.sys"}, false},
		"cả hãng":                {driverFacts{certs: []string{"a2"}, signer: "Hang Xau"}, true},
		"cùng nơi cấp chứng chỉ": {driverFacts{certs: []string{"a2"}, signer: "Hang Tot"}, false},
		"điều kiện lạ":           {driverFacts{certs: []string{"a3"}}, false},
		"thuộc tính lạ":          {driverFacts{certs: []string{"a4"}, original: "gi-cung-duoc.sys"}, false},
		"luật không cho driver":  {driverFacts{hashes: []string{"0909"}}, false},
		"không có thông tin":     {driverFacts{}, false},
	} {
		if got := list.blocks(&c.d); got != c.want {
			t.Errorf("%s: được %v", name, got)
		}
	}
	for n := 0; n < len(policy)-4; n += 4 { // bị cắt cụt ở bất kỳ đâu cũng phải từ chối, không được sập
		if _, err := parsePolicy(policy[:n]); err == nil {
			t.Fatalf("chấp nhận dữ liệu cụt ở byte %d", n)
		}
	}
}

// Danh sách thật trên máy: chỉ đọc một file của Windows.
func TestDriverBlocklistInstalled(t *testing.T) {
	if _, err := os.Stat(sysDir + `\CodeIntegrity\driversipolicy.p7b`); err != nil {
		t.Skip("máy này không có danh sách chặn")
	}
	if l := microsoftBlocklist(); l == nil || len(l.hashes) < 100 || len(l.signers) < 10 {
		t.Fatal("không đọc được danh sách chặn của Microsoft")
	}
}

func TestDriverModules(t *testing.T) {
	b := make([]byte, 8+2*296)
	b[0] = 5 // nhiều hơn số mục thật có trong vùng nhớ
	copy(b[8+40:], `\SystemRoot\System32\drivers\a.sys`)
	copy(b[8+296+40:], `\??\C:\x\b.sys`)
	if got := parseModules(b); !slices.Equal(got, []string{`\SystemRoot\System32\drivers\a.sys`, `\??\C:\x\b.sys`}) {
		t.Fatalf("%q", got)
	}
	if parseModules(b[:4]) != nil {
		t.Error("dữ liệu cụt")
	}
}

func TestNTPathInUserFolder(t *testing.T) {
	for path, want := range map[string]bool{
		`\Device\HarddiskVolume3\Users\an\AppData\Local\a\a.exe`: true,
		`\Device\HarddiskVolume3\ProgramData\a\a.exe`:            true,
		`\Device\HarddiskVolume3\Program Files\Users\a.exe`:      false,
		`\Device\HarddiskVolume3\Windows\a.exe`:                  false,
		`\Device\Mup\may\users\a.exe`:                            false,
		``:                                                       false,
	} {
		if got := inUserFolder(path); got != want {
			t.Errorf("%s: %v", path, got)
		}
	}
}

// TestLiveDeep mở một bản sao của chính file test, cho nó nạp một DLL đặt bên cạnh, rồi sửa phần đầu của nó
// trong bộ nhớ như mã độc hay làm. Chỉ chạm vào tiến trình do test tạo ra.
func TestLiveDeep(t *testing.T) {
	onCI(t)
	base, _ := os.UserCacheDir()
	dir, err := os.MkdirTemp(base, "s-ware-test")
	if err != nil {
		t.Fatal(err)
	}
	defer os.RemoveAll(dir)
	exe, dllPath := filepath.Join(dir, "con.exe"), filepath.Join(dir, "canh.dll")
	copyFile(t, os.Args[0], exe)
	copyFile(t, sysDir+`\version.dll`, dllPath)
	cmd := exec.Command(exe)
	cmd.Env = append(os.Environ(), "SWARE_TEST_CHILD=1", "SWARE_TEST_DLL="+dllPath)
	if err := cmd.Start(); err != nil {
		t.Fatal(err)
	}
	defer cmd.Wait()
	defer cmd.Process.Kill()
	time.Sleep(time.Second)

	m := NewMachine()
	child := find(t, m, cmd.Process.Pid)
	if child == nil {
		t.Fatal("không thấy tiến trình con")
	}
	nt := drivesNow().nt(exe)
	side, swapped := inspectProcess(child.ID, nt)
	if len(side) != 1 || !strings.HasSuffix(side[0], `\canh.dll`) || swapped {
		t.Fatalf("DLL bên cạnh: %q, bị thay: %v", side, swapped)
	}

	const accessWrite = 0x0008 | 0x0020
	h, err := openProcess(child.ID, accessInspect|accessWrite)
	if err != nil {
		t.Fatal(err)
	}
	defer syscall.CloseHandle(h)
	image := imageBase(h)
	head := make([]byte, 4096)
	if !readMemory(h, image, head) {
		t.Fatal("không đọc được phần đầu")
	}
	at := image + uintptr(binary.LittleEndian.Uint32(head[60:])) + 8
	stamp := []byte{1, 2, 3, 4}
	var old uint32
	kernel32.NewProc("VirtualProtectEx").Call(uintptr(h), at, 4, 0x08, uintptr(unsafe.Pointer(&old))) // PAGE_WRITECOPY
	if ok, _, e := kernel32.NewProc("WriteProcessMemory").Call(uintptr(h), at, uintptr(unsafe.Pointer(&stamp[0])), 4, 0); ok == 0 {
		t.Fatal(e)
	}
	if _, swapped = inspectProcess(child.ID, nt); !swapped {
		t.Error("không nhận ra phần đang chạy đã bị thay: " + hex.EncodeToString(head[:4]))
	}
}

func copyFile(t *testing.T, from, to string) {
	t.Helper()
	in, err := os.Open(from)
	if err != nil {
		t.Fatal(err)
	}
	defer in.Close()
	out, err := os.Create(to)
	if err != nil {
		t.Fatal(err)
	}
	defer out.Close()
	if _, err := io.Copy(out, in); err != nil {
		t.Fatal(err)
	}
}
