#!/usr/bin/env bash
# Kiểm tra tài liệu: mỗi file có đủ bản tiếng Anh (TEN.md) và tiếng Việt (TEN-vi.md), dòng đầu
# có nút chuyển ngôn ngữ, không trộn hai thứ tiếng, cùng số tiêu đề và số dòng trong bảng,
# và mọi liên kết nội bộ đều trỏ tới file có thật.
set -euo pipefail
cd "$(dirname "$0")/.."
export LC_ALL=C.UTF-8

loi=0
bao() { echo "LỖI: $*" >&2; loi=1; }
# Bỏ khối mã để dòng "#" trong đó không bị tính là tiêu đề.
dem() { awk -v m="$2" '/^```/{k=!k; next} !k && $0 ~ m {n++} END{print n+0}' "$1"; }
# Chữ chỉ có trong tiếng Việt. Dòng đầu được bỏ qua vì nút chuyển ngôn ngữ có chữ "Tiếng Việt".
khong_viet() {
  local dong
  dong=$(tail -n +"$2" "$1" | grep -nP '[\x{0102}\x{0103}\x{0110}\x{0111}\x{01A0}\x{01A1}\x{01AF}\x{01B0}\x{1EA0}-\x{1EF9}]' || true)
  [ -z "$dong" ] || bao "$1 là bản tiếng Anh nhưng có tiếng Việt: $dong"
}

for f in *.md docs/*.md; do
  case "$f" in
    CLAUDE.md) continue ;;
    *-vi.md) [ -f "${f%-vi.md}.md" ] || bao "$f thiếu bản tiếng Anh"; continue ;;
  esac
  vi="${f%.md}-vi.md"
  if [ ! -f "$vi" ]; then bao "$f thiếu bản tiếng Việt ($vi)"; continue; fi
  ten=$(basename "$f" .md)
  [ "$(head -n 1 "$f")" = "<kbd>**English**</kbd> <kbd>[Tiếng Việt]($ten-vi.md)</kbd>" ] || bao "$f thiếu nút chuyển ngôn ngữ ở dòng đầu"
  [ "$(head -n 1 "$vi")" = "<kbd>[English]($ten.md)</kbd> <kbd>**Tiếng Việt**</kbd>" ] || bao "$vi thiếu nút chuyển ngôn ngữ ở dòng đầu"
  khong_viet "$f" 2
  for mau in '^#+ ' '^[|]' '^ *([-]|[0-9]+[.]) '; do
    a=$(dem "$f" "$mau"); b=$(dem "$vi" "$mau")
    [ "$a" = "$b" ] || bao "$f và $vi lệch nhau: $a so với $b dòng khớp '$mau'"
  done
done
for f in .github/ISSUE_TEMPLATE/en-*.yml .github/PULL_REQUEST_TEMPLATE.md; do khong_viet "$f" 1; done

for f in *.md docs/*.md; do
  while IFS= read -r link; do
    dich="${link%%#*}"
    [ -z "$dich" ] && continue
    [ -e "$(dirname "$f")/$dich" ] || bao "$f trỏ tới file không có: $link"
    # Người đang đọc một thứ tiếng không nên bị đưa sang thứ tiếng kia.
    case "$f:$dich" in
      CLAUDE.md:*|*:*CLAUDE.md) ;;
      *-vi.md:*-vi.md) ;;
      *-vi.md:*.md) bao "$f là bản tiếng Việt nhưng trỏ tới bản tiếng Anh: $link" ;;
      *:*-vi.md) bao "$f là bản tiếng Anh nhưng trỏ tới bản tiếng Việt: $link" ;;
    esac
  done < <(tail -n +2 "$f" | grep -oE '\]\([^)]+\)' | sed -E 's/^\]\(//; s/\)$//' | grep -vE '^(https?|mailto):' || true)
done

[ "$loi" = 0 ] && echo "Tài liệu ổn."
exit "$loi"
