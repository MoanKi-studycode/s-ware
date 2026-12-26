package server

import (
	"encoding/json"
	"errors"
	"fmt"
	"net/http"
	"os"
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/engine"
	"github.com/MoanKi-studycode/s-ware/internal/lang"
	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// game giữ những chương trình người dùng chọn tạm dừng lúc chơi, và những tiến trình đang bị tạm dừng. Danh sách sau được ghi
// xuống đĩa trước khi tạm dừng: S-ware có bị tắt ngang thì lần mở sau vẫn biết phải cho cái gì chạy lại.
type game struct {
	file string
	busy sync.Mutex

	mu     sync.Mutex
	Picks  []string  `json:"picks"` // đường dẫn viết thường
	Frozen []sleeper `json:"frozen"`
	Since  int64     `json:"since,omitempty"`
}

type sleeper struct {
	ID   model.ID `json:"id"`
	Name string   `json:"name"`
}

const mostPicks = 100

func openGame(file string) *game {
	g := &game{file: file}
	if b, err := os.ReadFile(file); file != "" && err == nil && json.Unmarshal(b, g) != nil {
		g = &game{file: file}
	}
	return g
}

// save gọi khi đang giữ g.mu.
func (g *game) save() error {
	if g.file == "" {
		return nil
	}
	b, err := json.Marshal(g)
	if err != nil {
		return err
	}
	return writeFile(g.file, b)
}

func (g *game) on() bool {
	g.mu.Lock()
	defer g.mu.Unlock()
	return len(g.Frozen) > 0
}

func (g *game) set(frozen []sleeper, since int64) error {
	g.mu.Lock()
	defer g.mu.Unlock()
	g.Frozen, g.Since = frozen, since
	if len(frozen) == 0 {
		g.Since = 0
	}
	return g.save()
}

type gameItem struct {
	engine.Sleeper
	Picked bool `json:"pick,omitempty"`
}

type gameView struct {
	On    bool       `json:"on"`
	Since int64      `json:"since,omitempty"`
	Names []string   `json:"names"` // đang tạm dừng
	Items []gameItem `json:"items"`
}

func (s *Server) gameNow() gameView {
	g := s.game
	g.mu.Lock()
	defer g.mu.Unlock()
	v := gameView{On: len(g.Frozen) > 0, Since: g.Since, Names: []string{}, Items: []gameItem{}}
	for _, f := range g.Frozen {
		if !slices.Contains(v.Names, f.Name) {
			v.Names = append(v.Names, f.Name)
		}
	}
	for _, x := range engine.Sleepers(s.hub.rowsNow()) {
		v.Items = append(v.Items, gameItem{x, slices.Contains(g.Picks, strings.ToLower(x.Path))})
	}
	return v
}

// pick chọn hoặc bỏ chọn một chương trình. Chưa tác động gì nên không cần hỏi.
func (s *Server) pick(w http.ResponseWriter, r *http.Request) {
	var req struct {
		Path string `json:"path"`
		On   bool   `json:"on"`
	}
	if !decode(w, r, &req) {
		return
	}
	key := strings.ToLower(req.Path)
	if req.On && !slices.ContainsFunc(engine.Sleepers(s.hub.rowsNow()), func(x engine.Sleeper) bool { return x.Path == req.Path }) {
		failWith(w, model.ErrGone)
		return
	}
	g := s.game
	g.mu.Lock()
	defer g.mu.Unlock()
	g.Picks = slices.DeleteFunc(g.Picks, func(p string) bool { return p == key })
	if req.On && len(g.Picks) < mostPicks {
		g.Picks = append(g.Picks, key)
	}
	if g.save() != nil {
		fail(w, http.StatusInternalServerError, "unsaved")
		return
	}
	w.WriteHeader(http.StatusNoContent)
}

func (s *Server) setGame(w http.ResponseWriter, r *http.Request) {
	var req struct {
		On bool `json:"on"`
	}
	if !decode(w, r, &req) {
		return
	}
	http.NewResponseController(w).SetReadDeadline(time.Time{})
	left, err := s.Game(req.On)
	switch {
	case errors.Is(err, errBusy):
		fail(w, http.StatusConflict, "busy")
	case errors.Is(err, errCancelled):
		fail(w, http.StatusConflict, "cancelled")
	case errors.Is(err, ErrNoPick):
		fail(w, http.StatusConflict, "nopick")
	case errors.Is(err, errUnsaved):
		fail(w, http.StatusInternalServerError, "history")
	case err != nil:
		failWith(w, err)
	default:
		reply(w, map[string][]string{"left": left})
	}
}

var (
	errBusy      = errors.New("đang có hộp thoại khác")
	errCancelled = errors.New("người dùng không đồng ý")
	// ErrNoPick: người dùng chưa chọn chương trình nào.
	ErrNoPick  = errors.New("chưa chọn chương trình nào")
	errUnsaved = errors.New("không ghi được xuống đĩa")
)

// Playing cho khay hệ thống biết chế độ chơi game đang bật hay tắt.
func (s *Server) Playing() bool { return s.game.on() }

// Game bật hoặc tắt chế độ chơi game sau khi hỏi người dùng. left là tên những chương trình không làm được.
func (s *Server) Game(on bool) (left []string, err error) {
	if !s.game.busy.TryLock() {
		return nil, errBusy
	}
	defer s.game.busy.Unlock()
	words := lang.Now()
	if !on {
		view := s.gameNow()
		if !view.On {
			return nil, nil
		}
		if ok, busy := s.confirm(words.GameOff, words.GameOffAsk+"\n\n"+bullets(view.Names, 15)); busy {
			return nil, errBusy
		} else if !ok {
			return nil, errCancelled
		}
		return s.wake(), nil
	}
	if s.game.on() {
		return nil, model.ErrSame
	}
	var chosen []engine.Sleeper
	var names []string
	for _, x := range s.gameNow().Items {
		if x.Picked {
			chosen, names = append(chosen, x.Sleeper), append(names, x.Name)
		}
	}
	if len(chosen) == 0 {
		return nil, ErrNoPick
	}
	if ok, busy := s.confirm(words.GameOn, words.GameOnAsk+"\n\n"+bullets(names, 15)+"\n"+words.GameNote); busy {
		return nil, errBusy
	} else if !ok {
		return nil, errCancelled
	}
	var plan []sleeper
	for _, x := range chosen {
		for _, id := range x.IDs {
			plan = append(plan, sleeper{id, x.Name})
		}
	}
	since := s.now().UnixMilli()
	if s.game.set(plan, since) != nil {
		s.game.set(nil, 0)
		return nil, errUnsaved // không ghi được đường về thì không đi
	}
	var done []sleeper
	for _, x := range plan {
		switch err := s.opt.Source.Suspend(x.ID); {
		case err == nil:
			done = append(done, x)
		case !errors.Is(err, model.ErrGone) && !slices.Contains(left, x.Name):
			left = append(left, x.Name)
		}
	}
	s.game.set(done, since)
	return left, nil
}

// wake cho mọi thứ chạy tiếp. Tiến trình đã tắt thì bỏ qua; mã tiến trình kèm giờ tạo nên không thể nhầm sang chương trình khác.
func (s *Server) wake() (left []string) {
	s.game.mu.Lock()
	frozen, since := slices.Clone(s.game.Frozen), s.game.Since
	s.game.mu.Unlock()
	var stuck []sleeper
	for _, x := range frozen {
		if err := s.opt.Source.Resume(x.ID); err != nil && !errors.Is(err, model.ErrGone) {
			stuck = append(stuck, x)
			if !slices.Contains(left, x.Name) {
				left = append(left, x.Name)
			}
		}
	}
	if len(frozen) > 0 {
		s.game.set(stuck, since)
	}
	return left
}

// Release cho chạy lại mọi thứ mà chế độ chơi game đã tạm dừng. Gọi khi S-ware thoát, vì sau đó không còn ai làm việc này.
func (s *Server) Release() { s.wake() }

func bullets(names []string, most int) string {
	var b strings.Builder
	for i, n := range names {
		if i == most {
			fmt.Fprintf(&b, lang.Now().MoreItems+"\n", len(names)-most)
			break
		}
		b.WriteString("- " + clip(engine.Clean(n)) + "\n")
	}
	return b.String()
}
