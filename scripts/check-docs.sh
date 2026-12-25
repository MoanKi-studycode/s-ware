#!/usr/bin/env bash
# Kiểm tra tài liệu song ngữ: mỗi file có đủ hai bản, cùng số tiêu đề và số dòng
# trong bảng, và mọi liên kết nội bộ đều trỏ tới file có thật.
set -euo pipefail
cd "$(dirname "$0")/.."

loi=0
bao() { echo "LỖI: $*" >&2; loi=1; }
# Bỏ khối mã để dòng "#" trong đó không bị tính là tiêu đề.
dem() { awk -v m="$2" '/^```/{k=!k; next} !k && $0 ~ m {n++} END{print n+0}' "$1"; }

for f in *.md docs/*.md; do
  case "$f" in
    CLAUDE.md) continue ;;
    *.en.md) [ -f "${f%.en.md}.md" ] || bao "$f thiếu bản tiếng Việt"; continue ;;
  esac
  en="${f%.md}.en.md"
  if [ ! -f "$en" ]; then bao "$f thiếu bản tiếng Anh ($en)"; continue; fi
  for mau in '^#+ ' '^[|]' '^ *([-]|[0-9]+[.]) '; do
    a=$(dem "$f" "$mau"); b=$(dem "$en" "$mau")
    [ "$a" = "$b" ] || bao "$f và $en lệch nhau: $a so với $b dòng khớp '$mau'"
  done
done

for f in *.md docs/*.md; do
  while IFS= read -r link; do
    dich="${link%%#*}"
    [ -z "$dich" ] && continue
    [ -e "$(dirname "$f")/$dich" ] || bao "$f trỏ tới file không có: $link"
  done < <(grep -oE '\]\([^)]+\)' "$f" | sed -E 's/^\]\(//; s/\)$//' | grep -vE '^(https?|mailto):' || true)
done

[ "$loi" = 0 ] && echo "Tài liệu ổn."
exit "$loi"
