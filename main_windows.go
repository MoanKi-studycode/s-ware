package main

import (
	"cmp"
	"context"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"time"

	"github.com/MoanKi-studycode/s-ware/assets"
	"github.com/MoanKi-studycode/s-ware/internal/lang"
	"github.com/MoanKi-studycode/s-ware/internal/model"
	"github.com/MoanKi-studycode/s-ware/internal/server"
	"github.com/MoanKi-studycode/s-ware/internal/win"
	"github.com/MoanKi-studycode/s-ware/web"
)

func main() {
	win.Harden()
	tune()
	o := parse()
	if o.job != "" {
		os.Exit(win.RunJob(o.job, server.Version))
	}
	var err error
	server.SavedLanguage(win.DataDir())
	if o.demo {
		err = runDemo(o, func(s *server.Server) error { return show(mainFrame(), s.LoginURL, win.OpenWindow) })
	} else if o.remove {
		remove()
	} else if setup == "1" && !win.Installed() {
		err = install(o)
	} else {
		err = run(o)
	}
	if err != nil {
		win.Alert(lang.Now().Stopped + "\n\n" + err.Error())
		os.Exit(1)
	}
}

func run(o options) error {
	if !win.First() {
		if !win.ShowOther() {
			return errors.New(lang.Now().OtherStuck)
		}
		return nil
	}
	frame := mainFrame()
	var tray win.Tray
	s, err := newServer(server.Options{Source: win.NewMachine(), Dir: win.DataDir(), Confirm: win.Confirm, Tell: tray.Tell, Changed: func(key, value string) {
		if key == "theme" {
			frame.SetDark(value == "dark")
		}
	}})
	if err != nil {
		return err
	}
	if theme := s.Pref("theme"); theme != "" {
		frame.Dark = theme == "dark"
	}
	ctx, quit := context.WithCancel(context.Background())
	done := make(chan error, 1)
	open := func() {
		if err := show(frame, s.LoginURL, win.OpenWindow); err != nil {
			win.Alert(err.Error())
		}
	}
	tray.Icon, tray.Open, tray.Get, tray.Set, tray.Watch = assets.Icon, open, s.Pref, s.SetPref, s.Watch
	tray.Go = func(tab string) { s.Goto(tab); open() }
	tray.Playing, tray.Play = s.Playing, func(on bool) { play(s, on) }
	go func() {
		err := serve(ctx, s, func(st *model.State) { tray.Update(glance(st)) })
		if err != nil && ctx.Err() == nil {
			// Vòng thông điệp của khay đang giữ luồng chính, nên báo lỗi và thoát ngay tại đây.
			win.Alert(lang.Now().Stopped + "\n\n" + err.Error())
			os.Exit(1)
		}
		done <- nil
	}()

	if o.printURL {
		fmt.Println(s.LoginURL())
	} else {
		go open()
	}
	err = tray.Run()
	s.Release() // không để chương trình nào đứng im mãi sau khi S-ware thoát
	quit()
	s.Close()
	<-done
	return err
}

// play bật hoặc tắt chế độ chơi game từ khay hệ thống, nơi không có trang nào để báo kết quả.
func play(s *server.Server, on bool) {
	words := lang.Now()
	left, err := s.Game(on)
	if errors.Is(err, server.ErrNoPick) {
		win.Notify(words.GameNoPick)
	} else if len(left) > 0 {
		win.Notify(words.GameLeft + "\n\n" + strings.Join(left, "\n"))
	}
}

func mainFrame() *win.Frame {
	dir := win.DataDir()
	return &win.Frame{Dir: filepath.Join(dir, windowData), Memory: filepath.Join(dir, "vi-tri.json"), Width: 1240, Height: 820, Dark: win.SystemDark()}
}

// windowData là thư mục mà phần hiển thị trang web cất bộ nhớ đệm của nó.
const windowData = "cua-so"

// show mở cửa sổ của S-ware. Máy thiếu WebView2 thì mở bằng Edge hoặc trình duyệt mặc định.
func show(f *win.Frame, url func() string, browser func(url string) error) error {
	if f.Open(url) == nil {
		return nil
	}
	return browser(url())
}

// glance rút gọn trạng thái cho khay hệ thống.
func glance(st *model.State) win.Glance {
	m := st.Machine
	g := win.Glance{CPU: st.Now.CPU, Mem: st.Now.Mem, MemUsed: m.MemUsed, MemTotal: m.MemTotal}
	for _, d := range st.Now.Disks {
		g.Disk = max(g.Disk, d[0])
	}
	for _, n := range st.Now.Nets {
		g.Recv, g.Sent = g.Recv+n[0], g.Sent+n[1]
	}
	names, windowed, cpu := map[string]string{}, map[string]bool{}, map[string]float64{}
	for i := range st.Rows {
		r := &st.Rows[i]
		g.GPU += r.GPU
		cpu[r.Root] += r.CPU
		// Gọi nhóm theo ứng dụng có cửa sổ, vì đó là cái tên người dùng nhận ra.
		if _, named := names[r.Root]; !named || r.Window != "" && !windowed[r.Root] || r.ID.String() == r.Root && !windowed[r.Root] {
			windowed[r.Root] = r.Window != ""
			if names[r.Root] = r.Title; r.Title == "" {
				names[r.Root] = r.Name
			}
		}
	}
	g.GPU = min(g.GPU, 100)
	for root, v := range cpu {
		if v >= 0.5 {
			g.Top = append(g.Top, win.Program{Name: names[root], CPU: v})
		}
	}
	slices.SortFunc(g.Top, func(a, b win.Program) int { return cmp.Or(cmp.Compare(b.CPU, a.CPU), cmp.Compare(a.Name, b.Name)) })
	g.Top = g.Top[:min(len(g.Top), 3)]
	return g
}

// install mở giao diện của bộ cài và thoát khi người dùng đóng nó.
func install(o options) error {
	s, err := server.NewSetup(win.Setup{}, web.Files, win.DataDir(), win.Ask)
	if err != nil {
		return err
	}
	defer s.Close()
	failed := make(chan error, 1)
	go func() { failed <- s.Serve() }()
	if o.printURL {
		fmt.Println(s.LoginURL())
	} else {
		// Bộ cài có thể bị đóng mà không cài gì, nên không để lại dữ liệu trên máy.
		dir, err := os.MkdirTemp("", "S-ware-Setup-")
		if err != nil {
			return err
		}
		defer os.RemoveAll(dir)
		frame := &win.Frame{Dir: dir, Width: 700, Height: 640, Dark: win.SystemDark()}
		if theme := s.Pref("theme"); theme != "" {
			frame.Dark = theme == "dark"
		}
		if err := show(frame, s.LoginURL, win.OpenSetup); err != nil {
			return err
		}
	}
	closed := make(chan struct{})
	go func() { s.Wait(2*time.Minute, 5*time.Second); close(closed) }()
	select {
	case err := <-failed:
		return err
	case <-closed:
		return nil
	}
}

func remove() {
	words := lang.Now()
	if win.Ask(words.Remove, fmt.Sprintf(words.RemoveAsk, win.DataDir())) && report(win.Uninstall()) {
		os.RemoveAll(filepath.Join(win.DataDir(), windowData)) // chỉ là bộ nhớ đệm; nhật ký thay đổi thì giữ lại
		win.Notify(words.RemoveDone)
	}
}

func report(err error) bool {
	switch words := lang.Now(); {
	case err == nil:
		return true
	case errors.Is(err, model.ErrDeclined):
		win.Notify(words.Declined)
	default:
		win.Alert(words.InstallFailed + "\n\n" + err.Error())
	}
	return false
}
