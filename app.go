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

func newServer(o server.Options) (*server.Server, error) {
	_, o.Demo = o.Source.(*demo.Machine)
	o.Web = web.Files
	return server.New(o)
}

// runDemo không có khay hệ thống; đóng bằng Ctrl+C. Hộp xác nhận được bỏ qua vì không có gì thật để mất.
func runDemo(o options, open func(*server.Server) error) error {
	s, err := newServer(server.Options{Source: demo.New(!o.clean), Confirm: func(_, _ string) bool { return true }})
	if err != nil {
		return err
	}
	fmt.Println("Máy mô phỏng. Mở địa chỉ này trong 1 phút, dùng được một lần:")
	fmt.Println(s.LoginURL())
	if open != nil && !o.printURL {
		if err := open(s); err != nil {
			return err
		}
	}
	return serve(context.Background(), s, nil)
}

// serve chạy máy chủ và vòng lấy mẫu, dừng cả hai khi một bên hỏng hoặc ctx đóng. seen nhận mỗi trạng thái mới, có
// thể trống.
func serve(ctx context.Context, s *server.Server, seen func(*model.State)) error {
	ctx, cancel := context.WithCancel(ctx)
	defer cancel()
	out := make(chan error, 2)
	go func() { out <- s.Serve() }()
	e := engine.New()
	e.Trusted = s.Trusted
	feed := e.Feed
	if seen != nil {
		feed = func(sample *model.Sample) *model.State {
			st := e.Feed(sample)
			seen(st)
			return st
		}
	}
	go func() { out <- s.Run(ctx, feed) }()
	err := <-out
	cancel()
	s.Close()
	<-out
	return err
}
