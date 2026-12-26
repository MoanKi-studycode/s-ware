//! Bộ lập lịch tác vụ và WMI chỉ có giao diện COM. File này gọi thẳng bảng hàm của COM, vì thư viện chuẩn không có sẵn và dự
//! án không dùng thư viện ngoài.

use super::ffi::*;
use super::sys::{fail, from_ptr, wide};
use crate::model::Fail;
use std::collections::HashMap;
use std::ffi::c_void;
use std::marker::PhantomData;

/// Giữ luồng này ở trạng thái dùng được COM cho tới khi bị hủy.
pub struct Com(bool, PhantomData<*const ()>);

pub const MULTI_THREADED: u32 = 0;
pub const APARTMENT: u32 = 2;

impl Com {
    pub fn start(mode: u32) -> Com {
        // Luồng đã được mở theo kiểu khác thì vẫn dùng được, chỉ không được đóng hộ.
        Com(unsafe { CoInitializeEx(0, mode) } >= 0, PhantomData)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

/// Con trỏ tới một đối tượng COM, tự trả lại khi bị hủy.
pub struct Object(pub P);

impl Object {
    pub fn slot(&self, i: usize) -> *const c_void {
        unsafe { *(*(self.0 as *const *const *const c_void)).add(i) }
    }
}

impl Drop for Object {
    fn drop(&mut self) {
        let release: unsafe extern "system" fn(P) -> u32 = unsafe { std::mem::transmute(self.slot(2)) };
        unsafe { release(self.0) };
    }
}

pub fn hr(r: i32, name: &str) -> Result<(), Fail> {
    if r < 0 { Err(fail(r as u32, name)) } else { Ok(()) }
}

/// Gọi hàm thứ i của đối tượng o. Kiểu của từng tham số ghi ngay sau nó.
macro_rules! com {
    ($o:expr, $i:expr $(, $a:expr => $t:ty)* $(,)?) => {{
        let o: &$crate::win::com::Object = &$o;
        let f: unsafe extern "system" fn($crate::win::ffi::P $(, $t)*) -> i32 = std::mem::transmute(o.slot($i));
        $crate::win::com::hr(f(o.0 $(, $a)*), concat!("COM ", stringify!($i)))
    }};
}
pub(crate) use com;

/// Như com!, nhưng tham số cuối là chỗ nhận một đối tượng mới.
macro_rules! child {
    ($o:expr, $i:expr $(, $a:expr => $t:ty)* $(,)?) => {{
        let mut out: $crate::win::ffi::P = std::ptr::null_mut();
        $crate::win::com::com!($o, $i $(, $a => $t)*, &mut out => *mut $crate::win::ffi::P)
            .and_then(|_| if out.is_null() { Err($crate::model::Fail::Gone) } else { Ok($crate::win::com::Object(out)) })
    }};
}
pub(crate) use child;

pub fn create(class: &Guid, iid: &Guid) -> Result<Object, Fail> {
    const INPROC: u32 = 1;
    let mut o = std::ptr::null_mut();
    hr(unsafe { CoCreateInstance(class, 0, INPROC, iid, &mut o) }, "CoCreateInstance")?;
    if o.is_null() { Err(Fail::Gone) } else { Ok(Object(o)) }
}

/// Chuỗi của COM, tự trả lại khi bị hủy.
pub struct Bstr(pub *mut u16);

impl Bstr {
    pub fn new(s: &str) -> Bstr {
        Bstr(unsafe { SysAllocString(wide(s).as_ptr()) })
    }
}

impl Drop for Bstr {
    fn drop(&mut self) {
        unsafe { SysFreeString(self.0) };
    }
}

impl Object {
    /// Gọi hàm trả về chuỗi.
    pub fn text(&self, method: usize) -> String {
        let mut b = Bstr(std::ptr::null_mut());
        unsafe {
            match com!(self, method, &mut b.0 => *mut *mut u16) {
                Ok(()) => from_ptr(b.0),
                Err(_) => String::new(),
            }
        }
    }
    pub fn number(&self, method: usize) -> i32 {
        let mut n = 0;
        let _ = unsafe { com!(self, method, &mut n => *mut i32) };
        n
    }
}

/// VARIANT.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Variant {
    pub kind: u16,
    pub pad: [u16; 3],
    pub val: u64,
    pub more: u64,
}

impl Variant {
    pub fn int(n: i32) -> Variant {
        Variant { kind: 3, val: n as u32 as u64, ..Default::default() }
    }
}

/// Giá trị mà WMI trả về.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Text(String),
    Bool(bool),
    Num(i64),
    List(Vec<String>),
}

unsafe fn value(v: &Variant) -> Option<Value> {
    Some(match v.kind {
        8 => Value::Text(unsafe { from_ptr(v.val as *const u16) }),
        11 => Value::Bool(v.val as u16 != 0),
        2 | 3 | 16 | 22 => Value::Num(v.val as i32 as i64), // số có dấu, WMI đưa về 32 bit
        17 | 18 | 19 | 23 => Value::Num(v.val as u32 as i64),
        0x2008 => Value::List(unsafe { string_array(v.val as *const SafeArray) }),
        _ => return None,
    })
}

/// SAFEARRAY một chiều.
#[repr(C)]
struct SafeArray {
    dims: u16,
    features: u16,
    each: u32,
    locks: u32,
    data: *const *const u16,
    count: u32,
    low: i32,
}

unsafe fn string_array(a: *const SafeArray) -> Vec<String> {
    let Some(a) = (unsafe { a.as_ref() }) else { return vec![] };
    if a.dims != 1 || a.each != 8 || a.data.is_null() {
        return vec![];
    }
    unsafe { std::slice::from_raw_parts(a.data, a.count as usize).iter().filter(|p| !p.is_null()).map(|p| from_ptr(*p)).collect() }
}

/// Một dòng WMI trả về.
pub struct Record(pub HashMap<&'static str, Value>);

impl Record {
    pub fn text(&self, name: &str) -> &str {
        match self.0.get(name) {
            Some(Value::Text(s)) => s,
            _ => "",
        }
    }
    pub fn number(&self, name: &str) -> Option<i64> {
        match self.0.get(name) {
            Some(Value::Num(n)) => Some(*n),
            _ => None,
        }
    }
}

const CLSID_LOCATOR: Guid = Guid(0x4590f811, 0x1d3a, 0x11d0, [0x89, 0x1f, 0x00, 0xaa, 0x00, 0x4b, 0x2e, 0x24]);
const IID_LOCATOR: Guid = Guid(0xdc12a687, 0x737f, 0x11cf, [0x88, 0x4d, 0x00, 0xaa, 0x00, 0x4b, 0x2e, 0x24]);

/// Chạy một câu hỏi WMI chỉ đọc và lấy các cột trong names. Luồng gọi phải đang giữ Com.
pub fn wmi(space: &str, query: &str, names: &[&'static str]) -> Result<Vec<Record>, Fail> {
    const CONNECT_MAX_WAIT: i32 = 0x80; // không treo vô hạn khi dịch vụ WMI hỏng
    const FORWARD_ONLY_NOW: i32 = 0x20 | 0x10;
    const WAIT_MS: i32 = 10_000;
    const MOST_ROWS: usize = 5000;
    const CONNECT_SERVER: usize = 3;
    const EXEC_QUERY: usize = 20;
    const NEXT: usize = 4;
    const GET: usize = 4;
    let blanket = |o: &Object| unsafe {
        const WINNT: u32 = 10;
        const CALL: u32 = 3;
        const IMPERSONATE: u32 = 3;
        CoSetProxyBlanket(o.0, WINNT, 0, 0, CALL, IMPERSONATE, 0, 0)
    };
    unsafe {
        let locator = create(&CLSID_LOCATOR, &IID_LOCATOR)?;
        let ns = Bstr::new(space);
        let service =
            child!(locator, CONNECT_SERVER, ns.0 => *mut u16, 0 => usize, 0 => usize, 0 => usize, CONNECT_MAX_WAIT => i32, 0 => usize, 0 => usize)?;
        blanket(&service);
        let (lang, text) = (Bstr::new("WQL"), Bstr::new(query));
        let rows = child!(service, EXEC_QUERY, lang.0 => *mut u16, text.0 => *mut u16, FORWARD_ONLY_NOW => i32, 0 => usize)?;
        blanket(&rows);
        let mut out = vec![];
        while out.len() < MOST_ROWS {
            let (mut o, mut n) = (std::ptr::null_mut(), 0u32);
            com!(rows, NEXT, WAIT_MS => i32, 1 => u32, &mut o => *mut P, &mut n => *mut u32)?;
            if n == 0 || o.is_null() {
                break;
            }
            let o = Object(o);
            let mut r = HashMap::new();
            for name in names {
                let mut v = Variant::default();
                if com!(o, GET, wide(name).as_ptr() => W, 0 => i32, &mut v => *mut Variant, 0 => usize, 0 => usize).is_ok() {
                    if let Some(x) = value(&v) {
                        r.insert(*name, x);
                    }
                    VariantClear((&raw mut v).cast());
                }
            }
            out.push(Record(r));
        }
        Ok(out)
    }
}

#[test]
fn variant_size() {
    assert_eq!(size_of::<Variant>(), 24);
}
