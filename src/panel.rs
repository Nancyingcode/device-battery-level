//! Modeless settings dialog on the tray thread.

use crate::{startup, util, win};
use std::cell::Cell;
use std::ptr;

// Resource identifiers in panel.rc.
const IDD_PANEL: usize = 101;
const IDC_STARTUP: i32 = 1001;
const IDC_STATUS: i32 = 1002;
const IDCANCEL: usize = 2;

thread_local! {
    static PANEL: Cell<win::Handle> = const { Cell::new(ptr::null_mut()) };
}

unsafe fn show_error(owner: win::Handle, message: &str) {
    const MB_ICONERROR: u32 = 0x10;
    logln!("[panel] {message}");
    let title = util::to_wide("2.4G Battery Viewer · 控制面板");
    win::MessageBoxW(
        owner,
        util::to_wide(message).as_ptr(),
        title.as_ptr(),
        MB_ICONERROR,
    );
}

unsafe fn display_startup(hwnd: win::Handle, state: Result<bool, String>) {
    let checkbox = win::GetDlgItem(hwnd, IDC_STARTUP);
    win::EnableWindow(checkbox, i32::from(state.is_ok()));
    win::CheckDlgButton(hwnd, IDC_STARTUP, u32::from(matches!(state, Ok(true))));
    let text = match &state {
        Ok(true) => "已添加到当前用户的 Windows 启动文件夹。",
        Ok(false) => "下次登录 Windows 时，需要手动启动程序。",
        Err(error) => {
            logln!("[panel] {error}");
            error.as_str()
        }
    };
    win::SetDlgItemTextW(hwnd, IDC_STATUS, util::to_wide(text).as_ptr());
}

unsafe extern "system" fn dialog_proc(
    hwnd: win::Handle,
    message: u32,
    wparam: usize,
    _: isize,
) -> isize {
    match message {
        win::WM_INITDIALOG => {
            display_startup(hwnd, startup::is_enabled());
            1
        }
        // The shortcut can change outside the app while the panel is open.
        win::WM_ACTIVATE if wparam & 0xffff != 0 => {
            display_startup(hwnd, startup::is_enabled());
            0
        }
        win::WM_COMMAND if wparam == IDC_STARTUP as usize => {
            let checked = win::IsDlgButtonChecked(hwnd, IDC_STARTUP) == 1;
            let result = startup::set_enabled(checked);
            // The auto-checkbox toggles before notification, even if the write fails.
            display_startup(hwnd, startup::is_enabled());
            if let Err(error) = result {
                show_error(hwnd, &error);
            }
            1
        }
        win::WM_COMMAND if wparam == IDCANCEL => win::DestroyWindow(hwnd) as isize,
        win::WM_CLOSE => win::DestroyWindow(hwnd) as isize,
        win::WM_DESTROY => {
            PANEL.set(ptr::null_mut());
            0
        }
        _ => 0,
    }
}

unsafe fn create(owner: win::Handle) -> win::Handle {
    win::CreateDialogParamW(
        win::GetModuleHandleW(ptr::null()),
        IDD_PANEL as *const u16,
        owner,
        dialog_proc,
        0,
    )
}

pub unsafe fn show(owner: win::Handle) {
    let mut hwnd = PANEL.get();
    if hwnd.is_null() {
        hwnd = create(owner);
        if hwnd.is_null() {
            let error = std::io::Error::last_os_error();
            show_error(owner, &format!("无法打开控制面板：{error}"));
            return;
        }
        PANEL.set(hwnd);
    }
    win::ShowWindow(hwnd, win::SW_SHOW);
    win::SetForegroundWindow(hwnd);
}

/// Route Tab, Space and Escape through the dialog manager without a nested loop.
pub unsafe fn handle_message(message: &mut win::Msg) -> bool {
    let hwnd = PANEL.get();
    !hwnd.is_null() && win::IsDialogMessageW(hwnd, message) != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn SendDlgItemMessageW(hwnd: win::Handle, id: i32, msg: u32, w: usize, l: isize) -> isize;
    }

    #[test]
    fn checkbox_persists_across_panel_reopens() {
        const BM_CLICK: u32 = 0x00F5;
        let (shortcut, _) = startup::paths().unwrap();
        let folder = shortcut.parent().unwrap();
        std::fs::create_dir(folder).unwrap();
        unsafe {
            for enabled in [true, false] {
                let hwnd = create(ptr::null_mut());
                assert!(!hwnd.is_null());
                PANEL.set(hwnd);
                assert!(!win::GetDlgItem(hwnd, IDC_STATUS).is_null());
                assert_eq!(
                    win::IsDlgButtonChecked(hwnd, IDC_STARTUP),
                    u32::from(!enabled)
                );
                SendDlgItemMessageW(hwnd, IDC_STARTUP, BM_CLICK, 0, 0);
                assert_eq!(shortcut.exists(), enabled);
                assert_eq!(
                    win::IsDlgButtonChecked(hwnd, IDC_STARTUP),
                    u32::from(enabled)
                );
                SendDlgItemMessageW(hwnd, IDCANCEL as i32, BM_CLICK, 0, 0);
                assert!(PANEL.get().is_null());
            }
        }
        std::fs::remove_dir(folder).unwrap();
    }
}
