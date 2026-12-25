package win

import (
	"encoding/asn1"
	"encoding/binary"
	"encoding/hex"
	"errors"
	"os"
	"strings"
	"sync"
	"syscall"
	"unsafe"
)

var procCertProperty = crypt32.NewProc("CertGetCertificateContextProperty")

// blocklist là danh sách driver có lỗ hổng mà Microsoft chặn. Windows để sẵn một bản trên máy và cập nhật
// qua Windows Update, nên S-ware không phải tải gì.
type blocklist struct {
	hashes  map[string]bool // mã băm Authenticode, dạng hex
	files   []fileRule      // chặn theo tên gốc ghi trong file
	signers []signerRule
}

// fileRule so với thông tin ghi trong file. Trường trống thì không xét.
type fileRule struct {
	original, internal, about, product string
	min, max                           uint64
}

// signerRule chặn mọi file, hoặc chỉ những file khớp files, do một chứng chỉ ký.
type signerRule struct {
	root      string // mã băm phần được ký của một chứng chỉ trong chuỗi, dạng hex
	publisher string
	files     []fileRule
}

// driverFacts là những gì cần biết về một file driver để đối chiếu.
type driverFacts struct {
	hashes, certs                      []string
	signer                             string
	original, internal, about, product string
	version                            uint64
}

func (r *fileRule) match(d *driverFacts) bool {
	if r.original+r.internal+r.about+r.product == "" || d.version < r.min || r.max != 0 && d.version > r.max {
		return false
	}
	same := func(want, got string) bool { return want == "" || strings.EqualFold(want, got) }
	return same(r.original, d.original) && same(r.internal, d.internal) && same(r.about, d.about) && same(r.product, d.product)
}

func (b *blocklist) blocks(d *driverFacts) bool {
	for _, h := range d.hashes {
		if b.hashes[h] {
			return true
		}
	}
	for i := range b.files {
		if b.files[i].match(d) {
			return true
		}
	}
	for i := range b.signers {
		s := &b.signers[i]
		if s.publisher != "" && !strings.EqualFold(s.publisher, d.signer) {
			continue
		}
		for _, c := range d.certs {
			if c != s.root {
				continue
			}
			if len(s.files) == 0 {
				return true
			}
			for j := range s.files {
				if s.files[j].match(d) {
					return true
				}
			}
		}
	}
	return false
}

// microsoftBlocklist chỉ đọc một lần. Trả về nil nếu máy không có hoặc Microsoft đã đổi cấu trúc file.
var microsoftBlocklist = sync.OnceValue(func() *blocklist {
	raw, err := os.ReadFile(sysDir + `\CodeIntegrity\driversipolicy.p7b`)
	if err != nil {
		return nil
	}
	policy, err := signedContent(raw)
	if err != nil {
		return nil
	}
	b, err := parsePolicy(policy)
	if err != nil {
		return nil
	}
	return b
})

var errPolicy = errors.New("không đọc được danh sách chặn")

// signedContent lấy phần nội dung được ký trong một file PKCS #7.
func signedContent(der []byte) ([]byte, error) {
	var outer, parts, info []asn1.RawValue
	var content asn1.RawValue
	if _, err := asn1.Unmarshal(der, &outer); err != nil || len(outer) != 2 {
		return nil, errPolicy
	}
	if _, err := asn1.Unmarshal(outer[1].Bytes, &parts); err != nil || len(parts) < 3 {
		return nil, errPolicy
	}
	if _, err := asn1.Unmarshal(parts[2].FullBytes, &info); err != nil || len(info) != 2 {
		return nil, errPolicy
	}
	if _, err := asn1.Unmarshal(info[1].Bytes, &content); err != nil || content.Tag != asn1.TagOctetString {
		return nil, errPolicy
	}
	return content.Bytes, nil
}

// policyReader đọc lần lượt các trường. Gặp dữ liệu sai thì đặt bad và trả về giá trị rỗng từ đó trở đi.
type policyReader struct {
	b   []byte
	bad bool
}

func (r *policyReader) take(n int) []byte {
	if r.bad || n < 0 || n > len(r.b) {
		r.bad = true
		return nil
	}
	out := r.b[:n]
	r.b = r.b[n:]
	return out
}

func (r *policyReader) number() int {
	if b := r.take(4); b != nil {
		return int(binary.LittleEndian.Uint32(b))
	}
	return 0
}

// count đọc số phần tử của một danh sách. Mỗi phần tử chiếm ít nhất 4 byte nên số lớn hơn là dữ liệu hỏng.
func (r *policyReader) count() int {
	n := r.number()
	if n > len(r.b)/4 {
		r.bad = true
		return 0
	}
	return n
}

func (r *policyReader) version() uint64 {
	if b := r.take(8); b != nil {
		return binary.LittleEndian.Uint64(b)
	}
	return 0
}

func (r *policyReader) data() []byte {
	n := r.number()
	b := r.take(n)
	r.take((4 - n%4) % 4)
	return b
}

func (r *policyReader) text() string {
	b := r.data()
	if r.number() != 0 { // chuỗi luôn có một số 0 theo sau; khác đi nghĩa là đọc lệch chỗ
		r.bad = true
	}
	return decode(b)
}

func (r *policyReader) list() []int {
	out := make([]int, r.count())
	for i := range out {
		out[i] = r.number()
	}
	return out
}

// parsePolicy đọc chính sách chặn mã dạng nhị phân (SIPolicy). Điều kiện nào S-ware không kiểm tra được thì
// bỏ luật đó, thà thiếu còn hơn báo nhầm driver đang tốt.
func parsePolicy(raw []byte) (*blocklist, error) {
	const (
		ruleDeny, ruleAttributes = 0, 2
		driverScenario           = 131
	)
	type rawRule struct {
		kind int
		hash string
		file fileRule
	}
	type rawSigner struct {
		rule    signerRule
		attribs []int
		skip    bool
	}
	r := &policyReader{b: raw}
	format := r.number()
	r.take(16 + 16 + 4) // loại, nền tảng, tùy chọn
	ekus, nRules, nSigners, nScenarios := r.number(), r.number(), r.number(), r.number()
	r.version()
	r.number() // vị trí phần thân
	if format < 3 || format > 64 || nRules > len(raw)/24 || nSigners > len(raw)/24 || nScenarios > 16 || ekus > 1024 {
		return nil, errPolicy
	}
	for range ekus {
		r.data()
	}
	rules := make([]rawRule, nRules)
	for i := range rules {
		v := &rules[i]
		v.kind = r.number()
		v.file.original = r.text()
		v.file.min = r.version()
		v.hash = hex.EncodeToString(r.data())
	}
	signers := make([]rawSigner, nSigners)
	for i := range signers {
		v := &signers[i]
		if r.number() == 0 {
			v.rule.root = hex.EncodeToString(r.data())
		} else { // một gốc có sẵn của Windows, ghi bằng số
			r.number()
			v.skip = true
		}
		v.skip = len(r.list()) > 0 || v.skip
		issuer := r.text()
		v.rule.publisher = r.text()
		oem := r.text()
		v.skip = v.skip || issuer != "" || oem != "" || v.rule.root == ""
		v.attribs = r.list()
	}
	r.list() // người được cập nhật chính sách
	r.list() // người ký mã ở chế độ người dùng
	var denied []int
	var blocked []int
	for range nScenarios {
		id := r.number()
		r.list()
		r.number()
		for part := range 3 {
			for allow := range 2 {
				for range r.count() {
					signer, except := r.number(), r.list()
					if id == driverScenario && part == 0 && allow == 1 && len(except) == 0 {
						denied = append(denied, signer)
					}
				}
			}
			files := r.list()
			if id == driverScenario && part == 0 {
				blocked = files
			}
		}
	}
	r.number()
	for range r.count() {
		r.text()
		r.text()
		r.text()
		if r.number() == 3 {
			r.text()
		} else {
			r.number()
		}
	}
	// Các phần thêm sau này, mỗi phần mở đầu bằng số thứ tự của nó.
	if r.number() != 3 {
		return nil, errPolicy
	}
	for i := range rules {
		rules[i].file.max = r.version()
		r.list()
	}
	for range signers {
		r.version()
	}
	if format >= 4 {
		if r.number() != 4 {
			return nil, errPolicy
		}
		for i := range rules {
			f := &rules[i].file
			f.internal, f.about, f.product = r.text(), r.text(), r.text()
		}
	}
	if r.bad {
		return nil, errPolicy
	}

	out := &blocklist{hashes: map[string]bool{}}
	for _, i := range blocked {
		if i >= len(rules) {
			return nil, errPolicy
		}
		switch v := &rules[i]; {
		case v.kind != ruleDeny:
		case v.hash != "":
			out.hashes[v.hash] = true
		default:
			out.files = append(out.files, v.file)
		}
	}
	for _, i := range denied {
		if i >= len(signers) {
			return nil, errPolicy
		}
		v := signers[i]
		if v.skip {
			continue
		}
		for _, a := range v.attribs {
			if a >= len(rules) {
				return nil, errPolicy
			}
			if rules[a].kind == ruleAttributes {
				v.rule.files = append(v.rule.files, rules[a].file)
			}
		}
		if len(v.attribs) > 0 && len(v.rule.files) == 0 {
			continue // không hiểu điều kiện của luật này
		}
		out.signers = append(out.signers, v.rule)
	}
	if len(out.hashes) == 0 {
		return nil, errPolicy
	}
	return out, nil
}

// blockedDriver đối chiếu một file .sys đang mở với danh sách chặn.
func blockedDriver(h syscall.Handle, path string, d driverFacts) bool {
	list := microsoftBlocklist()
	if list == nil {
		return false
	}
	for _, alg := range []string{"SHA256", "SHA1"} {
		if sum := fileHash(h, alg); sum != nil {
			d.hashes = append(d.hashes, hex.EncodeToString(sum))
		}
	}
	if v := openVersion(path); v != nil {
		d.version = v.fixed()
		d.original, d.internal = v.text("OriginalFilename"), v.text("InternalName")
		d.about, d.product = v.text("FileDescription"), v.text("ProductName")
	}
	return list.blocks(&d)
}

// fileHash là mã băm Authenticode: bỏ qua phần chữ ký, nên ký lại một driver không làm nó khác đi.
func fileHash(h syscall.Handle, alg string) []byte {
	var admin uintptr
	if ok, _, _ := procCatAcquire.Call(uintptr(unsafe.Pointer(&admin)), 0, uintptr(unsafe.Pointer(wide(alg))), 0, 0); ok == 0 {
		return nil
	}
	defer procCatRelease.Call(admin, 0)
	return catalogHash(admin, h)
}

func catalogHash(admin uintptr, h syscall.Handle) []byte {
	hash := make([]byte, 64)
	n := uint32(len(hash))
	syscall.Seek(h, 0, 0)
	if ok, _, _ := procCatHash.Call(admin, uintptr(h), uintptr(unsafe.Pointer(&n)), uintptr(unsafe.Pointer(&hash[0])), 0); ok == 0 || int(n) > len(hash) {
		return nil
	}
	return hash[:n]
}

// chainOf trả về mã băm phần được ký của từng chứng chỉ trong chuỗi.
func chainOf(state uintptr) (certs []string) {
	if state == 0 {
		return nil
	}
	prov, _, _ := procProvData.Call(state)
	if prov == 0 {
		return nil
	}
	s, _, _ := procProvSigner.Call(prov, 0, 0, 0)
	if s == 0 {
		return nil
	}
	const signatureHash = 15
	for i := range min((*provSigner)(unsafe.Pointer(s)).certCount, 16) {
		c, _, _ := procProvCert.Call(s, uintptr(i))
		if c == 0 {
			break
		}
		sum := make([]byte, 64)
		n := uint32(len(sum))
		if ok, _, _ := procCertProperty.Call((*provCert)(unsafe.Pointer(c)).cert, signatureHash, uintptr(unsafe.Pointer(&sum[0])), uintptr(unsafe.Pointer(&n))); ok != 0 {
			certs = append(certs, hex.EncodeToString(sum[:min(int(n), len(sum))]))
		}
	}
	return certs
}

func isDriver(path string) bool { return strings.HasSuffix(strings.ToLower(path), ".sys") }
