package demo

import (
	"context"
	"slices"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// Autoruns báo có mục mới sau khi máy giả chạy được một lúc.
func (m *Machine) Autoruns() <-chan string { return m.changes }

// count giả vờ xem từng file, để thử thanh tiến độ và nút Ngừng.
func count(ctx context.Context, seen func(int)) error {
	for i := range 12 {
		select {
		case <-ctx.Done():
			return ctx.Err()
		case <-time.After(150 * time.Millisecond):
			seen((i + 1) * 1840)
		}
	}
	return nil
}

func (m *Machine) Junk(ctx context.Context, seen func(int)) ([]model.Junk, error) {
	if err := count(ctx, seen); err != nil {
		return nil, err
	}
	m.mu.Lock()
	defer m.mu.Unlock()
	out := []model.Junk{
		{Kind: "temp", Bytes: 3400 * mb, Files: 18211, Kept: 420 * mb}, {Kind: "crash", Bytes: 610 * mb, Files: 14}, {Kind: "shader", Bytes: 280 * mb, Files: 902, Kept: 1300 * mb},
		{Kind: "browser", Bytes: 910 * mb, Files: 7120, Open: []string{"Google Chrome"}}, {Kind: "bin", Bytes: 1200 * mb, Files: 41},
	}
	for i := range out {
		if m.gone[out[i].Kind] {
			out[i].Bytes, out[i].Files = 0, 0
		}
	}
	return out, nil
}

func (m *Machine) Clean(ctx context.Context, kinds []string) (uint64, error) {
	list, err := m.Junk(ctx, func(int) {})
	if err != nil {
		return 0, err
	}
	m.mu.Lock()
	defer m.mu.Unlock()
	freed := uint64(0)
	for _, x := range list {
		if slices.Contains(kinds, x.Kind) {
			freed += x.Bytes
			m.gone[x.Kind] = true
		}
	}
	return freed, nil
}

func (m *Machine) Hunt(ctx context.Context, seen func(int)) ([]model.Stray, error) {
	if err := count(ctx, seen); err != nil {
		return nil, err
	}
	m.mu.Lock()
	defer m.mu.Unlock()
	out := []model.Stray{{Path: home + `Downloads\ChromeSetup.exe`, File: fileOf(`chrome.exe`, false)}, {Path: home + `Downloads\congcu.exe`, File: fileOf("congcu.exe", false)}}
	if m.odd {
		out = append(out,
			model.Stray{Path: home + `AppData\Roaming\dllhelper.exe`, Lair: true, Hidden: true, File: fileOf("dllhelper.exe", false)},
			model.Stray{Path: home + `Downloads\anh-cuoi.jpg`, Posing: true, File: fileOf("anh-cuoi.jpg", false)},
			model.Stray{Path: home + `Downloads\hop-dong.pdf.exe`, File: fileOf("hop-dong.pdf.exe", false)})
	}
	return slices.DeleteFunc(out, func(x model.Stray) bool { return m.gone[x.Path] }), nil
}

func (m *Machine) Trash(x model.Stray) error {
	m.mu.Lock()
	defer m.mu.Unlock()
	m.gone[x.Path] = true
	return nil
}

func (m *Machine) Settings(string) error { return nil }
