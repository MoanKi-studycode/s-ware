#!/usr/bin/env bash
# In ghi chú phát hành cho một tag, lấy mục tương ứng trong CHANGELOG.md. Bản thử (-rc) dùng mục
# "Unreleased" khi phiên bản chưa có mục riêng.
set -euo pipefail
cd "$(dirname "$0")/.."

tag="${1:?thiếu tag}"
ban="${tag#v}"; ban="${ban%%-*}"
muc() { awk -v m="## $1" '/^## /{k=index($0, m)==1; next} k' CHANGELOG.md; }

noi_dung=$(muc "$ban")
case "$tag" in *-*) [ -n "$noi_dung" ] || noi_dung=$(muc Unreleased) ;; esac
[ -n "$noi_dung" ] || { echo "CHANGELOG.md chưa có mục $ban" >&2; exit 1; }

kho="https://github.com/MoanKi-studycode/s-ware"
cat <<EOF
[Tiếng Việt]($kho/blob/$tag/CHANGELOG-vi.md)

$noi_dung

### Before you open it

\`S-ware-Setup.exe\` installs S-ware and can be removed in Windows Settings. \`S-ware.exe\` runs directly without installing. They are not digitally signed yet, so Windows SmartScreen may show a warning. Check that the file you downloaded was built from this repository:

\`\`\`powershell
Get-FileHash S-ware-Setup.exe
gh attestation verify S-ware-Setup.exe --repo MoanKi-studycode/s-ware
\`\`\`

The first command must print the hash in \`SHA256SUMS.txt\`. The second is optional and needs GitHub CLI.
EOF
