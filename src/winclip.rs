//! Windows clipboard straight through the Win32 API.
//! A fallback beside egui's own clipboard: Ging found copy and paste still dead on his PC with it,
//! so every copy is also written here, and Ctrl+V reads from here when egui delivered nothing.
#![cfg(windows)]
use windows::Win32::Foundation::{HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData, IsClipboardFormatAvailable};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GlobalSize, GMEM_MOVEABLE};

const CF_UNICODETEXT: u32 = 13;

fn open() -> bool {
    // another program may hold the clipboard for a moment: retry briefly
    for _ in 0..10 {
        if unsafe { OpenClipboard(None) }.is_ok() { return true; }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    false
}

pub fn set_text(text: &str) -> bool {
    let wide: Vec<u16> = text.replace("\r\n", "\n").replace('\n', "\r\n").encode_utf16().chain(std::iter::once(0)).collect();
    if !open() { return false; }
    let ok = unsafe {
        let _ = EmptyClipboard();
        match GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) {
            Ok(h) => {
                let p = GlobalLock(h) as *mut u16;
                if p.is_null() { false } else {
                    std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
                    let _ = GlobalUnlock(h);
                    SetClipboardData(CF_UNICODETEXT, Some(HANDLE(h.0))).is_ok()
                }
            }
            Err(_) => false,
        }
    };
    unsafe { let _ = CloseClipboard(); }
    ok
}

pub fn get_text() -> Option<String> {
    if unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT) }.is_err() { return None; }
    if !open() { return None; }
    let out = unsafe {
        match GetClipboardData(CF_UNICODETEXT) {
            Ok(h) => {
                let g = HGLOBAL(h.0);
                let p = GlobalLock(g) as *const u16;
                if p.is_null() { None } else {
                    let max = GlobalSize(g) / 2;
                    let mut n = 0;
                    while n < max && *p.add(n) != 0 { n += 1; }
                    let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
                    let _ = GlobalUnlock(g);
                    Some(s.replace("\r\n", "\n"))
                }
            }
            Err(_) => None,
        }
    };
    unsafe { let _ = CloseClipboard(); }
    out
}
