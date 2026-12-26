package main

import (
	"bytes"
	"encoding/binary"
	"fmt"
	"strconv"
	"strings"
	"unicode/utf16"
)

// File này tự tạo phần tài nguyên của Windows vì Go không có sẵn công cụ, còn windres và rc.exe
// thì không phải máy nào cũng có.

const (
	rtIcon      = 3
	rtGroupIcon = 14
	rtVersion   = 16
	rtManifest  = 24

	langNeutral = 0
	langViet    = 0x042A
)

// manifest: asInvoker để S-ware không bao giờ tự xin quyền quản trị; Common-Controls 6 để hộp xác nhận
// theo giao diện hiện tại của Windows; PerMonitorV2 để hộp báo lỗi lúc khởi động không bị nhòe.
const manifest = `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="S-ware" version="%s" processorArchitecture="amd64"/>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>
`

type resource struct {
	kind, id, lang uint32
	data           []byte
}

// resources trả về nội dung file .syso.
func resources(ico []byte, version, file string) ([]byte, error) {
	nums, err := parseVersion(version)
	if err != nil {
		return nil, err
	}
	list, group, err := icons(ico)
	if err != nil {
		return nil, err
	}
	four := fmt.Sprintf("%d.%d.%d.%d", nums[0], nums[1], nums[2], nums[3])
	list = append(list,
		resource{rtGroupIcon, 1, langNeutral, group},
		resource{rtVersion, 1, langViet, versionInfo(version, file, nums)},
		resource{rtManifest, 1, langNeutral, fmt.Appendf(nil, manifest, four)})
	return coff(section(list)), nil
}

// parseVersion nhận "0.1.0" hoặc "0.1.0-rc.1". Windows chỉ hiểu bốn số, nên phần sau dấu gạch
// chỉ xuất hiện ở dạng chữ.
func parseVersion(v string) (out [4]uint16, err error) {
	core, _, _ := strings.Cut(v, "-")
	parts := strings.Split(core, ".")
	if len(parts) != 3 {
		return out, fmt.Errorf("số phiên bản %q không có dạng CHÍNH.PHỤ.VÁ", v)
	}
	for i, p := range parts {
		n, err := strconv.ParseUint(p, 10, 16)
		if err != nil {
			return out, fmt.Errorf("số phiên bản %q: %w", v, err)
		}
		out[i] = uint16(n)
	}
	return out, nil
}

// icons tách file .ico thành từng hình và bảng nhóm trỏ tới chúng.
func icons(ico []byte) ([]resource, []byte, error) {
	le := binary.LittleEndian
	if len(ico) < 6 || le.Uint16(ico[2:]) != 1 {
		return nil, nil, fmt.Errorf("app.ico không phải file biểu tượng")
	}
	n := int(le.Uint16(ico[4:]))
	if n == 0 || 6+16*n > len(ico) {
		return nil, nil, fmt.Errorf("app.ico có bảng hình bị hỏng")
	}
	var list []resource
	group := bytes.Clone(ico[:6])
	for i := range n {
		e := ico[6+16*i:][:16]
		size, off := uint64(le.Uint32(e[8:])), uint64(le.Uint32(e[12:]))
		if size == 0 || off+size > uint64(len(ico)) {
			return nil, nil, fmt.Errorf("app.ico: hình %d nằm ngoài file", i+1)
		}
		list = append(list, resource{rtIcon, uint32(i + 1), langNeutral, ico[off : off+size]})
		// Giống mục trong .ico, chỉ thay vị trí 4 byte bằng số hiệu 2 byte.
		group = le.AppendUint16(append(group, e[:12]...), uint16(i+1))
	}
	return list, group, nil
}

// block tạo một khối của VS_VERSIONINFO: độ dài, độ dài giá trị, kiểu, tên, giá trị, các khối con.
// Mọi phần bắt đầu ở vị trí chia hết cho 4.
func block(key string, text bool, value []byte, children ...[]byte) []byte {
	le := binary.LittleEndian
	n, kind := len(value), uint16(0)
	if text {
		n, kind = n/2, 1 // giá trị chữ tính theo ký tự
	}
	b := le.AppendUint16(make([]byte, 2), uint16(n))
	b = pad(append(le.AppendUint16(b, kind), utf16z(key)...))
	b = append(b, value...)
	for _, c := range children {
		b = append(pad(b), c...)
	}
	le.PutUint16(b, uint16(len(b)))
	return b
}

func versionInfo(version, file string, v [4]uint16) []byte {
	le := binary.LittleEndian
	hi, lo := uint32(v[0])<<16|uint32(v[1]), uint32(v[2])<<16|uint32(v[3])
	flags := uint32(0)
	if strings.Contains(version, "-") {
		flags = 2 // VS_FF_PRERELEASE
	}
	var fixed []byte
	for _, x := range []uint32{0xFEEF04BD, 0x10000, hi, lo, hi, lo, 0x3F, flags, 0x40004, 1, 0, 0, 0} {
		fixed = le.AppendUint32(fixed, x)
	}
	var texts [][]byte
	for _, s := range [][2]string{
		{"CompanyName", "MoanKi-studycode"},
		{"FileDescription", "S-ware"},
		{"FileVersion", version},
		{"InternalName", "S-ware"},
		{"LegalCopyright", "MIT License"},
		{"OriginalFilename", file},
		{"ProductName", "S-ware"},
		{"ProductVersion", version},
	} {
		texts = append(texts, block(s[0], true, utf16z(s[1])))
	}
	const unicode = 1200
	return block("VS_VERSION_INFO", false, fixed,
		block("StringFileInfo", true, nil, block(fmt.Sprintf("%04X%04X", langViet, unicode), true, nil, texts...)),
		block("VarFileInfo", true, nil, block("Translation", false, le.AppendUint16(le.AppendUint16(nil, langViet), unicode))))
}

func utf16z(s string) []byte {
	var b []byte
	for _, u := range utf16.Encode([]rune(s + "\x00")) {
		b = binary.LittleEndian.AppendUint16(b, u)
	}
	return b
}

func pad(b []byte) []byte {
	for len(b)%4 != 0 {
		b = append(b, 0)
	}
	return b
}

// section dựng cây tài nguyên ba tầng (loại, số hiệu, ngôn ngữ). list phải xếp sẵn theo loại rồi
// số hiệu, vì Windows tìm bằng chia đôi. Trả về thêm vị trí các địa chỉ cần trình liên kết sửa lại.
func section(list []resource) (data []byte, relocs []uint32) {
	le := binary.LittleEndian
	var kinds [][]resource
	for _, r := range list {
		if k := len(kinds); k > 0 && kinds[k-1][0].kind == r.kind {
			kinds[k-1] = append(kinds[k-1], r)
		} else {
			kinds = append(kinds, []resource{r})
		}
	}
	const head, entry, leaf, sub = 16, 8, 16, 0x80000000
	dir := func(n int) { data = le.AppendUint16(append(data, make([]byte, 14)...), uint16(n)) }
	link := func(id, off uint32) { data = le.AppendUint32(le.AppendUint32(data, id), off) }

	idDirs := uint32(head + entry*len(kinds))
	langDirs := idDirs + uint32(head*len(kinds)+entry*len(list))
	leaves := langDirs + uint32((head+entry)*len(list))
	blobs := leaves + uint32(leaf*len(list))

	dir(len(kinds))
	at := idDirs
	for _, k := range kinds {
		link(k[0].kind, at|sub)
		at += uint32(head + entry*len(k))
	}
	at = langDirs
	for _, k := range kinds {
		dir(len(k))
		for _, r := range k {
			link(r.id, at|sub)
			at += head + entry
		}
	}
	for i, r := range list {
		dir(1)
		link(r.lang, leaves+uint32(leaf*i))
	}
	at = blobs
	for _, r := range list {
		relocs = append(relocs, uint32(len(data)))
		link(at, uint32(len(r.data)))
		link(0, 0)
		at += uint32(len(r.data)+3) &^ 3
	}
	for _, r := range list {
		data = pad(append(data, r.data...))
	}
	return data, relocs
}

// coff gói phần tài nguyên thành file đối tượng AMD64 có một phần .rsrc.
func coff(data []byte, relocs []uint32) []byte {
	const rawAt = 20 + 40
	relocAt := uint32(rawAt + len(data))
	var b bytes.Buffer
	put := func(v ...any) {
		for _, x := range v {
			binary.Write(&b, binary.LittleEndian, x) // bytes.Buffer không trả lỗi
		}
	}
	name := [8]byte{'.', 'r', 's', 'r', 'c'}
	put(uint16(0x8664), uint16(1), uint32(0), relocAt+uint32(10*len(relocs)), uint32(1), uint16(0), uint16(0))
	put(name, uint32(0), uint32(0), uint32(len(data)), uint32(rawAt), relocAt, uint32(0), uint16(len(relocs)), uint16(0),
		uint32(0x40000040)) // dữ liệu chỉ đọc
	b.Write(data)
	for _, off := range relocs {
		put(off, uint32(0), uint16(3)) // IMAGE_REL_AMD64_ADDR32NB
	}
	put(name, uint32(0), uint16(1), uint16(0), uint8(3), uint8(0)) // ký hiệu tĩnh của phần .rsrc
	put(uint32(4))                                                 // bảng chuỗi rỗng
	return b.Bytes()
}
