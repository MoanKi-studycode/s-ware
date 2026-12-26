package main

import (
	"bytes"
	"debug/pe"
	"encoding/binary"
	"encoding/xml"
	"io"
	"testing"

	"github.com/MoanKi-studycode/s-ware/assets"
	"github.com/MoanKi-studycode/s-ware/internal/server"
)

// Đọc lại bằng bộ đọc PE của Go và đi hết cây tài nguyên, như Windows sẽ làm.
func TestResources(t *testing.T) {
	obj, err := resources(assets.Icon, server.Version, "S-ware.exe")
	if err != nil {
		t.Fatal(err)
	}
	f, err := pe.NewFile(bytes.NewReader(obj))
	if err != nil {
		t.Fatal(err)
	}
	s := f.Section(".rsrc")
	if s == nil {
		t.Fatal("thiếu phần .rsrc")
	}
	data, err := s.Data()
	if err != nil {
		t.Fatal(err)
	}
	le := binary.LittleEndian
	got := map[[2]uint32][]byte{}
	var leaves []uint32
	var walk func(off uint32, path []uint32)
	walk = func(off uint32, path []uint32) {
		last := int64(-1)
		for i := range uint32(le.Uint16(data[off+14:])) {
			id, to := le.Uint32(data[off+16+8*i:]), le.Uint32(data[off+20+8*i:])
			if int64(id) <= last {
				t.Errorf("mục %v không xếp tăng dần", append(path, id))
			}
			last = int64(id)
			next := append(path[:len(path):len(path)], id)
			if to&0x80000000 != 0 {
				walk(to&^0x80000000, next)
				continue
			}
			leaves = append(leaves, to)
			at, n := le.Uint32(data[to:]), le.Uint32(data[to+4:])
			got[[2]uint32{next[0], next[1]}] = data[at : at+n]
		}
	}
	walk(0, nil)

	if len(s.Relocs) != len(leaves) {
		t.Fatalf("có %d địa chỉ cần sửa, muốn %d", len(s.Relocs), len(leaves))
	}
	for i, r := range s.Relocs {
		if r.VirtualAddress != leaves[i] || r.Type != 3 || r.SymbolTableIndex != 0 {
			t.Errorf("địa chỉ cần sửa %d sai: %+v", i, r)
		}
	}
	group := got[[2]uint32{rtGroupIcon, 1}]
	n := int(le.Uint16(assets.Icon[4:]))
	if len(group) != 6+14*n {
		t.Fatalf("bảng nhóm biểu tượng dài %d byte cho %d hình", len(group), n)
	}
	for i := range n {
		e := group[6+14*i:]
		if img := got[[2]uint32{rtIcon, uint32(le.Uint16(e[12:]))}]; len(img) == 0 || len(img) != int(le.Uint32(e[8:])) {
			t.Errorf("hình %d dài %d byte, bảng ghi %d", i+1, len(img), le.Uint32(e[8:]))
		}
	}
	v := got[[2]uint32{rtVersion, 1}]
	if len(v) == 0 || int(le.Uint16(v)) != len(v) || !bytes.Contains(v, utf16z(server.Version)) {
		t.Error("thông tin phiên bản sai")
	}
	m := got[[2]uint32{rtManifest, 1}]
	if !bytes.Contains(m, []byte(`level="asInvoker"`)) {
		t.Error("manifest phải giữ quyền của người mở, không tự xin quyền quản trị")
	}
	for d := xml.NewDecoder(bytes.NewReader(m)); ; {
		if _, err := d.Token(); err == io.EOF {
			break
		} else if err != nil {
			t.Fatal("manifest không phải XML hợp lệ:", err)
		}
	}
}

func TestParseVersion(t *testing.T) {
	if v, err := parseVersion("1.22.3-rc.1"); err != nil || v != [4]uint16{1, 22, 3, 0} {
		t.Errorf("được %v, %v", v, err)
	}
	for _, bad := range []string{"", "1.2", "1.2.3.4", "v1.2.3", "1.2.70000"} {
		if _, err := parseVersion(bad); err == nil {
			t.Errorf("%q phải bị từ chối", bad)
		}
	}
}

func TestIconsReject(t *testing.T) {
	short := bytes.Clone(assets.Icon[:len(assets.Icon)-1])
	for _, bad := range [][]byte{nil, []byte("không phải biểu tượng"), assets.Icon[:10], short} {
		if _, _, err := icons(bad); err == nil {
			t.Errorf("biểu tượng hỏng dài %d byte phải bị từ chối", len(bad))
		}
	}
}

func TestVersionFor(t *testing.T) {
	for tag, want := range map[string]string{"": "0.1.0", "v0.1.0": "0.1.0", "v0.1.0-rc.12": "0.1.0-rc.12"} {
		if got, err := versionFor(tag, "0.1.0"); err != nil || got != want {
			t.Errorf("%q: được %q, %v", tag, got, err)
		}
	}
	for _, bad := range []string{"0.1.0", "v0.1.1", "v0.1.0-rc.0", "v0.1.0-beta", "v0.1.0-rc.1 -X a=b", "v0.1.01"} {
		if got, err := versionFor(bad, "0.1.0"); err == nil {
			t.Errorf("%q phải bị từ chối, được %q", bad, got)
		}
	}
}
