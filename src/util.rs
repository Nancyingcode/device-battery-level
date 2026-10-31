//! Small helpers: UTF-16 conversion, hex dumps, local timestamps.

use crate::win;

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub unsafe fn utf16_ptr_to_string(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut len = 0isize;
    while *p.offset(len) != 0 {
        len += 1;
        if len > 8192 {
            break;
        }
    }
    let slice = std::slice::from_raw_parts(p, len as usize);
    String::from_utf16_lossy(slice)
}

pub fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 3);
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 {
            s.push(' ');
        }
        s.push_str(&format!("{b:02X}"));
    }
    s
}

pub fn local_parts() -> (u16, u16, u16, u16, u16, u16) {
    let mut st: win::SystemTime = unsafe { std::mem::zeroed() };
    unsafe { win::GetLocalTime(&mut st) };
    (
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond,
    )
}

pub fn timestamp_iso() -> String {
    let (y, mo, d, h, mi, s) = local_parts();
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}")
}

pub fn timestamp_compact() -> String {
    let (y, mo, d, h, mi, s) = local_parts();
    format!("{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}")
}
