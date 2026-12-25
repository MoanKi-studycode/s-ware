package win

import (
	"encoding/binary"
	"testing"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

func TestNVMeLog(t *testing.T) {
	b := make([]byte, 512)
	le := binary.LittleEndian
	b[0], b[3], b[4], b[5] = 1, 8, 10, 104
	le.PutUint16(b[1:], 316)
	le.PutUint64(b[32:], 1000)
	le.PutUint64(b[48:], 2000)
	le.PutUint64(b[128:], 17212)
	le.PutUint64(b[144:], 143)
	le.PutUint64(b[160:], 5)
	var p model.Part
	parseNVMe(b, &p)
	if p.Critical != 1 || p.Temp != 43 || *p.Wear != 104 || *p.Spare != 8 || p.SpareMin != 10 {
		t.Errorf("tình trạng: %+v", p)
	}
	if p.Read != 512e6 || p.Written != 1024e6 || p.Hours != 17212 || p.Unsafe != 143 || p.Errors != 5 {
		t.Errorf("số liệu: %+v", p)
	}
	for i := range b { // ổ trả về toàn 0xFF: số phải bị chặn lại, không được tràn thành số nhỏ
		b[i] = 0xFF
	}
	parseNVMe(b, &p)
	if p.Written < 1<<60 {
		t.Errorf("tràn số: %d", p.Written)
	}
	var none model.Part
	parseNVMe(b[:100], &none)
	if none.Wear != nil {
		t.Error("trang nhật ký bị cắt cụt mà vẫn có số")
	}
}

func TestBatteryInfo(t *testing.T) {
	le := binary.LittleEndian
	info, status := make([]byte, 36), make([]byte, 16)
	le.PutUint32(info, 0x80000000)
	le.PutUint32(info[12:], 50000)
	le.PutUint32(info[16:], 43000)
	le.PutUint32(info[32:], 212)
	le.PutUint32(status, 1|4)
	le.PutUint32(status[4:], 21500)
	p, ok := parseBattery(info, status)
	if !ok || p.Design != 50000 || p.Full != 43000 || p.Cycles != 212 || p.Charge == nil || *p.Charge != 50 || p.Power != "charging" {
		t.Errorf("%+v", p)
	}
	le.PutUint32(status[4:], 0xFFFFFFFF) // BATTERY_UNKNOWN_CAPACITY
	if p, _ := parseBattery(info, status); p.Charge != nil {
		t.Error("không biết lượng pin mà vẫn hiện phần trăm")
	}
	le.PutUint32(info, 0x80000000|0x40000000)
	if p, _ := parseBattery(info, nil); p.Design != 0 || p.Full != 0 {
		t.Error("pin chỉ báo phần trăm thì không được coi là dung lượng thật")
	}
	le.PutUint32(info, 0)
	if _, ok := parseBattery(info, status); ok {
		t.Error("pin của thiết bị ngoài không phải pin máy")
	}
	if _, ok := parseBattery(nil, nil); ok {
		t.Error("không có dữ liệu")
	}
}

func TestSMBIOSMemory(t *testing.T) {
	stick := func(size uint16, extended uint32, slot string) []byte {
		b := make([]byte, 0x22)
		b[0], b[1] = 17, 0x22
		binary.LittleEndian.PutUint16(b[0x0C:], size)
		b[0x10], b[0x12], b[0x17], b[0x1A] = 1, 26, 2, 3
		binary.LittleEndian.PutUint16(b[0x15:], 3600)
		binary.LittleEndian.PutUint32(b[0x1C:], extended)
		binary.LittleEndian.PutUint16(b[0x20:], 3200)
		return append(b, slot+"\x00Hãng\x00Mã 1  \x00\x00"...)
	}
	raw := append(make([]byte, 8), 1, 4, 0, 0, 0, 0) // một mục không có chuỗi
	raw = append(raw, stick(16384, 0, "A1")...)
	raw = append(raw, stick(0, 0, "A2")...) // khe trống
	raw = append(raw, stick(0x7FFF, 65536, "B1")...)
	raw = append(raw, 127, 4, 0, 0, 0, 0)
	got := parseSMBIOS(raw)
	if len(got) != 2 {
		t.Fatalf("%+v", got)
	}
	if p := got[0]; p.Size != 16<<30 || p.Slot != "A1" || p.Media != "DDR4" || p.Speed != 3200 || p.Rated != 3600 || p.Maker != "Hãng" || p.Model != "Mã 1" {
		t.Errorf("%+v", p)
	}
	if got[1].Size != 64<<30 || got[1].Slot != "B1" {
		t.Errorf("%+v", got[1])
	}
	for n := range raw { // bảng hỏng không được làm sập chương trình
		parseSMBIOS(raw[:n])
	}
}
