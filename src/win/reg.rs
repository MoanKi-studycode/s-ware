//! Đọc registry.

use super::ffi::*;
use super::sys::{decode, from_wide, u32at, wide};

pub struct Key(pub H);

impl Drop for Key {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

pub const REG_SZ: u32 = 1;
pub const REG_EXPAND_SZ: u32 = 2;
pub const REG_BINARY: u32 = 3;
pub const REG_DWORD: u32 = 4;

impl Key {
    pub fn open(root: H, path: &str) -> Option<Key> {
        const READ: u32 = 0x20019;
        let mut k = 0;
        (unsafe { RegOpenKeyExW(root, wide(path).as_ptr(), 0, READ, &mut k) } == 0).then_some(Key(k))
    }

    pub fn raw(&self, name: &str) -> Option<(u32, Vec<u8>)> {
        let name = wide(name);
        let (mut kind, mut n) = (0, 0);
        unsafe {
            if RegQueryValueExW(self.0, name.as_ptr(), 0, &mut kind, std::ptr::null_mut(), &mut n) != 0 || n > 1 << 20 {
                return None;
            }
            let mut b = vec![0; n as usize];
            if RegQueryValueExW(self.0, name.as_ptr(), 0, &mut kind, b.as_mut_ptr(), &mut n) != 0 {
                return None;
            }
            b.truncate(n as usize);
            Some((kind, b))
        }
    }

    /// Chuỗi trong registry có thể thiếu ký tự kết thúc, nên lấy tới NUL hoặc tới hết.
    pub fn text(&self, name: &str) -> String {
        match self.raw(name) {
            Some((REG_SZ | REG_EXPAND_SZ, b)) => {
                let mut s = decode(&b);
                if let Some(n) = s.find('\0') {
                    s.truncate(n);
                }
                s
            }
            _ => String::new(),
        }
    }

    pub fn number(&self, name: &str) -> u32 {
        match self.raw(name) {
            Some((REG_DWORD, b)) => u32at(&b, 0),
            _ => 0,
        }
    }

    pub fn values(&self) -> Vec<String> {
        let mut name = vec![0u16; 16384];
        let none = std::ptr::null_mut;
        (0..4096)
            .map_while(|i| {
                let mut n = name.len() as u32;
                (unsafe { RegEnumValueW(self.0, i, name.as_mut_ptr(), &mut n, 0, none(), std::ptr::null_mut(), none()) } == 0)
                    .then(|| from_wide(&name[..n as usize]))
            })
            .collect()
    }

    pub fn keys(&self) -> Vec<String> {
        let mut name = [0u16; 256];
        (0..8192)
            .map_while(|i| {
                let mut n = name.len() as u32;
                (unsafe { RegEnumKeyExW(self.0, i, name.as_mut_ptr(), &mut n, 0, 0, 0, 0) } == 0).then(|| from_wide(&name[..n as usize]))
            })
            .collect()
    }
}
