//! Tạo phần tài nguyên của file .exe: biểu tượng, thông tin phiên bản và manifest. Tự ghi file .res vì windres và rc.exe không
//! phải máy nào cũng có, còn trình liên kết của Microsoft thì đọc được .res sẵn.

use std::path::Path;
use std::{env, fs};

/// asInvoker để S-ware không bao giờ tự xin quyền quản trị; Common-Controls 6 để hộp xác nhận theo giao diện hiện tại của
/// Windows; PerMonitorV2 để chữ không bị nhòe khi chuyển sang màn hình có độ phóng khác; SegmentHeap để trả lại RAM đã dùng xong.
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="S-ware" version="VERSION" processorArchitecture="amd64"/>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
      <heapType xmlns="http://schemas.microsoft.com/SMI/2020/WindowsSettings">SegmentHeap</heapType>
    </windowsSettings>
  </application>
</assembly>
"#;

const VIETNAMESE: u16 = 0x042A;

fn main() {
    for f in ["build.rs", "assets/app.ico"] {
        println!("cargo::rerun-if-changed={f}");
    }
    println!("cargo::rerun-if-env-changed=SWARE_VERSION");
    println!("cargo::rerun-if-env-changed=SWARE_SETUP");
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows" {
        return;
    }
    // Bản thử mang thêm đuôi -rc.N do lệnh đóng gói đặt.
    let version = env::var("SWARE_VERSION").unwrap_or_else(|_| env::var("CARGO_PKG_VERSION").unwrap());
    println!("cargo::rustc-env=SWARE_VERSION={version}");
    let core = version.split('-').next().unwrap();
    let nums: Vec<u16> = core.split('.').map(|n| n.parse().unwrap()).collect();
    let [major, minor, patch] = nums[..] else { panic!("số phiên bản {version:?} không có dạng CHÍNH.PHỤ.VÁ") };
    let ico = fs::read("assets/app.ico").unwrap();
    let mut res = Vec::new();
    entry(&mut res, 0, 0, 0, &[]); // mục rỗng mở đầu mọi file .res
    icons(&mut res, &ico);
    entry(&mut res, 16, 1, VIETNAMESE, &version_info(&version, [major, minor, patch, 0]));
    entry(&mut res, 24, 1, 0, MANIFEST.replace("VERSION", &format!("{core}.0")).as_bytes());
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("s-ware.res");
    fs::write(&out, res).unwrap();
    println!("cargo::rustc-link-arg={}", out.display());
    println!("cargo::rustc-link-arg=/MANIFEST:NO");
    // DLL giả đặt cạnh S-ware.exe, thường là trong thư mục tải về, không được nạp thay cho DLL của Windows.
    println!("cargo::rustc-link-arg=/DEPENDENTLOADFLAG:0x800");
}

fn pad(b: &mut Vec<u8>) {
    while !b.len().is_multiple_of(4) {
        b.push(0);
    }
}

fn entry(out: &mut Vec<u8>, kind: u16, id: u16, lang: u16, data: &[u8]) {
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes());
    for v in [0xffff, kind, 0xffff, id, 0, 0, 0, 0, 0x1030, lang] {
        out.extend(v.to_le_bytes());
    }
    out.extend([0; 4]);
    out.extend(data);
    pad(out);
}

/// Tách file .ico thành từng hình và bảng nhóm trỏ tới chúng.
fn icons(out: &mut Vec<u8>, ico: &[u8]) {
    let u32at = |at: usize| u32::from_le_bytes(ico[at..at + 4].try_into().unwrap()) as usize;
    let n = u16::from_le_bytes([ico[4], ico[5]]);
    let mut group = ico[..6].to_vec();
    for i in 0..n {
        let e = 6 + 16 * i as usize;
        let (size, at) = (u32at(e + 8), u32at(e + 12));
        entry(out, 3, i + 1, 0, &ico[at..at + size]);
        // Giống mục trong .ico, chỉ thay vị trí 4 byte bằng số hiệu 2 byte.
        group.extend(&ico[e..e + 12]);
        group.extend((i + 1).to_le_bytes());
    }
    entry(out, 14, 1, 0, &group);
}

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// Một khối của VS_VERSIONINFO: độ dài, độ dài giá trị, kiểu, tên, giá trị, các khối con. Mọi phần bắt đầu ở vị trí chia hết
/// cho 4.
fn block(key: &str, text: bool, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let n = if text { value.len() / 2 } else { value.len() }; // giá trị chữ tính theo ký tự
    let mut b = vec![0, 0];
    b.extend((n as u16).to_le_bytes());
    b.extend((text as u16).to_le_bytes());
    b.extend(utf16(key));
    pad(&mut b);
    b.extend(value);
    for c in children {
        pad(&mut b);
        b.extend(c);
    }
    let n = b.len() as u16;
    b[..2].copy_from_slice(&n.to_le_bytes());
    b
}

fn version_info(version: &str, v: [u16; 4]) -> Vec<u8> {
    let (hi, lo) = ((v[0] as u32) << 16 | v[1] as u32, (v[2] as u32) << 16 | v[3] as u32);
    let trial = if version.contains('-') { 2 } else { 0 };
    let fixed: Vec<u8> = [0xFEEF04BD, 0x10000, hi, lo, hi, lo, 0x3F, trial, 0x40004, 1, 0, 0, 0].into_iter().flat_map(u32::to_le_bytes).collect();
    let texts = [
        ("CompanyName", "MoanKi-studycode"),
        ("FileDescription", "S-ware"),
        ("FileVersion", version),
        ("InternalName", "S-ware"),
        ("LegalCopyright", "MIT License"),
        ("OriginalFilename", "S-ware.exe"),
        ("ProductName", "S-ware"),
        ("ProductVersion", version),
    ];
    let texts: Vec<Vec<u8>> = texts.iter().map(|(k, v)| block(k, true, &utf16(v), &[])).collect();
    let table = block("042A04B0", true, &[], &texts);
    let mut pair = VIETNAMESE.to_le_bytes().to_vec();
    pair.extend(1200u16.to_le_bytes());
    let names = block("Translation", false, &pair, &[]);
    block("VS_VERSION_INFO", false, &fixed, &[block("StringFileInfo", true, &[], &[table]), block("VarFileInfo", true, &[], &[names])])
}
