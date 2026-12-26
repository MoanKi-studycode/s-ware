package win

import (
	"encoding/binary"
	"encoding/hex"
	"fmt"
	"runtime"
	"strings"
	"sync"
	"sync/atomic"
	"syscall"
	"unsafe"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

var (
	wintrust              = dll("wintrust.dll")
	procVerifyTrust       = wintrust.NewProc("WinVerifyTrust")
	procProvData          = wintrust.NewProc("WTHelperProvDataFromStateData")
	procProvSigner        = wintrust.NewProc("WTHelperGetProvSignerFromChain")
	procProvCert          = wintrust.NewProc("WTHelperGetProvCertFromChain")
	procCatAcquire        = wintrust.NewProc("CryptCATAdminAcquireContext2")
	procCatRelease        = wintrust.NewProc("CryptCATAdminReleaseContext")
	procCatHash           = wintrust.NewProc("CryptCATAdminCalcHashFromFileHandle2")
	procCatEnum           = wintrust.NewProc("CryptCATAdminEnumCatalogFromHash")
	procCatInfo           = wintrust.NewProc("CryptCATCatalogInfoFromContext")
	procCatReleaseCatalog = wintrust.NewProc("CryptCATAdminReleaseCatalogContext")

	crypt32         = dll("crypt32.dll")
	procCertName    = crypt32.NewProc("CertGetNameStringW")
	procChainPolicy = crypt32.NewProc("CertVerifyCertificateChainPolicy")

	version         = dll("version.dll")
	procVersionSize = version.NewProc("GetFileVersionInfoSizeW")
	procVersionInfo = version.NewProc("GetFileVersionInfoW")
	procVersionGet  = version.NewProc("VerQueryValueW")

	procThreadPriority = kernel32.NewProc("SetThreadPriority")
)

// trustFile là WINTRUST_FILE_INFO.
type trustFile struct {
	size    uint32
	path    *uint16
	file    syscall.Handle
	subject uintptr
}

// trustCatalog là WINTRUST_CATALOG_INFO.
type trustCatalog struct {
	size, version        uint32
	catalog, tag, member *uint16
	file                 syscall.Handle
	hash                 *byte
	hashSize             uint32
	context, admin       uintptr
}

// trustData là WINTRUST_DATA.
type trustData struct {
	size                   uint32
	policy, sip            uintptr
	ui, revocation, choice uint32
	info                   unsafe.Pointer
	action                 uint32
	state                  uintptr
	url                    uintptr
	flags, context         uint32
	settings               uintptr
}

// provSigner là phần đầu của CRYPT_PROVIDER_SGNR.
type provSigner struct {
	size          uint32
	asOf          [2]uint32
	certCount     uint32
	certs         uintptr
	kind          uint32
	signer        uintptr
	err, counters uint32
	counterList   uintptr
	chain         uintptr
}

// provCert là phần đầu của CRYPT_PROVIDER_CERT.
type provCert struct {
	size uint32
	cert uintptr
}

type policyPara struct {
	size, flags uint32
	extra       uintptr
}

type policyStatus struct {
	size, err      uint32
	chain, element int32
	extra          uintptr
}

// catalogInfo là CATALOG_INFO.
type catalogInfo struct {
	size uint32
	file [260]uint16
}

const (
	codeNoSignature  = 0x800B0100
	codeUnknownForm  = 0x800B0003
	codeNoProvider   = 0x800B0001
	codeBadDigest    = 0x80096010
	codeUntrusted    = 0x800B0109
	codeBadChain     = 0x800B010A
	codeExpired      = 0x800B0101
	codeRevoked      = 0x800B010C
	codeDistrusted   = 0x800B0111
	codeSignerFailed = 0x80096004
)

// sigState đổi mã của Windows thành trạng thái. Mã lạ thì ghi "không rõ", không kết luận là xấu.
func sigState(code uint32) string {
	switch code {
	case 0:
		return model.SigValid
	case codeNoSignature, codeUnknownForm, codeNoProvider:
		return model.SigNone
	case codeBadDigest, codeRevoked, codeDistrusted, codeSignerFailed:
		return model.SigBroken
	case codeUntrusted, codeBadChain, codeExpired:
		return model.SigUntrusted
	}
	return model.SigUnknown
}

// ownMicrosoft loại các chứng chỉ do Microsoft cấp cho file của hãng khác. Chỉ gọi khi chuỗi
// chứng chỉ đã dẫn về đúng gốc Microsoft; lúc đó tên do Microsoft đặt nên mới tin được.
func ownMicrosoft(signer string) bool {
	return strings.HasPrefix(signer, "Microsoft ") &&
		!strings.Contains(signer, "Hardware Compatibility") && !strings.Contains(signer, "3rd Party")
}

// checkSignature kiểm tra chữ ký trong file, rồi tới danh mục của Windows. Hầu hết file hệ thống
// không mang chữ ký bên trong mà được ký qua danh mục.
func checkSignature(h syscall.Handle, path string) (sig model.Signature, certs []string) {
	const inFile, inCatalog = 1, 2
	name := wide(path)
	f := trustFile{path: name, file: h}
	f.size = uint32(unsafe.Sizeof(f))
	sig, _, certs = verifyRoot(inFile, unsafe.Pointer(&f))
	if sig.State != model.SigNone {
		return sig, certs
	}
	for _, alg := range []string{"SHA256", "SHA1"} {
		var admin uintptr
		if ok, _, _ := procCatAcquire.Call(uintptr(unsafe.Pointer(&admin)), 0, uintptr(unsafe.Pointer(wide(alg))), 0, 0); ok == 0 {
			continue
		}
		if hash := catalogHash(admin, h); len(hash) > 0 {
			if cat, _, _ := procCatEnum.Call(admin, uintptr(unsafe.Pointer(&hash[0])), uintptr(len(hash)), 0, 0); cat != 0 {
				ci := catalogInfo{}
				ci.size = uint32(unsafe.Sizeof(ci))
				if ok, _, _ := procCatInfo.Call(cat, uintptr(unsafe.Pointer(&ci)), 0); ok != 0 {
					c := trustCatalog{catalog: &ci.file[0], tag: wide(strings.ToUpper(hex.EncodeToString(hash))),
						member: name, file: h, hash: &hash[0], hashSize: uint32(len(hash)), admin: admin}
					c.size = uint32(unsafe.Sizeof(c))
					sig, _, certs = verifyRoot(inCatalog, unsafe.Pointer(&c))
					sig.Catalog = true
				}
				procCatReleaseCatalog.Call(admin, cat, 0)
			}
		}
		procCatRelease.Call(admin, 0)
		if sig.Catalog {
			break
		}
	}
	return sig, certs
}

// verifyRoot hỏi Windows về một chữ ký. root cho biết chuỗi chứng chỉ có dẫn về gốc của Microsoft không, dù
// người ký là hãng khác; certs là mã băm của từng chứng chỉ trong chuỗi.
func verifyRoot(choice uint32, info unsafe.Pointer) (sig model.Signature, root bool, certs []string) {
	const (
		noUI, noRevocation = 2, 0
		open, closeState   = 1, 2
		cacheOnly          = 0x1000 // không tải gì từ Internet khi người dùng chưa bấm
		noWindow           = ^uintptr(0)
	)
	// WINTRUST_ACTION_GENERIC_VERIFY_V2
	action := syscall.GUID{Data1: 0xaac56b, Data2: 0xcd44, Data3: 0x11d0, Data4: [8]byte{0x8c, 0xc2, 0, 0xc0, 0x4f, 0xc2, 0x95, 0xee}}
	d := trustData{ui: noUI, revocation: noRevocation, choice: choice, info: info, action: open, flags: cacheOnly}
	d.size = uint32(unsafe.Sizeof(d))
	r, _, _ := procVerifyTrust.Call(noWindow, uintptr(unsafe.Pointer(&action)), uintptr(unsafe.Pointer(&d)))
	sig = model.Signature{Code: uint32(r), State: sigState(uint32(r))}
	if chain, signer := signerOf(d.state); signer != "" {
		sig.Signer = signer
		root = sig.State == model.SigValid && microsoftRoot(chain)
		sig.Microsoft = root && ownMicrosoft(signer)
		sig.Hardware = root && strings.Contains(signer, "Hardware Compatibility")
	}
	certs = chainOf(d.state)
	d.action = closeState
	procVerifyTrust.Call(noWindow, uintptr(unsafe.Pointer(&action)), uintptr(unsafe.Pointer(&d)))
	runtime.KeepAlive(info)
	return sig, root, certs
}

func signerOf(state uintptr) (chain uintptr, name string) {
	if state == 0 {
		return 0, ""
	}
	prov, _, _ := procProvData.Call(state)
	if prov == 0 {
		return 0, ""
	}
	s, _, _ := procProvSigner.Call(prov, 0, 0, 0)
	if s == 0 {
		return 0, ""
	}
	c, _, _ := procProvCert.Call(s, 0)
	if c == 0 {
		return 0, ""
	}
	const simpleName = 4
	buf := make([]uint16, 256)
	n, _, _ := procCertName.Call((*provCert)(unsafe.Pointer(c)).cert, simpleName, 0, 0, uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)))
	if n <= 1 {
		return 0, ""
	}
	return (*provSigner)(unsafe.Pointer(s)).chain, syscall.UTF16ToString(buf)
}

// microsoftRoot hỏi Windows xem chuỗi chứng chỉ có kết thúc ở khóa gốc của Microsoft không.
// Windows so bằng khóa công khai, nên thêm chứng chỉ gốc giả vào máy cũng không qua được.
func microsoftRoot(chain uintptr) bool {
	const policyMicrosoftRoot, applicationRoots = 7, 0x00020000
	if chain == 0 {
		return false
	}
	for _, flags := range []uint32{0, applicationRoots} {
		para := policyPara{flags: flags}
		para.size = uint32(unsafe.Sizeof(para))
		st := policyStatus{}
		st.size = uint32(unsafe.Sizeof(st))
		ok, _, _ := procChainPolicy.Call(policyMicrosoftRoot, chain, uintptr(unsafe.Pointer(&para)), uintptr(unsafe.Pointer(&st)))
		if ok != 0 && st.err == 0 {
			return true
		}
	}
	return false
}

// versionInfo là phần thông tin phiên bản mà file tự khai.
type versionInfo struct {
	buf   []byte
	langs []string
}

func openVersion(path string) *versionInfo {
	n, _, _ := procVersionSize.Call(uintptr(unsafe.Pointer(wide(path))), 0)
	if n == 0 || n > 1<<20 {
		return nil
	}
	v := &versionInfo{buf: make([]byte, n), langs: []string{"040904b0", "040904e4", "000004b0"}}
	if ok, _, _ := procVersionInfo.Call(uintptr(unsafe.Pointer(wide(path))), 0, n, uintptr(unsafe.Pointer(&v.buf[0]))); ok == 0 {
		return nil
	}
	if t := v.get(`\VarFileInfo\Translation`); len(t) >= 4 {
		v.langs = append([]string{fmt.Sprintf("%02x%02x%02x%02x", t[1], t[0], t[3], t[2])}, v.langs...)
	}
	return v
}

func (v *versionInfo) get(key string) []byte {
	var p uintptr
	var size uint32
	ok, _, _ := procVersionGet.Call(uintptr(unsafe.Pointer(&v.buf[0])), uintptr(unsafe.Pointer(wide(key))), uintptr(unsafe.Pointer(&p)), uintptr(unsafe.Pointer(&size)))
	at := p - uintptr(unsafe.Pointer(&v.buf[0]))
	if ok == 0 || at >= uintptr(len(v.buf)) {
		return nil
	}
	return v.buf[at:]
}

func (v *versionInfo) text(key string) string {
	for _, lang := range v.langs {
		if s := strings.TrimSpace(textZ(v.get(`\StringFileInfo\` + lang + `\` + key))); s != "" {
			return s
		}
	}
	return ""
}

// fixed là số phiên bản dạng nhị phân, thứ mà danh sách chặn của Microsoft dùng để so sánh.
func (v *versionInfo) fixed() uint64 {
	b := v.get(`\`) // VS_FIXEDFILEINFO
	if len(b) < 16 {
		return 0
	}
	return uint64(binary.LittleEndian.Uint32(b[8:]))<<32 | uint64(binary.LittleEndian.Uint32(b[12:]))
}

// textZ đọc chuỗi UTF-16 tới ký tự NUL.
func textZ(b []byte) string {
	for i := 0; i+1 < len(b); i += 2 {
		if b[i] == 0 && b[i+1] == 0 {
			return decode(b[:i])
		}
	}
	return ""
}

// files kiểm tra chữ ký ở luồng nền và nhớ kết quả, để vòng lấy mẫu không phải chờ đĩa.
type files struct {
	mu   sync.Mutex
	info map[string]*fileEntry // khóa là đường dẫn thiết bị viết thường
	jobs chan string
}

type fileEntry struct {
	info  *model.FileInfo
	fresh bool // false: phải xem lại file có đổi không trước khi dùng kết quả cũ
	asked bool
}

func newFiles() *files {
	return &files{info: map[string]*fileEntry{}, jobs: make(chan string, 4096)}
}

// get trả về nil khi chưa có kết quả, đồng thời xếp file vào hàng chờ kiểm tra.
func (f *files) get(nt string) *model.FileInfo {
	if nt == "" {
		return nil
	}
	f.mu.Lock()
	defer f.mu.Unlock()
	key := strings.ToLower(nt)
	e := f.info[key]
	if e == nil {
		e = &fileEntry{}
		f.info[key] = e
	}
	if e.fresh {
		return e.info
	}
	if !e.asked {
		select {
		case f.jobs <- nt:
			e.asked = true
		default: // hàng chờ đầy, lần sau hỏi lại
		}
	}
	return nil
}

// recheck bắt xem lại file khi có tiến trình mới chạy từ nó: file có thể vừa bị thay.
func (f *files) recheck(nt string) {
	f.mu.Lock()
	if e := f.info[strings.ToLower(nt)]; e != nil {
		e.fresh = false
	}
	f.mu.Unlock()
}

// file là get cho đường dẫn đọc từ cấu hình, nơi có thể chẳng có đường dẫn nào hợp lệ.
func (m *Machine) file(nt string) *model.FileInfo {
	if nt == "" {
		return &model.FileInfo{Sig: model.Signature{State: model.SigUnknown}}
	}
	return m.files.get(nt)
}

// onNetwork nhận ra file nằm trên máy khác. Mở nó là gửi tài khoản Windows tới máy đó, nên
// S-ware không tự mở: một mục khởi động trỏ tới máy của kẻ xấu là đủ để lấy thông tin này.
func onNetwork(nt string) bool {
	low := strings.ToLower(nt)
	return strings.HasPrefix(low, `\device\mup\`) || strings.HasPrefix(low, `\device\lanmanredirector\`) ||
		strings.HasPrefix(low, `\device\webdavredirector\`)
}

// work là việc nặng nhất của S-ware: vài giây CPU mỗi lần mở máy. Không ai đang nhìn thì chạy ở chế độ nền của Windows, để
// CPU, ổ đĩa và RAM luôn dành cho chương trình khác trước.
func (f *files) work(quiet *atomic.Bool) {
	runtime.LockOSThread()
	const belowNormal, currentThread, backgroundOn, backgroundOff = -1, ^uintptr(1), 0x10000, 0x20000
	low, behind := belowNormal, false
	procThreadPriority.Call(currentThread, uintptr(low)) // nhường máy cho chương trình người dùng đang mở
	for nt := range f.jobs {
		if q := quiet.Load(); q != behind {
			mode := uintptr(backgroundOff)
			if q {
				mode = backgroundOn
			}
			procThreadPriority.Call(currentThread, mode)
			behind = q
		}
		key := strings.ToLower(nt)
		f.mu.Lock()
		old := f.info[key].info
		f.mu.Unlock()
		info := inspect(nt, old)
		f.mu.Lock()
		*f.info[key] = fileEntry{info: info, fresh: true}
		f.mu.Unlock()
	}
}

// inspect đọc một file. Trả lại old nếu kích thước và thời điểm sửa không đổi.
func inspect(nt string, old *model.FileInfo) *model.FileInfo {
	if onNetwork(nt) {
		return &model.FileInfo{Sig: model.Signature{State: model.SigUnknown}}
	}
	// Mở bằng đường dẫn của nhân, không qua tên ổ, vì tên ổ có thể bị gán lại.
	path := `\\?\GLOBALROOT` + nt
	h, err := syscall.CreateFile(wide(path), syscall.GENERIC_READ,
		syscall.FILE_SHARE_READ|syscall.FILE_SHARE_WRITE|syscall.FILE_SHARE_DELETE, nil, syscall.OPEN_EXISTING, 0, 0)
	if err != nil {
		code := uint32(0)
		if e, ok := err.(syscall.Errno); ok {
			code = uint32(e)
		}
		return &model.FileInfo{Sig: model.Signature{State: model.SigUnknown, Code: code}}
	}
	defer syscall.CloseHandle(h)
	var st syscall.ByHandleFileInformation
	if syscall.GetFileInformationByHandle(h, &st) != nil {
		return &model.FileInfo{Sig: model.Signature{State: model.SigUnknown}}
	}
	f := &model.FileInfo{
		Size:     int64(st.FileSizeHigh)<<32 | int64(st.FileSizeLow),
		Modified: st.LastWriteTime.Nanoseconds() / 1e6,
	}
	if old != nil && old.Size == f.Size && old.Modified == f.Modified && old.Sig.State != model.SigUnknown {
		return old
	}
	if v := openVersion(path); v != nil {
		f.Title, f.Company, f.Version = v.text("FileDescription"), v.text("CompanyName"), v.text("FileVersion")
	}
	var certs []string
	f.Sig, certs = checkSignature(h, path)
	if isDriver(nt) {
		f.Blocked = blockedDriver(h, path, driverFacts{certs: certs, signer: f.Sig.Signer})
	}
	if dir, inside, name := packageDir(nt); dir != "" {
		f.Package = name
		// Chữ ký riêng của file có thể không kiểm tra được khi máy thiếu chứng chỉ trung gian; chữ ký của gói
		// vẫn bảo đảm được nội dung.
		if f.Sig.State != model.SigValid {
			if sig := checkPackage(dir, inside, h); sig.State == model.SigValid || f.Sig.State == model.SigNone {
				f.Sig = sig
			}
		}
	}
	return f
}
