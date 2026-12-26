package win

import (
	"encoding/binary"
	"testing"
	"unicode/utf16"
	"unsafe"

	"github.com/MoanKi-studycode/s-ware/assets"
)

// Các test trong file này chỉ phân tích dữ liệu dựng sẵn, chạy được trên mọi máy Windows.

func TestStructSizes(t *testing.T) {
	for name, c := range map[string]struct{ got, want uintptr }{
		"MEMORYSTATUSEX":                {unsafe.Sizeof(memoryStatus{}), 64},
		"SYSTEM_PROCESS_ID_INFORMATION": {unsafe.Sizeof(imageName{}), 24},
		"ICONINFO":                      {unsafe.Sizeof(iconInfo{}), 32},
		"TRACKMOUSEEVENT":               {unsafe.Sizeof(mouseTrack{}), 24},
		"NOTIFYICONIDENTIFIER":          {unsafe.Sizeof(trayPlace{}), 40},
		"WNDCLASSEXW":                   {unsafe.Sizeof(wndClass{}), 80},
		"MSG":                           {unsafe.Sizeof(message{}), 48},
		"NOTIFYICONDATAW":               {unsafe.Sizeof(notifyIcon{}), 976},
		"WINTRUST_FILE_INFO":            {unsafe.Sizeof(trustFile{}), 32},
		"WINTRUST_CATALOG_INFO":         {unsafe.Sizeof(trustCatalog{}), 72},
		"WINTRUST_DATA":                 {unsafe.Sizeof(trustData{}), 88},
		"CRYPT_PROVIDER_SGNR":           {unsafe.Sizeof(provSigner{}), 64},
		"CATALOG_INFO":                  {unsafe.Sizeof(catalogInfo{}), 524},
		"CERT_CHAIN_POLICY_PARA":        {unsafe.Sizeof(policyPara{}), 16},
		"CERT_CHAIN_POLICY_STATUS":      {unsafe.Sizeof(policyStatus{}), 24},
		"PERFORMANCE_INFORMATION":       {unsafe.Sizeof(perfInfo{}), 104},
		"DISK_PERFORMANCE":              {unsafe.Sizeof(diskPerf{}), 88},
		"PDH_FMT_COUNTERVALUE_ITEM_W":   {unsafe.Sizeof(counterItem{}), 24},
		"SHELLEXECUTEINFOW":             {unsafe.Sizeof(shellExecuteInfo{}), 112},
		"SERVICE_STATUS":                {unsafe.Sizeof(serviceStatus{}), 28},
		"VARIANT":                       {unsafe.Sizeof(variant{}), 24},
		"MEMORY_BASIC_INFORMATION":      {unsafe.Sizeof(region{}), 48},
		"D3DKMT_ADAPTERINFO":            {unsafe.Sizeof(adapterInfo{}), 20},
		"D3DKMT_ADAPTER_PERFDATA":       {unsafe.Sizeof(adapterPerf{}), 64},
		"D3DKMT_QUERYADAPTERINFO":       {unsafe.Sizeof(adapterQuery{}), 24},
		"SHQUERYRBINFO":                 {unsafe.Sizeof(binInfo{}), 24},
		"SHFILEOPSTRUCTW":               {unsafe.Sizeof(fileOp{}), 56},
		"BITMAPINFO":                    {unsafe.Sizeof(bitmapInfo{}), 44},
	} {
		if c.got != c.want {
			t.Errorf("%s: %d byte, Windows cần %d", name, c.got, c.want)
		}
	}
}

const base = 0x7ff600000000

// entry dựng một mục như Windows trả về: phần đầu, các luồng, rồi tới tên.
func entry(at int, last bool, pid, parent uint32, name string, threads ...[2]uint32) []byte {
	le := binary.LittleEndian
	u := utf16.Encode([]rune(name))
	nameAt := procSize + threadSize*len(threads)
	b := make([]byte, (nameAt+2*len(u)+7)&^7)
	if !last {
		le.PutUint32(b, uint32(len(b)))
	}
	le.PutUint32(b[offThreads:], uint32(len(threads)))
	le.PutUint64(b[offMemPrivate:], 4096)
	le.PutUint64(b[offCreate:], uint64(pid)*1000)
	le.PutUint64(b[offUser:], 7)
	le.PutUint64(b[offKernel:], 3)
	le.PutUint16(b[offNameLen:], uint16(2*len(u)))
	le.PutUint64(b[offNamePtr:], base+uint64(at+nameAt))
	le.PutUint64(b[offPID:], uint64(pid))
	le.PutUint64(b[offParent:], uint64(parent))
	for i, th := range threads {
		le.PutUint32(b[procSize+threadSize*i+offThreadState:], th[0])
		le.PutUint32(b[procSize+threadSize*i+offThreadWait:], th[1])
	}
	for i, c := range u {
		le.PutUint16(b[nameAt+2*i:], c)
	}
	return b
}

func TestParseProcs(t *testing.T) {
	frozen, running := [2]uint32{stateWaiting, waitSuspended}, [2]uint32{2, 0}
	buf := entry(0, false, 4, 0, "System", running)
	buf = append(buf, entry(len(buf), false, 50, 4, "máy tính.exe", frozen, frozen)...)
	buf = append(buf, entry(len(buf), true, 60, 50, "b.exe", frozen, running)...)

	var got []rawProc
	if err := parseProcs(buf, base, func(p rawProc) { got = append(got, p) }); err != nil {
		t.Fatal(err)
	}
	if len(got) != 3 {
		t.Fatalf("muốn 3 tiến trình, được %d", len(got))
	}
	p := got[1]
	if p.pid != 50 || p.parent != 4 || decode(p.name) != "máy tính.exe" || p.create != 50000 || p.user+p.kernel != 10 || p.mem != 4096 || p.threads != 2 {
		t.Fatalf("đọc sai: %+v", p)
	}
	if got[0].suspended || !got[1].suspended || got[2].suspended {
		t.Fatal("chỉ coi là tạm dừng khi mọi luồng đều đứng yên")
	}
}

func TestParseProcsRejectsBadData(t *testing.T) {
	good := entry(0, true, 50, 4, "a.exe")
	none := func(rawProc) {}
	if parseProcs(good[:100], base, none) == nil || parseProcs(nil, base, none) == nil {
		t.Error("dữ liệu cụt phải báo lỗi")
	}
	far := append([]byte(nil), good...)
	binary.LittleEndian.PutUint32(far, 1<<30)
	if parseProcs(far, base, none) == nil {
		t.Error("mục kế tiếp nằm ngoài vùng nhớ phải báo lỗi")
	}
	for _, ptr := range []uint64{0, base - 8, base + uint64(len(good)) - 2, ^uint64(0)} {
		bad := append([]byte(nil), good...)
		binary.LittleEndian.PutUint64(bad[offNamePtr:], ptr)
		parseProcs(bad, base, func(p rawProc) {
			if p.name != nil {
				t.Errorf("con trỏ tên %#x nằm ngoài vùng nhớ mà vẫn được đọc", ptr)
			}
		})
	}
	many := append([]byte(nil), good...)
	binary.LittleEndian.PutUint32(many[offThreads:], 1<<31-1)
	parseProcs(many, base, func(p rawProc) {
		if p.suspended {
			t.Error("số luồng sai không được kết luận là tạm dừng")
		}
	})
}

func TestNTPathInSystem(t *testing.T) {
	const root = `\Device\HarddiskVolume3\Windows`
	for path, want := range map[string]bool{
		root + `\System32\svchost.exe`:                            true,
		root + `\explorer.exe`:                                    true,
		root + `\System32\OpenSSH\ssh-agent.exe`:                  true,
		`\device\harddiskvolume3\WINDOWS\system32\LSASS.EXE`:      true,
		root + `\SystemApps\Microsoft.X_cw5n1h2txyewy\X.exe`:      true,
		root + `\Temp\svchost.exe`:                                false, // ai cũng ghi được
		root + `\System32\Tasks\svchost.exe`:                      false,
		root + `\System32\spool\drivers\color\svchost.exe`:        false,
		root + `2\System32\svchost.exe`:                           false,
		root:                                                      false,
		`\Device\HarddiskVolume3\Users\An\Windows\System32\a.exe`: false,
		`\Device\HarddiskVolume4\Windows\System32\svchost.exe`:    false, // ổ khác
		`C:\Windows\System32\svchost.exe`:                         false, // chỉ tin đường dẫn từ nhân
		"":                                                        false,
	} {
		if got := inSystem(root, path); got != want {
			t.Errorf("%s: muốn %v, được %v", path, want, got)
		}
	}
	if inSystem("", `\System32\svchost.exe`) {
		t.Error("không biết thư mục Windows ở đâu thì không được nhận file nào")
	}
}

func TestNTPathToDrive(t *testing.T) {
	d := drives{letter: map[string]string{}, root: map[string]string{}}
	d.add("C:", `\Device\HarddiskVolume3`)
	d.add("X:", `\??\C:\Users\An\gia`)                      // lệnh subst
	d.add("Y:", `\Device\HarddiskVolume3\Users\An\Windows`) // DefineDosDevice trỏ vào giữa ổ
	for in, want := range map[string]string{
		`\Device\HarddiskVolume3\Users\An\Windows\a.exe`: `C:\Users\An\Windows\a.exe`,
		`\Device\harddiskvolume3\a.exe`:                  `C:\a.exe`,
		`\Device\HarddiskVolume9\a.exe`:                  `\Device\HarddiskVolume9\a.exe`,
		`\Device\Mup\may-chu\chung\a.exe`:                `\\may-chu\chung\a.exe`,
		`Registry`:                                       `Registry`,
		`\Device\`:                                       `\Device\`,
	} {
		if got := d.dos(in); got != want {
			t.Errorf("%s: muốn %s, được %s", in, want, got)
		}
	}
}

func TestPickIcon(t *testing.T) {
	for want, size := range map[int]int{16: 16, 17: 20, 24: 24, 40: 48, 64: 256, 512: 256} {
		img := pickIcon(assets.Icon, want)
		if len(img) < 24 {
			t.Fatalf("không chọn được hình cỡ %d", want)
		}
		// PNG ghi chiều rộng ở byte 16.
		if got := int(binary.BigEndian.Uint32(img[16:])); got != size {
			t.Errorf("cần cỡ %d: muốn hình %d, được %d", want, size, got)
		}
	}
	if pickIcon(nil, 16) != nil || pickIcon(assets.Icon[:20], 16) != nil {
		t.Error("file hỏng không được trả về hình")
	}
}
