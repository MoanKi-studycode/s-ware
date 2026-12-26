#!/usr/bin/env bash
# Chạy trước khi đẩy lên: đúng các bước CI sẽ chạy, trừ những test đổi Windows thật và bước đóng gói.
# Thêm tham số "nhanh" để chỉ chạy phần không cần biên dịch.
set -uo pipefail
cd "$(dirname "$0")/.."

loi=0
buoc() {
  local ten="$1" ra; shift
  if ra=$("$@" 2>&1); then echo "Đạt:  $ten"; else echo "HỎNG: $ten"; echo "$ra" | tail -40; loi=1; fi
}
buoc "tài liệu" bash scripts/check-docs.sh
buoc "định dạng mã" cargo fmt --check
if [ "${1:-}" != nhanh ]; then
  buoc "soát lỗi" cargo clippy --locked --all-targets -- -D warnings
  buoc "test" cargo test --locked
fi
exit "$loi"
