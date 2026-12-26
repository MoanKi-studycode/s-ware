package main

import (
	"context"
	"flag"
	"fmt"
	"runtime/debug"

	"github.com/MoanKi-studycode/s-ware/internal/demo"
	"github.com/MoanKi-studycode/s-ware/internal/engine"
	"github.com/MoanKi-studycode/s-ware/internal/model"
	"github.com/MoanKi-studycode/s-ware/internal/server"
	"github.com/MoanKi-studycode/s-ware/web"
)

// setup là "1" ở file S-ware-Setup.exe, do lệnh đóng gói đặt. Hai file chỉ khác nhau ở chỗ này.
var setup string

type options struct {
	demo, clean, printURL, remove bool
	job                           string
}

func parse() options {
	var o options
	flag.BoolVar(&o.demo, "demo", false, "chạy với máy mô phỏng, không chạm vào máy thật")
	flag.BoolVar(&o.clean, "sach", false, "máy mô phỏng không có chương trình lạ")
	flag.BoolVar(&o.printURL, "in-url", false, "in địa chỉ giao diện ra màn hình thay vì mở cửa sổ")
	flag.StringVar(&o.job, "thuc-hien", "", "dùng nội bộ: làm một thay đổi bằng quyền quản trị rồi thoát")
	flag.BoolVar(&o.remove, "go-bo", false, "gỡ bản đã cài")
	flag.Parse()
	return o
}

// tune đổi thêm một ít CPU cho bộ dọn rác để lấy RAM thấp: S-ware cấp phát rất ít mỗi nhịp.
func tune() { debug.SetGCPercent(50) }

func newServer(src model.Source, dir string, confirm func(title, text string) bool) (*server.Server, error) {
	_, isDemo := src.(*demo.Machine)
	return server.New(server.Options{Source: src, Web: web.Files, Demo: isDemo, Confirm: confirm, Dir: dir})
}

// runDemo không có khay hệ thống; đóng bằng Ctrl+C. Hộp xác nhận được bỏ qua vì không có gì thật để mất.
func runDemo(o options, open func(url string) error) error {
	s, err := newServer(demo.New(!o.clean), "", func(_, _ string) bool { return true })
	if err != nil {
		return err
	}
	fmt.Println("Máy mô phỏng. Mở địa chỉ này trong 1 phút, dùng được một lần:")
	fmt.Println(s.LoginURL())
	if open != nil && !o.printURL {
		if err := open(s.LoginURL()); err != nil {
			return err
		}
	}
	return serve(context.Background(), s)
}

// serve chạy máy chủ và vòng lấy mẫu, dừng cả hai khi một bên hỏng hoặc ctx đóng.
func serve(ctx context.Context, s *server.Server) error {
	ctx, cancel := context.WithCancel(ctx)
	defer cancel()
	out := make(chan error, 2)
	go func() { out <- s.Serve() }()
	e := engine.New()
	e.Trusted = s.Trusted
	go func() { out <- s.Run(ctx, e.Feed) }()
	err := <-out
	cancel()
	s.Close()
	<-out
	return err
}
