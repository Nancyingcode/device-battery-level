//! Modeless settings dialog on the tray thread.

use crate::tray_icons::{self, DEVICES};
use crate::{startup, tray, util, win};
use std::cell::Cell;
use std::ptr;

// Resource identifiers in panel.rc.
const IDD_PANEL: usize = 101;
const IDC_STARTUP: i32 = 1001;
const IDC_STATUS: i32 = 1002;
const IDC_ICON_HINT: i32 = 1003;
const IDC_EXIT: usize = 1004;
const IDC_ICON_FIRST: usize = 1010;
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

unsafe fn display_icons(hwnd: win::Handle) {
    let visible = tray_icons::visible();
    for (index, device) in DEVICES.iter().enumerate() {
        let id = (IDC_ICON_FIRST + index) as i32;
        win::SetDlgItemTextW(hwnd, id, util::to_wide(device.name).as_ptr());
        win::CheckDlgButton(hwnd, id, u32::from(visible[index]));
    }
    let hint = if tray_icons::all_hidden() {
        "关闭面板后，再次运行程序即可打开图标设置。"
    } else {
        "取消勾选即可隐藏图标，电量仍会更新。"
    };
    win::SetDlgItemTextW(hwnd, IDC_ICON_HINT, util::to_wide(hint).as_ptr());
}

unsafe extern "system" fn dialog_proc(
    hwnd: win::Handle,
    message: u32,
    wparam: usize,
    _: isize,
) -> isize {
    match message {
        win::WM_INITDIALOG => {
            display_icons(hwnd);
            display_startup(hwnd, startup::is_enabled());
            1
        }
        // The shortcut can change outside the app while the panel is open.
        win::WM_ACTIVATE if wparam & 0xffff != 0 => {
            display_startup(hwnd, startup::is_enabled());
            0
        }
        win::WM_COMMAND if (IDC_ICON_FIRST..IDC_ICON_FIRST + DEVICES.len()).contains(&wparam) => {
            let checked = win::IsDlgButtonChecked(hwnd, wparam as i32) == 1;
            let result = tray_icons::set_visible(wparam - IDC_ICON_FIRST, checked);
            display_icons(hwnd);
            if let Err(error) = result {
                show_error(hwnd, &format!("无法保存托盘图标设置：{error}"));
            } else {
                let owner = win::GetParent(hwnd);
                if !owner.is_null() {
                    tray::sync_icons(owner);
                }
            }
            1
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
        win::WM_COMMAND if wparam == IDC_EXIT => {
            win::PostMessageW(win::GetParent(hwnd), win::WM_CLOSE, 0, 0);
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

    const BM_CLICK: u32 = 0x00F5;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn SendDlgItemMessageW(hwnd: win::Handle, id: i32, msg: u32, w: usize, l: isize) -> isize;
        fn GetDlgItemTextW(hwnd: win::Handle, id: i32, text: *mut u16, size: i32) -> u32;
    }

    unsafe fn label(hwnd: win::Handle, id: i32) -> String {
        let mut text = [0; 128];
        let len = GetDlgItemTextW(hwnd, id, text.as_mut_ptr(), text.len() as i32);
        String::from_utf16_lossy(&text[..len as usize])
    }

    #[test]
    fn device_checkboxes_toggle_independently_and_can_restore_from_all_hidden() {
        unsafe {
            let hwnd = create(ptr::null_mut());
            assert!(!hwnd.is_null());
            let mut expected = [true; DEVICES.len()];
            for (index, device) in DEVICES.iter().enumerate() {
                let id = (IDC_ICON_FIRST + index) as i32;
                assert_eq!(label(hwnd, id), device.name);
                assert_eq!(win::IsDlgButtonChecked(hwnd, id), 1);
                SendDlgItemMessageW(hwnd, id, BM_CLICK, 0, 0);
                expected[index] = false;
                assert_eq!(tray_icons::visible(), expected);
            }
            assert!(label(hwnd, IDC_ICON_HINT).contains("再次运行"));
            assert!(!win::GetDlgItem(hwnd, IDC_EXIT as i32).is_null());
            win::DestroyWindow(hwnd);

            let hwnd = create(ptr::null_mut());
            assert!(!hwnd.is_null());
            for index in 0..DEVICES.len() {
                assert_eq!(
                    win::IsDlgButtonChecked(hwnd, (IDC_ICON_FIRST + index) as i32),
                    0
                );
            }
            SendDlgItemMessageW(hwnd, (IDC_ICON_FIRST + 3) as i32, BM_CLICK, 0, 0);
            assert_eq!(tray_icons::visible(), [false, false, false, true]);
            assert!(!label(hwnd, IDC_ICON_HINT).contains("再次运行"));
            assert!(!startup::is_enabled().unwrap());
            win::DestroyWindow(hwnd);
        }
        let path = tray_icons::path().unwrap();
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn checkbox_persists_across_panel_reopens() {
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
