// Package web nhúng giao diện vào file .exe.
package web

import "embed"

//go:embed index.html setup.html vi.js en.js base.js app.js care.js setup.js style.css icon.svg
var Files embed.FS
