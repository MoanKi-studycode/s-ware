#!/usr/bin/env bash
# Tạo bản phát hành trong thư mục dist: S-ware.exe chạy ngay, S-ware-Setup.exe để cài, và SHA256SUMS.txt.
#   bash scripts/package.sh               bản mang số phiên bản trong Cargo.toml
#   bash scripts/package.sh v0.6.0-rc.1   tag phải khớp số đó, bản thử được thêm đuôi -rc.N
set -euo pipefail
cd "$(dirname "$0")/.."

ma=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
ban="${1:-v$ma}"; ban="${ban#v}"
if [ "$ban" != "$ma" ] && ! [[ "$ban" =~ ^"$ma"-rc\.[1-9][0-9]*$ ]]; then
  echo "Tag $1 không khớp phiên bản $ma trong Cargo.toml" >&2
  exit 1
fi

# RUSTFLAGS đặt ở đây thay hẳn .cargo/config.toml, nên phải nhắc lại phần gói thư viện C vào file.
# Cùng một chương trình, chỉ khác là bản cài mở lên thì hỏi nơi cài. Hai thư mục riêng nên build song song được.
export SWARE_VERSION="$ban" RUSTFLAGS="-C target-feature=+crt-static --remap-path-prefix=$(cygpath -w "$PWD" 2>/dev/null || pwd)=s-ware"
build() { cargo build --release --locked --quiet --target-dir "target/$1"; }
build ban & chinh=$!
SWARE_SETUP=1 build cai & cai=$!
wait "$chinh"; wait "$cai"

mkdir -p dist
cp target/ban/release/S-ware.exe dist/S-ware.exe
cp target/cai/release/S-ware.exe dist/S-ware-Setup.exe
cd dist
for f in S-ware.exe S-ware-Setup.exe; do printf '%s  %s\n' "$(sha256sum < "$f" | cut -d' ' -f1)" "$f"; done > SHA256SUMS.txt
echo "S-ware $ban"; cat SHA256SUMS.txt
