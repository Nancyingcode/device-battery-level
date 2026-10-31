//! Cross-process mutual exclusion through a named Win32 mutex.
//!
//! Two processes reading the same HID++ collection steal each other's input
//! reports, which looks exactly like an absent device. The tray and any CLI
//! diagnostics therefore take turns on the device channel, and the tray itself
//! is limited to one copy so the notification area never shows two pairs of
//! icons.

use crate::util;
use crate::win;
use std::ptr;

pub struct Guard {
    handle: win::Handle,
}

impl Guard {
    /// Waits up to `timeout_ms` for the named mutex.
    pub fn acquire(name: &str, timeout_ms: u32) -> Option<Guard> {
        let wide = util::to_wide(name);
        let handle = unsafe { win::CreateMutexW(ptr::null(), 0, wide.as_ptr()) };
        if win::bad_handle(handle) {
            return None;
        }
        let wait = unsafe { win::WaitForSingleObject(handle, timeout_ms) };
        if wait == win::WAIT_OBJECT_0 || wait == win::WAIT_ABANDONED {
            Some(Guard { handle })
        } else {
            unsafe { win::CloseHandle(handle) };
            None
        }
    }

    /// Non-blocking existence test: true when another process created the name.
    pub fn is_held(name: &str) -> bool {
        let wide = util::to_wide(name);
        let handle = unsafe { win::CreateMutexW(ptr::null(), 0, wide.as_ptr()) };
        if win::bad_handle(handle) {
            return false;
        }
        let taken = unsafe { win::GetLastError() } == win::ERROR_ALREADY_EXISTS;
        unsafe { win::CloseHandle(handle) };
        taken
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        unsafe {
            let _ = win::ReleaseMutex(self.handle);
            win::CloseHandle(self.handle);
        }
    }
}
