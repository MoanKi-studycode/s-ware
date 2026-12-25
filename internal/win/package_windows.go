package win

import (
	"bytes"
	"crypto/sha256"
	"encoding/asn1"
	"encoding/base64"
	"encoding/xml"
	"errors"
	"io"
	"strings"
	"syscall"
	"unsafe"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// Nhiều ứng dụng Store không ký từng file .exe. Thay vào đó, cả gói được ký: AppxSignature.p7x ký mã
// băm của AppxBlockMap.xml, còn file này ghi mã băm từng khúc 64 KB của mọi file trong gói. S-ware đi
// theo đúng chuỗi đó, nên một file .exe bị thay sẽ không khớp dù vẫn nằm trong thư mục của gói.

const blockSize = 64 << 10

var errPackage = errors.New("gói không hợp lệ")

// packageDir tách "...\WindowsApps\<gói>\<file>" thành thư mục gói và tên file bên trong.
func packageDir(nt string) (dir, inside, name string) {
	const mark = `\windowsapps\`
	i := strings.Index(strings.ToLower(nt), mark)
	if i < 0 {
		return "", "", ""
	}
	name, inside, ok := strings.Cut(nt[i+len(mark):], `\`)
	if !ok || strings.Count(name, "_") != 4 {
		return "", "", ""
	}
	return nt[:i+len(mark)] + name, inside, name
}

// checkPackage trả về chữ ký của gói nếu nội dung của file h khớp với bản kê đã ký.
func checkPackage(dir, inside string, h syscall.Handle) model.Signature {
	unknown := model.Signature{State: model.SigUnknown}
	seal, close, err := openNT(dir + `\AppxSignature.p7x`)
	if err != nil {
		return unknown
	}
	defer close()
	raw, err := readAll(seal, 4<<20)
	if err != nil {
		return unknown
	}
	const inFile = 1
	f := trustFile{path: wide(`\\?\GLOBALROOT` + dir + `\AppxSignature.p7x`), file: seal}
	f.size = uint32(unsafe.Sizeof(f))
	sig, root, _ := verifyRoot(inFile, unsafe.Pointer(&f))
	if sig.State != model.SigValid {
		return sig
	}
	want, err := mapDigest(raw)
	if err != nil {
		return unknown
	}
	list, err := readNT(dir+`\AppxBlockMap.xml`, 64<<20)
	if err != nil {
		return unknown
	}
	if sum := sha256.Sum256(list); !bytes.Equal(sum[:], want) {
		return model.Signature{State: model.SigBroken, Signer: sig.Signer}
	}
	syscall.Seek(h, 0, 0)
	switch ok, err := matches(list, inside, handleReader(h)); {
	case err != nil:
		return unknown
	case !ok:
		return model.Signature{State: model.SigBroken, Signer: sig.Signer}
	}
	sig.Package = true
	// Chứng chỉ do Store cấp chỉ ghi một mã số. Tên hãng nằm trong bản kê của gói, và chỉ đáng tin khi
	// Microsoft đã duyệt gói; gói cài ngoài Store thì tự khai tên gì cũng được.
	if root && !sig.Microsoft {
		if b, err := readNT(dir+`\AppxManifest.xml`, 4<<20); err == nil {
			if ok, err := matches(list, "AppxManifest.xml", bytes.NewReader(b)); err == nil && ok {
				var m struct {
					Properties struct{ PublisherDisplayName string }
				}
				if xml.Unmarshal(b, &m) == nil && m.Properties.PublisherDisplayName != "" && !strings.HasPrefix(m.Properties.PublisherDisplayName, "ms-resource:") {
					sig.Signer = m.Properties.PublisherDisplayName
				}
			}
		}
	}
	return sig
}

// mapDigest lấy mã băm của AppxBlockMap.xml ra khỏi phần đã được ký. Phải đọc đúng cấu trúc PKCS #7:
// tìm chữ "AXBM" ở bất kỳ đâu trong file thì kẻ xấu chỉ cần chèn thêm một đoạn giả ở phần không ký.
func mapDigest(p7x []byte) ([]byte, error) {
	der, ok := bytes.CutPrefix(p7x, []byte("PKCX"))
	if !ok {
		return nil, errPackage
	}
	var outer []asn1.RawValue // ContentInfo: loại, rồi tới [0] bọc SignedData
	if _, err := asn1.Unmarshal(der, &outer); err != nil || len(outer) != 2 {
		return nil, errPackage
	}
	var parts, info []asn1.RawValue
	if _, err := asn1.Unmarshal(outer[1].Bytes, &parts); err != nil || len(parts) < 3 {
		return nil, errPackage
	}
	if _, err := asn1.Unmarshal(parts[2].FullBytes, &info); err != nil || len(info) != 2 {
		return nil, errPackage
	}
	var spc []asn1.RawValue // SpcIndirectDataContent: dữ liệu, rồi tới mã băm
	if _, err := asn1.Unmarshal(info[1].Bytes, &spc); err != nil || len(spc) != 2 {
		return nil, errPackage
	}
	var digest []asn1.RawValue
	if _, err := asn1.Unmarshal(spc[1].FullBytes, &digest); err != nil || len(digest) != 2 || digest[1].Tag != asn1.TagOctetString {
		return nil, errPackage
	}
	b, ok := bytes.CutPrefix(digest[1].Bytes, []byte("APPX"))
	for ok && len(b) >= 4+sha256.Size {
		if string(b[:4]) == "AXBM" {
			return b[4 : 4+sha256.Size], nil
		}
		b = b[4+sha256.Size:]
	}
	return nil, errPackage
}

// matches so nội dung của một file với các mã băm trong AppxBlockMap.xml.
func matches(list []byte, inside string, r io.Reader) (bool, error) {
	dec := xml.NewDecoder(bytes.NewReader(list))
	dec.CharsetReader = func(_ string, r io.Reader) (io.Reader, error) { return r, nil }
	attr := func(e xml.StartElement, name string) string {
		for _, a := range e.Attr {
			if a.Name.Local == name {
				return a.Value
			}
		}
		return ""
	}
	buf := make([]byte, blockSize)
	for {
		tok, err := dec.Token()
		if err == io.EOF {
			return false, errPackage // bản kê không nhắc tới file này
		} else if err != nil {
			return false, err
		}
		e, ok := tok.(xml.StartElement)
		if !ok {
			continue
		}
		if e.Name.Local == "BlockMap" && attr(e, "HashMethod") != "http://www.w3.org/2001/04/xmlenc#sha256" {
			return false, errPackage
		}
		if e.Name.Local != "File" || !strings.EqualFold(attr(e, "Name"), inside) {
			continue
		}
		var file struct {
			Block []struct {
				Hash string `xml:",attr"`
			}
		}
		if err := dec.DecodeElement(&file, &e); err != nil {
			return false, err
		}
		for _, b := range file.Block {
			n, err := io.ReadFull(r, buf)
			if err != nil && err != io.ErrUnexpectedEOF && err != io.EOF {
				return false, err
			}
			sum := sha256.Sum256(buf[:n])
			if n == 0 || base64.StdEncoding.EncodeToString(sum[:]) != b.Hash {
				return false, nil
			}
		}
		n, err := r.Read(buf[:1])
		return n == 0 && (err == io.EOF || err == nil), nil // dư dữ liệu nghĩa là file đã bị nối thêm
	}
}

type handleReader syscall.Handle

func (h handleReader) Read(b []byte) (int, error) {
	n, err := syscall.Read(syscall.Handle(h), b)
	if n == 0 && err == nil && len(b) > 0 {
		return 0, io.EOF
	}
	return max(n, 0), err
}

// openNT mở file chỉ đọc bằng đường dẫn của nhân.
func openNT(nt string) (syscall.Handle, func(), error) {
	h, err := syscall.CreateFile(wide(`\\?\GLOBALROOT`+nt), syscall.GENERIC_READ,
		syscall.FILE_SHARE_READ|syscall.FILE_SHARE_WRITE|syscall.FILE_SHARE_DELETE, nil, syscall.OPEN_EXISTING, 0, 0)
	return h, func() { syscall.CloseHandle(h) }, err
}

func readAll(h syscall.Handle, most int64) ([]byte, error) {
	b, err := io.ReadAll(io.LimitReader(handleReader(h), most+1))
	if err == nil && int64(len(b)) > most {
		err = errPackage
	}
	return b, err
}

func readNT(nt string, most int64) ([]byte, error) {
	h, close, err := openNT(nt)
	if err != nil {
		return nil, err
	}
	defer close()
	return readAll(h, most)
}
