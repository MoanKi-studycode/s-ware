//go:build !windows

package main

import (
	"fmt"
	"os"
)

// Ngoài Windows chỉ có chế độ mô phỏng.
func main() {
	tune()
	if err := runDemo(parse(), nil); err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
}
