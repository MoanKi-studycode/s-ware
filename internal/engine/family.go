package engine

import (
	"slices"
	"strings"
	"time"

	"github.com/MoanKi-studycode/s-ware/internal/model"
)

// Danh sách tiến trình phẳng không cho biết cái nào kéo theo cái nào: mở một trình duyệt là có thêm hai chục dòng,
// mở một công cụ lập trình là có thêm node, git, powershell rải khắp nơi. File này gom chúng thành từng nhóm, mỗi
// nhóm bắt đầu từ chương trình mà người dùng hoặc Windows đã mở.

// Ai đã mở chương trình đứng đầu nhóm.
const (
	ByYou     = "you"     // từ màn hình nền, menu Start hoặc thanh tác vụ
	ByLogon   = "logon"   // tự chạy ngay sau khi đăng nhập
	ByService = "service" // dịch vụ, chạy cả khi chưa đăng nhập
	ByTask    = "task"    // tác vụ theo lịch
	ByWindows = "windows" // Windows tự gọi khi cần
	ByGone    = "gone"    // chương trình đã mở nó không còn nữa
)

// logonWindow là thời gian Windows dàn trải các mục khởi động sau khi màn hình nền hiện ra.
const logonWindow = 3 * time.Minute

// starters mở hộ chương trình khác nên không phải là chủ của chúng. Chỉ tính khi file đúng là của Windows, nếu không
// thì file giả tên explorer.exe sẽ tách được các chương trình nó mở ra khỏi nó.
var starters = names("explorer.exe services.exe svchost.exe winlogon.exe wininit.exe smss.exe csrss.exe userinit.exe sihost.exe " +
	"taskmgr.exe runtimebroker.exe searchhost.exe startmenuexperiencehost.exe shellexperiencehost.exe shellhost.exe consent.exe " +
	"taskhostw.exe wlanext.exe system")

// hosts chạy việc của người khác. Hai cửa sổ dòng lệnh hay hai chương trình Python thường chẳng liên quan gì tới nhau,
// nên không gom chỉ vì cùng một file.
var hosts = names("svchost.exe cmd.exe powershell.exe pwsh.exe node.exe python.exe pythonw.exe java.exe javaw.exe wscript.exe cscript.exe " +
	"mshta.exe rundll32.exe bash.exe wsl.exe deno.exe bun.exe ruby.exe perl.exe php.exe dotnet.exe conhost.exe")

type family struct {
	id model.ID // tiến trình đứng đầu, có thể đã đóng
	by string
}

// families xếp mọi tiến trình vào nhóm và ghi vào rows. rows phải cùng thứ tự với s.Procs.
//
// Nhóm được nhớ từ lần đầu nhìn thấy: nhiều chương trình được một trình khởi chạy mở rồi trình đó thoát ngay, nếu tính
// lại thì chúng mất gốc.
func (e *Engine) families(s *model.Sample, rows []model.Row) {
	var settle func(i, depth int) family
	settle = func(i, depth int) family {
		p := &s.Procs[i]
		t := e.procs[p.ID]
		if t.family.by != "" && (t.family.by != ByWindows || t.family.id != p.ID) {
			return t.family // ByWindows thì xét lại: tên dịch vụ trong svchost.exe tới muộn hơn vài giây
		}
		f := family{id: p.ID, by: ByGone}
		if p.System && strings.EqualFold(p.Name, "explorer.exe") {
			f.by = ByLogon // màn hình nền do userinit.exe mở lúc đăng nhập, và trình này luôn thoát ngay
		}
		if j, ok := e.index[p.ParentPID]; ok && j != i && s.Procs[j].ID.Start <= p.ID.Start {
			up := &s.Procs[j]
			if by, ok := startedBy(up, p); ok {
				f.by = by
			} else if depth < 64 {
				f = settle(j, depth+1)
			}
		} else if p.Locked {
			f.by = ByWindows // trình khởi tạo phiên luôn thoát sau khi mở phần lõi
		}
		t.family = f
		return f
	}
	for i := range s.Procs {
		settle(i, 0)
	}
	home := e.homes(s)
	for i := range rows {
		f := e.procs[rows[i].ID].family
		if to, ok := home[f.id]; ok {
			f = to
		}
		rows[i].Root, rows[i].By = f.id.String(), f.by
	}
}

// startedBy trả về false khi up là một chương trình thường, tức p thuộc nhóm của up.
func startedBy(up, p *model.Proc) (string, bool) {
	name := strings.ToLower(up.Name)
	if !starters[name] || !up.System && !up.Locked {
		return "", false
	}
	switch name {
	case "explorer.exe":
		// Tính theo 100 nano giây, cùng đơn vị với Windows.
		if time.Duration(p.ID.Start-up.ID.Start)*100 < logonWindow {
			return ByLogon, true
		}
		return ByYou, true
	case "taskmgr.exe":
		return ByYou, true
	case "services.exe":
		return ByService, true
	case "svchost.exe":
		if slices.Contains(strings.Split(up.Services, ", "), "Schedule") {
			return ByTask, true
		}
	}
	return ByWindows, true
}

// homes gộp các nhóm thật ra là một: cùng một file, cùng một gói Store, hoặc phần phụ nằm trong thư mục của chương trình
// chính mà chương trình mở nó đã thoát.
func (e *Engine) homes(s *model.Sample) map[model.ID]family {
	type head struct {
		p *model.Proc
		f family
	}
	var heads []head
	for i := range s.Procs {
		p := &s.Procs[i]
		if f := e.procs[p.ID].family; f.id == p.ID {
			heads = append(heads, head{p, f})
		}
	}
	slices.SortStableFunc(heads, func(a, b head) int { return int(min(max(int64(a.p.ID.Start)-int64(b.p.ID.Start), -1), 1)) })
	out := map[model.ID]family{}
	seen := map[string]family{}
	for _, h := range heads {
		if key := sameKey(h.p); key != "" {
			if f, ok := seen[key]; ok {
				out[h.p.ID] = f
			} else {
				seen[key] = h.f
			}
		}
	}
	for _, h := range heads {
		if _, moved := out[h.p.ID]; moved || h.f.by != ByGone || !signed(h.p) {
			continue
		}
		for _, main := range heads {
			if main.p.ID != h.p.ID && main.f.by != ByGone && signed(main.p) && main.p.File.Sig.Signer == h.p.File.Sig.Signer && within(h.p.Path, main.p.Path) {
				f := main.f
				if to, ok := out[f.id]; ok {
					f = to
				}
				out[h.p.ID] = f
				break
			}
		}
	}
	return out
}

// sameKey trống nghĩa là không gom với ai.
func sameKey(p *model.Proc) string {
	switch {
	case p.Path == "" || hosts[strings.ToLower(p.Name)]:
		return ""
	case signed(p) && p.File.Package != "":
		return "pkg|" + p.File.Package
	}
	return "file|" + strings.ToLower(p.Path)
}

func signed(p *model.Proc) bool {
	return p.File != nil && p.File.Sig.State == model.SigValid && p.File.Sig.Signer != ""
}

// within cho biết path có nằm trong thư mục chứa main không. Bỏ qua thư mục quá gần gốc ổ, vì ở đó mọi thứ đều chung.
func within(path, main string) bool {
	dir := strings.ToLower(main[:strings.LastIndexByte(main, '\\')+1])
	return strings.Count(dir, `\`) >= 3 && strings.HasPrefix(strings.ToLower(path), dir)
}

// vmUsers ghi vào máy ảo WSL xem chương trình nào đang dùng nó. Máy ảo do dịch vụ của Windows mở nên nhìn tiến trình cha
// không biết được, nhưng ai dùng WSL thì phải giữ một wsl.exe đang chạy. Không thấy wsl.exe nào thì để trống, không đoán.
//
// Phần bộ nhớ của máy ảo (vmmem...) không có file nên không có chữ ký để xét, và tên thì ai cũng đặt được. Chỉ nhận nó khi
// chính vmwp.exe của Windows đã mở ra nó.
func vmUsers(rows []model.Row) {
	hosts := map[string]bool{}
	var roots []string
	for i := range rows {
		switch r := &rows[i]; {
		case !r.Microsoft:
		case r.System && strings.EqualFold(r.Name, "vmwp.exe"):
			hosts[r.ID.String()] = true
		case strings.EqualFold(r.Name, "wsl.exe") && !slices.Contains(roots, r.Root):
			roots = append(roots, r.Root)
		}
	}
	slices.Sort(roots)
	for i := range rows {
		r := &rows[i]
		if r.Path != "" || !hosts[r.Parent] || !strings.HasPrefix(strings.ToLower(r.Name), "vmmem") {
			continue
		}
		r.Category = CatWindows
		if strings.EqualFold(r.Name, "vmmemWSL") {
			r.VMFor = strings.Join(roots, " ")
		}
	}
}
