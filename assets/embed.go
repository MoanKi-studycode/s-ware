// Package assets nhúng biểu tượng vào file .exe.
package assets

import _ "embed"

//go:embed app.ico
var Icon []byte
