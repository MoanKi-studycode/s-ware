// Package web nhúng giao diện vào file .exe.
package web

import "embed"

//go:embed index.html app.js style.css icon.svg
var Files embed.FS
