package main

import (
	"context"
	"errors"
	"fmt"
	"os"

	"github.com/MoanKi-studycode/s-ware/assets"
	"github.com/MoanKi-studycode/s-ware/internal/lang"
	"github.com/MoanKi-studycode/s-ware/internal/model"
	"github.com/MoanKi-studycode/s-ware/internal/server"
	"github.com/MoanKi-studycode/s-ware/internal/win"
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
		err = runDemo(o, win.OpenWindow)
	} else if o.remove {
		remove()
	} else if setup == "1" && !win.Installed() {
		install()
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

func install() {
	words := lang.Now()
	question := fmt.Sprintf(words.InstallAsk, server.Version, win.InstallDir())
	if old := win.InstalledVersion(); old != "" {
		question = fmt.Sprintf(words.UpdateAsk, old, server.Version)
	}
	if win.Ask(words.Setup, question) {
		report(win.Install())
	}
}

func remove() {
	words := lang.Now()
	if win.Ask(words.Remove, fmt.Sprintf(words.RemoveAsk, win.DataDir())) && report(win.Uninstall()) {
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
