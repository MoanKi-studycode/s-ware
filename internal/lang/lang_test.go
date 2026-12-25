package lang

import (
	"maps"
	"reflect"
	"regexp"
	"slices"
	"strings"
	"testing"
)

// Thiếu bản dịch thì người dùng thấy ô trống trong hộp xác nhận, ngay lúc cần đọc kỹ nhất.
func TestTranslationsMatch(t *testing.T) {
	verbs := regexp.MustCompile(`%[a-z]`)
	a := reflect.ValueOf(vi)
	for code, text := range all {
		b := reflect.ValueOf(*text)
		for i := range a.NumField() {
			name := code + "." + a.Type().Field(i).Name
			if a.Field(i).Kind() == reflect.String {
				x, y := a.Field(i).String(), b.Field(i).String()
				if y == "" || !slices.Equal(verbs.FindAllString(x, -1), verbs.FindAllString(y, -1)) {
					t.Errorf("%s: %q không khớp với bản tiếng Việt", name, y)
				}
				continue
			}
			x, y := a.Field(i).Interface().(map[string]string), b.Field(i).Interface().(map[string]string)
			if !slices.Equal(slices.Sorted(maps.Keys(x)), slices.Sorted(maps.Keys(y))) {
				t.Errorf("%s: khác khóa", name)
			}
			for k, v := range y {
				if v == "" {
					t.Errorf("%s: %s trống", name, k)
				}
			}
		}
	}
	if strings.ContainsAny(en.TrustAsk+en.Security+en.Titles["task on"], "ăâđêôơư") {
		t.Error("bản tiếng Anh có tiếng Việt")
	}
}

func TestSwitch(t *testing.T) {
	defer Set("vi")
	if Now().Stop != "Dừng" {
		t.Fatal("mặc định phải là tiếng Việt")
	}
	Set("en")
	if Now().Stop != "Stop" || Title("Tắt tác vụ") != "Turn off task" {
		t.Error("chưa đổi sang tiếng Anh")
	}
	Set("xx")
	if Now().Stop != "Dừng" || Title("Turn off task") != "Tắt tác vụ" || Title("lạ") != "lạ" {
		t.Error("mã lạ phải về tiếng Việt")
	}
}
