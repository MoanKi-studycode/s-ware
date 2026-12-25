package server

import (
	"encoding/json"
	"net/http"
	"path/filepath"
	"strings"
	"testing"

	"github.com/MoanKi-studycode/s-ware/internal/engine"
	"github.com/MoanKi-studycode/s-ware/internal/model"
)

type safetyReply struct {
	Items []model.Finding `json:"items"`
	Blind []string        `json:"blind"`
}

func (f *fixture) look(t *testing.T) safetyReply {
	t.Helper()
	res := f.call("GET", "/api/safety", "", nil)
	var out safetyReply
	if err := json.NewDecoder(res.Body).Decode(&out); err != nil {
		t.Fatal(res.Status, err)
	}
	return out
}

func (f *fixture) trustKey(key string, on bool) *http.Response {
	body, _ := json.Marshal(map[string]any{"key": key, "on": on})
	return f.call("POST", "/api/trust", string(body), nil)
}

func TestSafetyAndTrust(t *testing.T) {
	f := manage(t)
	none := &model.FileInfo{Sig: model.Signature{State: model.SigNone}}
	f.src.findings = []model.Finding{
		{Kind: "run", Where: "HKCU", Value: "mshta https://example.com/\u202ea"},
		{Kind: "run", Where: "HKCU", Value: "notepad"},
	}
	f.src.startup = []model.Startup{{ID: "user|a", Name: "a", Command: `C:\x\lsass.exe`, Path: `C:\x\lsass.exe`, File: none}, {ID: "user|b", Name: "b", Path: `C:\x\b.exe`, File: none}}
	got := f.look(t)
	if len(got.Items) != 2 || got.Blind[0] != "exclusions" {
		t.Fatalf("chỉ hai mục đáng xem, và phải nói chỗ chưa kiểm tra được: %+v", got)
	}
	pasted, fake := got.Items[0], got.Items[1]
	if pasted.Kind != "run" || strings.Contains(pasted.Value, "\u202e") || pasted.Risk.Level != "warn" || fake.Kind != "startup" || fake.Risk.Level != "danger" {
		t.Fatalf("%+v %+v", pasted, fake)
	}

	if got := code(f.trustKey("khong-co", true)); got != "gone" {
		t.Errorf("được %q", got)
	}
	f.answer = false
	if got := code(f.trustKey(pasted.Risk.Key, true)); got != "cancelled" || f.Trusted(pasted.Risk.Key) {
		t.Errorf("được %q", got)
	}
	f.answer = true
	for _, x := range []model.Finding{pasted, fake} {
		if res := f.trustKey(x.Risk.Key, true); res.StatusCode != http.StatusNoContent {
			t.Fatal(res.Status)
		}
	}
	if q := f.asked[len(f.asked)-1]; !strings.Contains(q, `C:\x\lsass.exe`) {
		t.Errorf("phải nêu đúng mục được tin cậy: %q", q)
	}
	got = f.look(t)
	if len(got.Items) != 2 || got.Items[0].Risk.Level != "" || !got.Items[0].Risk.Trusted || got.Items[1].Risk.Level != "danger" {
		t.Fatalf("tin cậy xóa được dấu hiệu thường, không xóa được bằng chứng cứng: %+v %+v", got.Items[0].Risk, got.Items[1].Risk)
	}
	asked := len(f.asked)
	if f.trustKey(pasted.Risk.Key, false); f.Trusted(pasted.Risk.Key) || len(f.asked) != asked {
		t.Error("bỏ tin cậy phải có tác dụng ngay, không cần hỏi")
	}
}

func TestTrustSurvivesRestart(t *testing.T) {
	file := filepath.Join(t.TempDir(), "S-ware", "tin-cay.json")
	a, _ := openTrust(file)
	r := engine.Judge("x", []model.Sign{{Key: "unsigned", Points: 40}}, nil)
	if err := a.set(r.Key, "x", true); err != nil {
		t.Fatal(err)
	}
	if b, err := openTrust(file); err != nil || !b.has(r.Key) {
		t.Fatal("mất danh sách tin cậy", err)
	}
	a.file = filepath.Join(file, "khong-ghi-duoc")
	if a.set("y", "y", true) == nil || a.has("y") {
		t.Error("không lưu được thì không được nói là đã tin cậy")
	}
}
