package win

import (
	"bytes"
	"encoding/binary"
	"image/png"
	"strings"
	"testing"
	"unicode/utf16"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

func put16(b []byte, s string) {
	for i, c := range utf16.Encode([]rune(s)) {
		binary.LittleEndian.PutUint16(b[2*i:], c)
	}
}

func TestSigState(t *testing.T) {
	for code, want := range map[uint32]string{0: model.SigValid, codeNoSignature: model.SigNone, codeBadDigest: model.SigBroken,
		codeRevoked: model.SigBroken, codeUntrusted: model.SigUntrusted, 0x80070005: model.SigUnknown, 0x800B0004: model.SigUnknown} {
		if got := sigState(code); got != want {
			t.Errorf("%#x: muốn %s, được %s", code, want, got)
		}
	}
	for name, want := range map[string]bool{"Microsoft Windows": true, "Microsoft Corporation": true,
		"Microsoft Windows Hardware Compatibility Publisher": false, "Microsoft 3rd Party Application Component": false, "NVIDIA Corporation": false} {
		if ownMicrosoft(name) != want {
			t.Errorf("%s: muốn %v", name, want)
		}
	}
}

func TestParseNets(t *testing.T) {
	le := binary.LittleEndian
	card := func(name string, flags byte, status uint32) []byte {
		b := make([]byte, ifRow)
		put16(b[ifAlias:], name)
		put16(b[ifDesc:], "Card "+name)
		le.PutUint32(b[ifType:], 71)
		b[ifFlags] = flags
		le.PutUint32(b[ifStatus:], status)
		le.PutUint64(b[ifSpeed:], 1000)
		le.PutUint64(b[ifRecv:], 7)
		le.PutUint64(b[ifSent:], 8)
		return b
	}
	buf := bytes.Join([][]byte{card("Wi-Fi", 1, 1), card("Rút dây", 1, 2), card("Lớp lọc", 3, 1), card("Ảo", 0, 1), make([]byte, 40)}, nil)
	got := parseNets(buf, nil)
	if want := (model.Net{Name: "Wi-Fi", Model: "Card Wi-Fi", WiFi: true, Speed: 1000, Recv: 7, Sent: 8}); len(got) != 1 || got[0] != want {
		t.Fatalf("%+v", got)
	}
}

func TestParseTCP(t *testing.T) {
	le := binary.LittleEndian
	row := func(state, pid uint32, port uint16) []byte {
		b := make([]byte, 24)
		le.PutUint32(b, state)
		copy(b[4:], []byte{127, 0, 0, 1})
		binary.BigEndian.PutUint16(b[8:], port)
		copy(b[12:], []byte{8, 8, 8, 8})
		binary.BigEndian.PutUint16(b[16:], 443)
		le.PutUint32(b[20:], pid)
		return b
	}
	buf := bytes.Join([][]byte{{4, 0, 0, 0}, row(5, 10, 5000), row(2, 10, 80), row(5, 11, 1), row(99, 10, 1)}, nil)
	got := parseTCP(buf, false, 10, nil)
	if len(got) != 2 || got[0] != (model.Conn{Local: "127.0.0.1:5000", Remote: "8.8.8.8:443", State: "established"}) || got[1] != (model.Conn{Local: "127.0.0.1:80", State: "listen"}) {
		t.Fatalf("%+v", got)
	}
	six := make([]byte, 60)
	six[0], six[4+15] = 1, 1
	binary.BigEndian.PutUint16(six[4+20:], 135)
	le.PutUint32(six[4+48:], 2)
	le.PutUint32(six[4+52:], 10)
	if got := parseTCP(six, true, 10, nil); len(got) != 1 || got[0].Local != "[::1]:135" {
		t.Fatalf("%+v", got)
	}
	// Windows báo nhiều dòng hơn vùng nhớ thật có.
	for n := range len(buf) {
		parseTCP(buf[:n], false, 10, nil)
	}
}

func TestCommandPath(t *testing.T) {
	win := winDir()
	p := &paths{vars: map[string]string{"systemroot": win, "programfiles": `C:\Program Files`}}
	for cmd, want := range map[string]string{
		`"C:\Program Files\A B\a.exe" --chay ngam`:     `C:\Program Files\A B\a.exe`,
		`C:\Program Files\A B\a.exe --file x.exe`:      `C:\Program Files\A B\a.exe`,
		`%SystemRoot%\system32\svchost.exe -k netsvcs`: win + `\system32\svchost.exe`,
		`%ProgramFiles%/x/y.exe /s`:                    `C:\Program Files\x\y.exe`,
		`%LaLung%\a.exe`:                               `%LaLung%\a.exe`,
		`\??\C:\x\y.exe`:                               `C:\x\y.exe`,
		`\SystemRoot\System32\drivers\a.sys`:           win + `\System32\drivers\a.sys`,
		`system32\drivers\a.sys`:                       win + `\system32\drivers\a.sys`,
		`rundll32.exe C:\x\a.dll,Chay`:                 sysDir + `\rundll32.exe`,
		`C:\thu.exemuc\a.exe`:                          `C:\thu.exemuc\a.exe`,
		`100% %`:                                       sysDir + `\100%`,
		``:                                             ``,
	} {
		if got := p.program(cmd); got != want {
			t.Errorf("%s:\n  muốn %s\n  được %s", cmd, want, got)
		}
	}
}

func TestPathToNT(t *testing.T) {
	d := &drives{root: map[string]string{"C:": `\Device\HarddiskVolume3`, "D:": `\Device\HarddiskVolume9`}}
	for path, want := range map[string]string{
		`d:\x\a.exe`:                 `\Device\HarddiskVolume9\x\a.exe`,
		`Z:\a.exe`:                   ``,
		`\\may-khac\chung\a.exe`:     `\Device\Mup\may-khac\chung\a.exe`,
		`a.exe`:                      ``,
		winDir() + `\System32\a.exe`: windowsNT + `\System32\a.exe`,
		winDir() + `Gia\a.exe`:       `\Device\HarddiskVolume3` + winDir()[2:] + `Gia\a.exe`,
	} {
		if strings.HasPrefix(path, winDir()) && !strings.HasPrefix(strings.ToUpper(path), "C:") {
			continue
		}
		if got := d.nt(path); got != want {
			t.Errorf("%s:\n  muốn %s\n  được %s", path, want, got)
		}
	}
	if !onNetwork(d.nt(`\\may-khac\chung\a.exe`)) || onNetwork(d.nt(`D:\a.exe`)) {
		t.Error("phải nhận ra file nằm trên máy khác")
	}
}

func TestStartupApproved(t *testing.T) {
	for _, c := range []struct {
		b    []byte
		want bool
	}{{nil, true}, {[]byte{2, 0, 0, 0}, true}, {[]byte{6, 0}, true}, {[]byte{3, 0, 0, 0, 1}, false}, {[]byte{7}, false}} {
		if approved(c.b) != c.want {
			t.Errorf("% x: muốn %v", c.b, c.want)
		}
	}
}

func TestLnkTarget(t *testing.T) {
	le := binary.LittleEndian
	const target = `C:\x\a.exe`
	b := make([]byte, 76)
	le.PutUint32(b, 76)
	le.PutUint32(b[20:], 1|2)
	b = append(b, 3, 0, 9, 9, 9) // danh sách mục, phải bỏ qua
	info := make([]byte, 28)
	le.PutUint32(info[4:], 28)
	le.PutUint32(info[8:], 1)
	le.PutUint32(info[16:], 28)
	info = append(append(info, target...), 0)
	le.PutUint32(info, uint32(len(info)))
	b = append(b, info...)
	if got := lnkTarget(b); got != target {
		t.Fatalf("được %q", got)
	}
	// Người lạ đặt được file vào thư mục Startup, nên file cụt hay hỏng không được làm sập S-ware.
	for n := range len(b) {
		lnkTarget(b[:n])
	}
	for i := range len(b) {
		bad := bytes.Clone(b)
		bad[i] = 0xff
		lnkTarget(bad)
	}
}

func TestIconPNG(t *testing.T) {
	black, white := make([]byte, iconSize*iconSize*4), bytes.Repeat([]byte{255}, iconSize*iconSize*4)
	copy(black, []byte{10, 20, 30, 0}) // điểm đầu có hình, các điểm khác trong suốt
	copy(white, []byte{10, 20, 30, 0})
	out, err := encodeIcon(black, white)
	if err != nil {
		t.Fatal(err)
	}
	im, err := png.Decode(bytes.NewReader(out))
	if err != nil {
		t.Fatal(err)
	}
	if r, g, b, a := im.At(0, 0).RGBA(); r>>8 != 30 || g>>8 != 20 || b>>8 != 10 || a>>8 != 255 {
		t.Fatalf("sai màu: %d %d %d %d", r>>8, g>>8, b>>8, a>>8)
	}
	if _, _, _, a := im.At(5, 5).RGBA(); a != 0 {
		t.Fatal("nền phải trong suốt")
	}
}

func TestParseTCPAndUDP(t *testing.T) {
	four := make([]byte, 4+2*12)
	four[0] = 9 // nhiều hơn số dòng thật có
	copy(four[4:], []byte{127, 0, 0, 1})
	binary.BigEndian.PutUint16(four[8:], 5353)
	four[12] = 10
	four[4+12+8] = 11 // của tiến trình khác
	if got := parseUDP(four, false, 10, nil); len(got) != 1 || got[0] != (model.Conn{Local: "127.0.0.1:5353", State: "udp"}) {
		t.Fatalf("%+v", got)
	}
	six := make([]byte, 4+28)
	six[0], six[4+15], six[4+24] = 1, 1, 10
	binary.BigEndian.PutUint16(six[4+20:], 500)
	if got := parseUDP(six, true, 10, nil); len(got) != 1 || got[0].Local != "[::1]:500" {
		t.Fatalf("%+v", got)
	}
	for n := range len(six) {
		parseUDP(six[:n], true, 10, nil)
	}
}
