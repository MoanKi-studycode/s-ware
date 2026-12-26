package win

import "unsafe"

var (
	procVirtualQuery  = kernel32.NewProc("VirtualQuery")
	procVirtualUnlock = kernel32.NewProc("VirtualUnlock")
)

// memoryRegion là MEMORY_BASIC_INFORMATION.
type memoryRegion struct {
	base, allocation uintptr
	firstProtect     uint32
	partition        uint16
	size             uintptr
	state, protect   uint32
	kind             uint32
}

// idleBuffer là kích thước vùng đệm mà thư viện mã hóa của Go dành cho chế độ FIPS. S-ware không bật chế độ đó.
const idleBuffer = 32 << 20

// spareMemory tìm phần dữ liệu của chính S-ware có chứa vùng đệm nói trên. Trang nào đã bị đọc thì Windows ghi quyền khác đi, nên
// phải gộp các đoạn liền nhau.
func spareMemory() (base, size uintptr) {
	const committed, image, readWrite, writeCopy = 0x1000, 0x1000000, 0x4, 0x8
	at, _, _ := procGetModuleHandle.Call(0)
	start := at
	for {
		var r memoryRegion
		n, _, _ := procVirtualQuery.Call(at, uintptr(unsafe.Pointer(&r)), unsafe.Sizeof(r))
		if n == 0 || r.allocation != start {
			break
		}
		if r.state == committed && r.kind == image && (r.protect == readWrite || r.protect == writeCopy) {
			if size == 0 {
				base = r.base
			}
			size += r.size
		} else if size >= idleBuffer {
			break
		} else {
			size = 0
		}
		at = r.base + r.size
	}
	if size < idleBuffer {
		return 0, 0
	}
	return base, size
}

// dropSpare trả vùng đệm đó lại cho Windows. S-ware không bao giờ đọc tới nó, nhưng phần mềm diệt virus đọc khi quét một
// file .exe mới, và từ đó nó chiếm 32 MB RAM cho tới lúc S-ware thoát. Vài biến khác nằm chung vùng sẽ tự được nạp lại.
func dropSpare() {
	if base, size := spareMemory(); base != 0 {
		// Gọi trên vùng chưa bị khóa thì hàm này báo lỗi, nhưng vẫn đưa vùng đó ra khỏi RAM. Microsoft có ghi cách dùng này.
		procVirtualUnlock.Call(base, size)
	}
}
