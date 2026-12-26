// Package lang giữ câu chữ mà phần Go tự hiện ra: hộp xác nhận, khay hệ thống và báo lỗi khi khởi động.
// Câu chữ của giao diện nằm trong web/vi.js và web/en.js.
package lang

import "sync/atomic"

// Text là toàn bộ câu chữ của một thứ tiếng. Thêm trường thì phải thêm ở mọi file ngôn ngữ, test sẽ nhắc.
type Text struct {
	Stopped, OtherStuck, NoBrowser, NoHistory, NoTrust, UsedLink string
	Open, Quit                                                   string
	IconShows, PanelShows, Heaviest, Decimal                     string
	Metrics                                                      map[string]string

	Stop, StopNote, Suspend, SuspendNote, Resume, ResumeNote string
	// Phần sau đây là mẫu cho fmt.Sprintf.
	Program, Programs, MorePrograms, Processes, NoPath string

	Titles                          map[string]string // loại và trạng thái mới -> tên thao tác
	Notes                           map[string]string
	Security, Unknown, Admin        string
	CanUndo, Dependents, MoreOthers string

	Undo, UndoAsk, PastStartup, StartType string
	StartTypes, States                    map[string]string

	Trust, TrustAsk string

	NewTitle, NewMany, NewUnknown string
	NewKinds                      map[string]string // loại mục -> câu báo, có %s là tên

	MoreItems, AlsoStops, BatchAsk string

	GameMode, GameOn, GameOnAsk, GameNote, GameOff, GameOffAsk, GameNoPick, GameLeft string

	LinuxOff, LinuxAsk, LinuxNone, LinuxStops, LinuxApps, LinuxNote, LinuxHeld, LinuxHeldAsk string

	Clean, CleanAsk, CleanNote, Bin, BinAsk string
	Junk                                    map[string]string

	Setup, PickFolder, InstallAsk, UpdateAsk, InstallFailed, Declined string
	Remove, RemoveAsk, RemoveDone                                     string
}

var (
	all     = map[string]*Text{"vi": &vi, "en": &en}
	current atomic.Pointer[Text]
)

// Set đổi ngôn ngữ. Mã lạ thì về tiếng Việt.
func Set(code string) {
	t, ok := all[code]
	if !ok {
		t = &vi
	}
	current.Store(t)
}

// Known cho biết có bản dịch cho mã này không.
func Known(code string) bool { _, ok := all[code]; return ok }

func Now() *Text {
	if t := current.Load(); t != nil {
		return t
	}
	return &vi
}

// Title dịch tên thao tác đã lưu trong nhật ký, kể cả khi lúc lưu đang dùng thứ tiếng khác.
func Title(saved string) string {
	for _, t := range all {
		for key, title := range t.Titles {
			if title == saved {
				return Now().Titles[key]
			}
		}
	}
	return saved
}
