//! Notification-area UI: one icon per device, refreshed by a polling thread.

use crate::battery::{self, Reading};
use crate::icon::{self, Glyph};
use crate::panel;
use crate::tray_icons::{self, DEVICES};
use crate::util;
use crate::win;
use std::cell::Cell;
use std::mem::size_of;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread;

const WM_TRAY: u32 = win::WM_APP + 1;
const WM_SNAPSHOT: u32 = win::WM_APP + 2;
const WM_CONTEXTMENU: u32 = 0x007B;
const NIN_SELECT: u32 = 0x0400;
const ID_EXIT: usize = 1;
const ID_REFRESH: usize = 100;
const ID_PANEL: usize = 101;
const TRAY_CLASS: &str = "BatteryViewerTrayWnd";
const POLL_MS: u32 = 10_000;

// Shell operations can fail. Track registrations separately from preferences
// so the next battery update retries missing additions and pending removals.
thread_local! {
    static REGISTERED: Cell<[bool; DEVICES.len()]> = const { Cell::new([false; DEVICES.len()]) };
}

static SNAPSHOT: Mutex<Option<[Reading; DEVICES.len()]>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);
static ICON_CACHE: Mutex<Vec<(u32, usize)>> = Mutex::new(Vec::new());

fn icon_key(style: icon::Style, glyph: Glyph, percent: Option<u8>, charging: bool) -> u32 {
    let shape = match glyph {
        Glyph::Mouse => 0u32,
        Glyph::Headset => 1u32,
        Glyph::Gamepad => 2u32,
    };
    let level = percent.map(|value| value as u32).unwrap_or(255);
    (style.index() << 14) | (shape << 12) | (level << 3) | ((charging as u32) << 2)
}

fn icon_for(glyph: Glyph, percent: Option<u8>, charging: bool) -> win::Handle {
    let style = icon::Style::from_env();
    let key = icon_key(style, glyph, percent, charging);
    if let Ok(cache) = ICON_CACHE.lock() {
        for (cached_key, handle) in cache.iter() {
            if *cached_key == key {
                return *handle as win::Handle;
            }
        }
    }
    let handle = icon::build_styled(style, glyph, percent, charging);
    if let Ok(mut cache) = ICON_CACHE.lock() {
        cache.push((key, handle as usize));
    }
    handle
}

fn write_wide(destination: &mut [u16], text: &str) {
    let mut index = 0;
    for unit in text.encode_utf16() {
        if index + 1 >= destination.len() {
            break;
        }
        destination[index] = unit;
        index += 1;
    }
    destination[index] = 0;
}

fn poll_summary([g703, k02bs, apex4, k7]: &[Reading; DEVICES.len()]) -> String {
    format!(
        "[tray] polled: G703 {} / K02BS {} [{}] / 八爪鱼 4 {} [{}] / {} {} [{}]",
        g703.summary(),
        k02bs.summary(),
        k02bs.detail,
        apex4.summary(),
        apex4.detail,
        crate::mchose::NAME,
        k7.summary(),
        k7.detail
    )
}

fn request_refresh(hwnd: usize) {
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    thread::spawn(move || {
        let readings = [
            battery::read_g703(),
            battery::read_k02bs(),
            crate::flydigi::read_battery(),
            crate::mchose::read_battery(false),
        ];
        crate::log::emit(&poll_summary(&readings));
        if let Ok(mut slot) = SNAPSHOT.lock() {
            *slot = Some(readings);
        }
        BUSY.store(false, Ordering::SeqCst);
        unsafe {
            win::PostMessageW(hwnd as win::Handle, WM_SNAPSHOT, 0, 0);
        }
    });
}

unsafe fn icon_data(hwnd: win::Handle, index: usize) -> win::NotifyIconDataW {
    let mut data: win::NotifyIconDataW = std::mem::zeroed();
    data.cbSize = size_of::<win::NotifyIconDataW>() as u32;
    data.hWnd = hwnd;
    data.uID = (index + 1) as u32;
    data
}

pub unsafe fn sync_icons(hwnd: win::Handle) {
    let snapshot = match SNAPSHOT.lock() {
        Ok(guard) => guard.clone(),
        Err(_) => None,
    };
    let visible = tray_icons::visible();
    let mut registered = REGISTERED.get();
    for (index, device) in DEVICES.iter().enumerate() {
        if !visible[index] {
            if registered[index] {
                let removed = win::Shell_NotifyIconW(win::NIM_DELETE, &icon_data(hwnd, index));
                registered[index] = removed == 0;
                logln!("[tray] {}: NIM_DELETE={}", device.name, removed != 0);
            }
            continue;
        }
        let reading = snapshot.as_ref().map(|devices| &devices[index]);
        registered[index] = show_icon(hwnd, index, reading, registered[index]);
    }
    REGISTERED.set(registered);
}

unsafe fn show_icon(
    hwnd: win::Handle,
    index: usize,
    reading: Option<&Reading>,
    registered: bool,
) -> bool {
    let name = DEVICES[index].name;
    let glyph = DEVICES[index].glyph;
    let mut data = icon_data(hwnd, index);
    data.uFlags = win::NIF_MESSAGE | win::NIF_ICON | win::NIF_TIP | win::NIF_SHOWTIP;
    data.uCallbackMessage = WM_TRAY;
    let percent = reading.and_then(|r| r.percent);
    let charging = reading.and_then(|r| r.charging).unwrap_or(false);
    data.hIcon = icon_for(glyph, percent, charging);
    if win::bad_handle(data.hIcon) {
        logln!(
            "[tray] {name}: HICON creation FAILED for {percent:?} (err {})",
            win::GetLastError()
        );
    }
    if let Some(reading) = reading {
        let mut tip = format!("{name} · {}", reading.summary());
        let needs_detail = matches!(glyph, Glyph::Gamepad)
            || (name == crate::mchose::NAME && reading.percent.is_none());
        if needs_detail {
            tip.push('\n');
            tip.push_str(&reading.detail);
        }
        write_wide(&mut data.szTip, &tip);
        logln!("[tray] {name}: {} [{}]", reading.summary(), reading.detail);
    } else {
        write_wide(&mut data.szTip, &format!("{name} · 读取中"));
    }
    // Explorer may have restarted since the last successful registration.
    if registered && win::Shell_NotifyIconW(win::NIM_MODIFY, &data) != 0 {
        return true;
    }
    let added = win::Shell_NotifyIconW(win::NIM_ADD, &data);
    data.uTimeoutOrVersion = win::NOTIFYICON_VERSION_4;
    let versioned = added != 0 && win::Shell_NotifyIconW(win::NIM_SETVERSION, &data) != 0;
    logln!(
        "[tray] icon {} {name}: NIM_ADD={} NIM_SETVERSION={versioned} err={}",
        data.uID,
        added != 0,
        win::GetLastError()
    );
    // A transient shell error doesn't prove that the old icon disappeared.
    registered || added != 0
}

unsafe fn show_menu(hwnd: win::Handle) {
    let menu = win::CreatePopupMenu();
    if win::bad_handle(menu) {
        return;
    }
    let snapshot = match SNAPSHOT.lock() {
        Ok(guard) => guard.clone(),
        Err(_) => None,
    };
    for (index, device) in DEVICES.iter().enumerate() {
        let name = device.name;
        let text = match &snapshot {
            Some(devices) => format!("{name}: {}", devices[index].summary()),
            None => format!("{name}: 读取中"),
        };
        let wide = util::to_wide(&text);
        win::AppendMenuW(menu, win::MF_STRING | win::MF_GRAYED, 0, wide.as_ptr());
        if matches!(device.glyph, Glyph::Gamepad) {
            if let Some(devices) = &snapshot {
                let detail = util::to_wide(&devices[index].detail);
                win::AppendMenuW(menu, win::MF_STRING | win::MF_GRAYED, 0, detail.as_ptr());
            }
        }
    }
    let separator = util::to_wide("");
    win::AppendMenuW(menu, win::MF_SEPARATOR, 0, separator.as_ptr());
    let refresh = util::to_wide("立即刷新");
    win::AppendMenuW(menu, win::MF_STRING, ID_REFRESH, refresh.as_ptr());
    let settings = util::to_wide("控制面板…");
    win::AppendMenuW(menu, win::MF_STRING, ID_PANEL, settings.as_ptr());
    let quit = util::to_wide("退出");
    win::AppendMenuW(menu, win::MF_STRING, ID_EXIT, quit.as_ptr());

    let mut point: win::Point = std::mem::zeroed();
    win::GetCursorPos(&mut point);
    win::SetForegroundWindow(hwnd);
    let command = win::TrackPopupMenu(
        menu,
        win::TPM_RIGHTBUTTON | win::TPM_RETURNCMD | win::TPM_NONOTIFY | win::TPM_LEFTALIGN,
        point.x,
        point.y,
        0,
        hwnd,
        ptr::null(),
    );
    win::DestroyMenu(menu);
    menu_command(hwnd, command as usize);
}

unsafe fn menu_command(hwnd: win::Handle, command: usize) {
    match command {
        ID_EXIT => {
            win::DestroyWindow(hwnd);
        }
        ID_REFRESH => request_refresh(hwnd as usize),
        ID_PANEL => panel::show(hwnd),
        _ => {}
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: win::Handle,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match message {
        WM_TRAY => {
            let event = (lparam as u32) & 0xFFFF;
            match event {
                WM_CONTEXTMENU | win::WM_RBUTTONUP => show_menu(hwnd),
                win::WM_LBUTTONUP | NIN_SELECT => request_refresh(hwnd as usize),
                _ => {}
            }
            0
        }
        WM_SNAPSHOT => {
            sync_icons(hwnd);
            0
        }
        win::WM_TIMER => {
            request_refresh(hwnd as usize);
            0
        }
        win::WM_COMMAND => {
            menu_command(hwnd, wparam & 0xFFFF);
            0
        }
        win::WM_DESTROY => {
            for (index, registered) in REGISTERED.get().into_iter().enumerate() {
                if registered {
                    win::Shell_NotifyIconW(win::NIM_DELETE, &icon_data(hwnd, index));
                }
            }
            win::KillTimer(hwnd, 1);
            win::PostQuitMessage(0);
            0
        }
        _ => win::DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

/// Startup self-check: records what the tray needs and what it cannot verify.
/// When Windows folds the icons, only the user promotes them.
fn log_tray_startup_notes() {
    logln!(
        "[tray] self-check: style {} · render {} px (system tray slot {} px) · devices {} · poll {} ms",
        crate::icon::Style::from_env().label(),
        crate::icon::tray_icon_size(),
        crate::icon::system_icon_size(),
        DEVICES.len(),
        POLL_MS
    );
    logln!(
        "[tray] self-check: NIM_ADD/NIM_SETVERSION results are logged below; if icons are folded, enable them in Settings > Personalization > Taskbar > Other system tray icons"
    );
}

pub fn open_existing_panel() -> i32 {
    unsafe {
        let class_name = util::to_wide(TRAY_CLASS);
        let hwnd = win::FindWindowW(class_name.as_ptr(), ptr::null());
        if hwnd.is_null() || win::PostMessageW(hwnd, win::WM_COMMAND, ID_PANEL, 0) == 0 {
            logln!("[tray] could not reach the running tray to open the panel");
            return 1;
        }
    }
    0
}

pub fn run(open_panel: bool) -> i32 {
    unsafe {
        let instance = win::GetModuleHandleW(ptr::null());
        let class_name = util::to_wide(TRAY_CLASS);
        let window_class = win::WndClassW {
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: ptr::null_mut(),
            hCursor: win::LoadCursorW(ptr::null_mut(), 32512 as *const u16),
            hbrBackground: ptr::null_mut(),
            lpszMenuName: ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        if win::RegisterClassW(&window_class) == 0 {
            logln!("[tray] RegisterClassW failed: {}", win::GetLastError());
        }
        let title = util::to_wide("2.4G Battery Viewer");
        let hwnd = win::CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            instance,
            ptr::null(),
        );
        if win::bad_handle(hwnd) {
            logln!("[tray] CreateWindowExW failed: {}", win::GetLastError());
            return 1;
        }
        log_tray_startup_notes();
        sync_icons(hwnd);
        logln!(
            "[tray] {} icons added, polling every {} ms",
            REGISTERED.get().iter().filter(|&&added| added).count(),
            POLL_MS
        );
        win::SetTimer(hwnd, 1, POLL_MS, ptr::null());
        request_refresh(hwnd as usize);
        if open_panel {
            panel::show(hwnd);
        }

        let mut message: win::Msg = std::mem::zeroed();
        loop {
            let result = win::GetMessageW(&mut message, ptr::null_mut(), 0, 0);
            if result <= 0 {
                break;
            }
            if panel::handle_message(&mut message) {
                continue;
            }
            win::TranslateMessage(&message);
            win::DispatchMessageW(&message);
        }
        logln!("[tray] message loop finished");
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn poll_summary_includes_k7_status_and_diagnostic() {
        let charging = Reading {
            percent: Some(86),
            charging: Some(true),
            ..Reading::unknown("2.4G · 3837:4026 · link=2 charge=1")
        };
        for (k7, expected) in [
            (charging, "86% 充电中 [2.4G · 3837:4026 · link=2 charge=1]"),
            (
                Reading::unknown("接收器在位，鼠标未就绪"),
                "不可读 [接收器在位，鼠标未就绪]",
            ),
            (
                Reading::absent("2.4G 接收器未连接"),
                "未连接 [2.4G 接收器未连接]",
            ),
        ] {
            let readings = [
                Reading::absent(""),
                Reading::absent(""),
                Reading::absent(""),
                k7,
            ];
            assert!(poll_summary(&readings)
                .ends_with(&format!(" / {} {expected}", crate::mchose::NAME)));
        }
    }

    #[test]
    fn icon_cache_keeps_styles_shapes_and_levels_separate() {
        let mut keys = HashSet::new();
        for style in icon::Style::all() {
            for glyph in [Glyph::Mouse, Glyph::Headset, Glyph::Gamepad] {
                for percent in (0..=100).map(Some).chain([None]) {
                    for charging in [false, true] {
                        assert!(keys.insert(icon_key(style, glyph, percent, charging)));
                    }
                }
            }
        }
    }
}
