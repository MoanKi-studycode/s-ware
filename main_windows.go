package main

import (
	"context"
	"fmt"
	"os"
	"path/filepath"

	"github.com/MoanKi-studycode/s-ware/assets"
	"github.com/MoanKi-studycode/s-ware/internal/win"
)

func main() {
	win.Harden()
	tune()
	o := parse()
	if o.job != "" {
		os.Exit(win.RunJob(o.job))
	}
	var err error
	if o.demo {
		err = runDemo(o, win.OpenWindow)
	} else {
		err = run(o)
	}
	if err != nil {
		win.Alert("S-ware phải dừng.\n\n" + err.Error())
		os.Exit(1)
	}
}

func run(o options) error {
	if !win.First() {
		if !win.ShowOther() {
			return fmt.Errorf("Một bản S-ware khác đang chạy nhưng không trả lời. Hãy đóng nó trong Task Manager rồi mở lại.")
		}
		return nil
	}
	s, err := newServer(win.NewMachine(), historyFile(), win.Confirm)
	if err != nil {
		return err
	}
	ctx, quit := context.WithCancel(context.Background())
	done := make(chan error, 1)
	go func() {
		err := serve(ctx, s)
		if err != nil && ctx.Err() == nil {
			// Vòng thông điệp của khay đang giữ luồng chính, nên báo lỗi và thoát ngay tại đây.
			win.Alert("S-ware phải dừng.\n\n" + err.Error())
			os.Exit(1)
		}
		done <- nil
	}()

	open := func() {
		if err := win.OpenWindow(s.LoginURL()); err != nil {
			win.Alert(err.Error())
		}
	}
	if o.printURL {
		fmt.Println(s.LoginURL())
	} else {
		open()
	}
	tray := win.Tray{Icon: assets.Icon, Open: open}
	err = tray.Run()
	quit()
	s.Close()
	<-done
	return err
}

// historyFile là nơi ghi trạng thái cũ của mọi thay đổi. Windows không cho biết thư mục thì chỉ giữ trong RAM.
func historyFile() string {
	if dir := win.DataDir(); dir != "" {
		return filepath.Join(dir, "thay-doi.json")
	}
	return ""
}
