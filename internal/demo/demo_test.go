package demo

import (
	"errors"
	"testing"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/engine"
	"github.com/MoanKi-studycode/s-ware/internal/model"
)

func clock() (func() time.Time, func(time.Duration)) {
	t := time.Date(2026, 12, 25, 8, 0, 0, 0, time.UTC)
	return func() time.Time { return t }, func(d time.Duration) { t = t.Add(d) }
}

func find(st *model.State, path string) *model.Row {
	for i := range st.Rows {
		if st.Rows[i].Path == path {
			return &st.Rows[i]
		}
	}
	return nil
}

const fake = home + `AppData\Local\Temp\svchost.exe`

func run(m *Machine, step func(time.Duration), n int) *model.State {
	e := engine.New()
	var st *model.State
	for range n {
		s, _ := m.Sample()
		st = e.Feed(s)
		step(2 * time.Second)
	}
	return st
}

func TestStrangeMachine(t *testing.T) {
	now, step := clock()
	st := run(newAt(true, now), step, 15)
	r := find(st, fake)
	if r == nil || r.CPU < 25 || r.System || r.Locked {
		t.Fatalf("svchost giả phải ngốn CPU và không được coi là của Windows: %+v", r)
	}
	if find(st, home+`AppData\Roaming\WinUpdate\updater.exe`) == nil {
		t.Fatal("chương trình xuất hiện muộn chưa có mặt")
	}
}

func TestCleanMachine(t *testing.T) {
	now, step := clock()
	st := run(newAt(false, now), step, 15)
	if find(st, fake) != nil {
		t.Fatal("máy sạch không được có chương trình lạ")
	}
	if !st.Ready || st.CPU <= 0 || st.CPU > 30 || st.Machine.MemUsed >= st.Machine.MemTotal {
		t.Fatalf("số liệu máy sạch không hợp lý: CPU %v, RAM %v/%v", st.CPU, st.Machine.MemUsed, st.Machine.MemTotal)
	}
}

func TestActions(t *testing.T) {
	now, step := clock()
	m := newAt(true, now)
	st := run(m, step, 3)
	id := find(st, fake).ID
	if err := m.Suspend(id); err != nil {
		t.Fatal(err)
	}
	if r := find(run(m, step, 2), fake); !r.Suspended || r.CPU != 0 {
		t.Fatalf("đang tạm dừng thì không được dùng CPU: %+v", r)
	}
	if err := errors.Join(m.Resume(id), m.Stop(id)); err != nil {
		t.Fatal(err)
	}
	if err := m.Stop(id); !errors.Is(err, model.ErrGone) {
		t.Fatalf("muốn ErrGone, được %v", err)
	}
	if err := m.Stop(find(st, sys32+"lsass.exe").ID); !errors.Is(err, model.ErrLocked) {
		t.Fatalf("tiến trình lõi phải bị khóa, được %v", err)
	}
}
