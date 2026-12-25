package main

import (
	"context"
	"errors"
	"fmt"
	"os"

	"github.com/MoanKi-studycode/s-ware/assets"
	"github.com/MoanKi-studycode/s-ware/internal/lang"
	"github.com/MoanKi-studycode/s-ware/internal/server"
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
		win.Alert(lang.Now().Stopped + "\n\n" + err.Error())
		os.Exit(1)
	}
}

func run(o options) error {
	server.SavedLanguage(win.DataDir())
	if !win.First() {
		if !win.ShowOther() {
			return errors.New(lang.Now().OtherStuck)
		}
		return nil
	}
	s, err := newServer(win.NewMachine(), win.DataDir(), win.Confirm)
	if err != nil {
		return err
	}
	ctx, quit := context.WithCancel(context.Background())
	done := make(chan error, 1)
	go func() {
		err := serve(ctx, s)
		if err != nil && ctx.Err() == nil {
			// Vòng thông điệp của khay đang giữ luồng chính, nên báo lỗi và thoát ngay tại đây.
			win.Alert(lang.Now().Stopped + "\n\n" + err.Error())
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
