package server

import (
	"encoding/json"
	"errors"
	"io/fs"
	"os"
	"path/filepath"
	"slices"
	"sync"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// entry là một thay đổi đã làm, đủ để trả máy về trạng thái cũ.
type entry struct {
	ID      int            `json:"id"`
	At      int64          `json:"at"` // mili giây Unix
	Title   string         `json:"title"`
	Name    string         `json:"name"`
	Changes []model.Change `json:"changes"`
	Undone  bool           `json:"undone,omitempty"`
}

// history giữ nhật ký trên đĩa để còn hoàn tác được sau khi mở lại S-ware hoặc khởi động lại máy.
type history struct {
	file string // trống thì chỉ giữ trong RAM

	mu   sync.Mutex
	all  []entry
	next int
}

const mostEntries = 200

// openHistory đọc nhật ký cũ. File hỏng được đổi tên giữ lại chứ không ghi đè, vì trong đó có thể còn
// trạng thái cần để hoàn tác.
func openHistory(file string) (*history, error) {
	h := &history{file: file, next: 1}
	if file == "" {
		return h, nil
	}
	b, err := os.ReadFile(file)
	if errors.Is(err, fs.ErrNotExist) {
		return h, nil
	} else if err != nil {
		return nil, err
	}
	if json.Unmarshal(b, &h.all) != nil {
		h.all = nil
		return h, os.Rename(file, file+".hong-"+time.Now().Format("20060102-150405"))
	}
	for _, e := range h.all {
		h.next = max(h.next, e.ID+1)
	}
	return h, nil
}

// save ghi ra file tạm rồi đổi tên, để mất điện giữa chừng không làm hỏng nhật ký. Gọi khi đang giữ h.mu.
func (h *history) save() error {
	if h.file == "" {
		return nil
	}
	b, err := json.MarshalIndent(h.all, "", " ")
	if err != nil {
		return err
	}
	return writeFile(h.file, b)
}

func writeFile(file string, b []byte) error {
	if err := os.MkdirAll(filepath.Dir(file), 0o700); err != nil {
		return err
	}
	tmp := file + ".tmp"
	f, err := os.OpenFile(tmp, os.O_CREATE|os.O_TRUNC|os.O_WRONLY, 0o600)
	if err != nil {
		return err
	}
	_, err = f.Write(b)
	if err == nil {
		err = f.Sync()
	}
	if e := f.Close(); err == nil {
		err = e
	}
	if err != nil {
		return err
	}
	return os.Rename(tmp, file)
}

func (h *history) add(e entry) (int, error) {
	h.mu.Lock()
	defer h.mu.Unlock()
	e.ID, e.At = h.next, time.Now().UnixMilli()
	before := h.all
	h.all = append(slices.Clone(before), e)
	if len(h.all) > mostEntries {
		h.all = h.all[len(h.all)-mostEntries:]
	}
	if err := h.save(); err != nil {
		h.all = before
		return 0, err
	}
	h.next++
	return e.ID, nil
}

// finish bỏ các bước chưa làm được. Không rõ đã làm tới đâu thì giữ nguyên: lúc hoàn tác, bước nào chưa
// làm sẽ tự được bỏ qua vì đã ở trạng thái cũ.
func (h *history) finish(id, done int, err error) {
	if err == nil {
		return
	}
	h.mu.Lock()
	defer h.mu.Unlock()
	i := slices.IndexFunc(h.all, func(e entry) bool { return e.ID == id })
	if i < 0 || errors.Is(err, model.ErrSlow) {
		return
	}
	if done == 0 {
		h.all = slices.Delete(slices.Clone(h.all), i, i+1)
	} else if done < len(h.all[i].Changes) {
		h.all[i].Changes = h.all[i].Changes[:done]
	}
	h.save()
}

func (h *history) undone(id int) {
	h.mu.Lock()
	defer h.mu.Unlock()
	for i := range h.all {
		if h.all[i].ID == id {
			h.all[i].Undone = true
		}
	}
	h.save()
}

func (h *history) get(id int) (entry, bool) {
	h.mu.Lock()
	defer h.mu.Unlock()
	for _, e := range h.all {
		if e.ID == id {
			return e, true
		}
	}
	return entry{}, false
}

func (h *history) list() []entry {
	h.mu.Lock()
	defer h.mu.Unlock()
	out := make([]entry, 0, len(h.all))
	for i := len(h.all) - 1; i >= 0; i-- {
		out = append(out, h.all[i])
	}
	return out
}
