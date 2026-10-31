//! Console plumbing for a GUI-subsystem binary.
//!
//! The crate is compiled with `windows_subsystem = "windows"`, so launching the
//! exe never opens a console window. Command-line modes still want their output
//! on screen, so they attach to the console of the shell that started them (or
//! allocate one when there is none) — unless the caller redirected the standard
//! handles to a pipe or a file, which is what `pwsh` does when it captures
//! output; those handles are kept untouched.

use crate::win;
use std::ptr;

const FILE_TYPE_DISK: u32 = 0x0001;
const FILE_TYPE_PIPE: u32 = 0x0003;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn open_console_device(name: &str) -> win::Handle {
    let path = wide(name);
    unsafe {
        win::CreateFileW(
            path.as_ptr(),
            win::GENERIC_READ | win::GENERIC_WRITE,
            win::FILE_SHARE_READ | win::FILE_SHARE_WRITE,
            ptr::null(),
            win::OPEN_EXISTING,
            0,
            ptr::null_mut(),
        )
    }
}

/// True only for pipe/file redirection: those handles must survive, otherwise
/// `$out = & battery-viewer.exe once` would stop capturing our lines.
fn is_redirected(handle: win::Handle) -> bool {
    if win::bad_handle(handle) {
        return false;
    }
    let kind = unsafe { win::GetFileType(handle) };
    kind == FILE_TYPE_PIPE || kind == FILE_TYPE_DISK
}

/// Give a command-line mode somewhere to print. Must run before the first
/// write, because Rust resolves the standard handle once and caches it.
pub fn attach_for_cli() {
    unsafe {
        let existing = win::GetStdHandle(win::STD_OUTPUT_HANDLE);
        let keep_redirect = is_redirected(existing);

        // A console-subsystem parent may hand us console handles of a console
        // we are not attached to, so attaching is attempted even then.
        if win::AttachConsole(win::ATTACH_PARENT_PROCESS) == 0 && win::AllocConsole() == 0 {
            return;
        }
        if keep_redirect {
            return;
        }
        let out = open_console_device("CONOUT$");
        if !win::bad_handle(out) {
            win::SetStdHandle(win::STD_OUTPUT_HANDLE, out);
            win::SetStdHandle(win::STD_ERROR_HANDLE, out);
        }
        let input = open_console_device("CONIN$");
        if !win::bad_handle(input) {
            win::SetStdHandle(win::STD_INPUT_HANDLE, input);
        }
    }
}
