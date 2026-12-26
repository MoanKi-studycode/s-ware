package win

import (
	"slices"
	"testing"
	"unsafe"
)

func TestShellSpareMemory(t *testing.T) {
	base, size := spareMemory()
	if base == 0 {
		t.Fatal("không thấy vùng đệm; nếu bản Go mới đã bỏ nó thì xóa dropSpare")
	}
	// Đọc hết vùng, đúng như một phần mềm diệt virus đang quét.
	sum := byte(0)
	for at := uintptr(0); at < size; at += 4096 {
		sum |= *(*byte)(unsafe.Add(*(*unsafe.Pointer)(unsafe.Pointer(&base)), at))
	}
	before := workingSet(t)
	dropSpare()
	if after := workingSet(t); before-after < idleBuffer*3/4 {
		t.Errorf("RAM chỉ giảm từ %d xuống %d MB (%d)", before>>20, after>>20, sum)
	}
}

func workingSet(t *testing.T) int64 {
	t.Helper()
	var c struct {
		size, faults                                                             uint32
		peak, now, peakPaged, paged, peakNonPaged, nonPaged, pagefile, peakPagef uintptr
	}
	c.size = uint32(unsafe.Sizeof(c))
	const self = ^uintptr(0)
	if r, _, err := kernel32.NewProc("K32GetProcessMemoryInfo").Call(self, uintptr(unsafe.Pointer(&c)), unsafe.Sizeof(c)); r == 0 {
		t.Fatal(err)
	}
	return int64(c.now)
}

func TestShellRunningLinux(t *testing.T) {
	known := []string{"Ubuntu", "docker-desktop", "Đồ án"}
	if got := runningLinux("Ubuntu\r\nĐồ án\r\n", known); !slices.Equal(got, []string{"Ubuntu", "Đồ án"}) {
		t.Errorf("được %q", got)
	}
	if got := runningLinux("There are no running distributions.\r\n", known); got == nil || len(got) != 0 {
		t.Errorf("câu thông báo bị coi là tên bản Linux: %q", got)
	}
}
