#!/usr/bin/env bash
# Viết manifest của winget cho bản vừa đóng gói vào dist/winget. Chạy sau package.sh.
#   bash scripts/winget.sh                    địa chỉ tải là bản phát hành trên GitHub
#   bash scripts/winget.sh http://localhost/  lấy bộ cài ở nơi khác, để thử trước khi phát hành
set -euo pipefail
cd "$(dirname "$0")/.."

ban=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
kho="https://github.com/MoanKi-studycode/s-ware"
noi="${1:-$kho/releases/download/v$ban/}"
ma=$(sed -n 's/^\([0-9a-f]\{64\}\)  S-ware-Setup\.exe$/\1/p' dist/SHA256SUMS.txt | tr a-f A-F)
[ -n "$ma" ] || { echo "Chưa có dist/SHA256SUMS.txt, hãy chạy package.sh trước" >&2; exit 1; }

ten="MoanKi-studycode.S-ware"
rm -rf dist/winget; mkdir -p dist/winget
viet() { # tên file, loại manifest; phần thân đọc từ đầu vào
  { echo "# yaml-language-server: \$schema=https://aka.ms/winget-manifest.$2.1.28.0.schema.json"
    printf 'PackageIdentifier: %s\nPackageVersion: %s\n' "$ten" "$ban"
    cat
    printf 'ManifestType: %s\nManifestVersion: 1.28.0\n' "$2"
  } > "dist/winget/$ten$1.yaml"
}

viet "" version <<END
DefaultLocale: en-US
END

# elevationRequired: winget xin quyền quản trị trước rồi mới chạy bộ cài. Microsoft cài thử bằng tài khoản thường, ở đó không
# có ai bấm vào hộp hỏi quyền mà bộ cài tự mở.
# 1602 là mã S-ware trả về khi người dùng bấm từ chối trong hộp xin quyền của Windows.
viet .installer installer <<END
Platform:
- Windows.Desktop
MinimumOSVersion: 10.0.17763.0
InstallerType: exe
Scope: machine
InstallModes:
- interactive
- silent
- silentWithProgress
InstallerSwitches:
  Silent: --silent
  SilentWithProgress: --silent
  InstallLocation: --dir "<INSTALLPATH>"
ExpectedReturnCodes:
- InstallerReturnCode: 1602
  ReturnResponse: cancelledByUser
UpgradeBehavior: install
ProductCode: S-ware
ElevationRequirement: elevationRequired
AppsAndFeaturesEntries:
- DisplayName: S-ware
  Publisher: MoanKi-studycode
  ProductCode: S-ware
Installers:
- Architecture: x64
  InstallerUrl: ${noi}S-ware-Setup.exe
  InstallerSha256: $ma
END

chung() {
  cat <<END
Publisher: MoanKi-studycode
PublisherUrl: https://github.com/MoanKi-studycode
PublisherSupportUrl: $kho/issues
PackageName: S-ware
PackageUrl: $kho
License: MIT
LicenseUrl: $kho/blob/main/LICENSE
END
}
viet .locale.en-US defaultLocale <<END
PackageLocale: en-US
$(chung)
ShortDescription: See what runs on your PC, check where each program really comes from, and turn off what you don't need.
Moniker: s-ware
Tags:
- processes
- security
- services
- startup
- task-manager
END
viet .locale.vi-VN locale <<END
PackageLocale: vi-VN
$(chung)
ShortDescription: Xem máy đang chạy những gì, kiểm tra nguồn gốc thật của từng chương trình và tắt bớt những thứ không cần.
END
echo "Đã viết $(ls dist/winget | wc -l) file manifest vào dist/winget"
