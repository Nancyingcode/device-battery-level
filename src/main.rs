#![windows_subsystem = "windows"]
#![allow(non_snake_case, dead_code)]

//! 2.4G battery viewer.
//!
//! The binary is a Windows GUI-subsystem application: opening it never shows a
//! console window. Command-line modes attach to the console of the shell that
//! started them (or allocate one) so their output stays visible.
//!
//! Modes:
//!   tray (default)   notification-area icons, one per device (no console)
//!   panel            open the tray application's control panel
//!   once             read all devices once and print the result
//!   apex4-probe      query Flydigi Apex 4 identity and battery
//!   k7-probe         query MCHOSE K7 V2 Ultra+ receiver identity and battery
//!   probe            HID++ / vendor capability probe dump
//!   listen <secs>    passive input-report capture for the K02BS
//!   vendor-probe     controlled vendor-frame probe for the K02BS
//!   k02bs-scan       vendor-collection diagnostic dump for the K02BS (read-only
//!                    unless K02BS_SCAN_WRITE=1 enables vendor writes)
//!   k02bs-caps       parsed report capabilities (report ids, usages) per collection
//!   k02bs-query      candidate queries on the vendor write path (needs
//!                    K02BS_SCAN_WRITE=1); stops if the device leaves the bus
//!   bt-probe         read-only Bluetooth evidence dump for the K02BS (pairing
//!                    table, devnode property store, battery property key)
//!   icon-preview     render every icon state into a BMP for visual QA

macro_rules! logln {
    ($($arg:tt)*) => {
        $crate::log::emit(&format!($($arg)*))
    };
}

mod battery;
mod bt;
mod console;
mod flydigi;
mod flydigi_service;
mod flydigi_ss3;
mod hid;
mod icon;
mod instance;
mod k02bs;
mod log;
mod logi;
mod mchose;
mod panel;
mod preview;
mod probe;
mod startup;
mod tray;
mod tray_icons;
mod util;
mod win;

/// One tray only: a second copy would duplicate the notification icons.
const TRAY_INSTANCE: &str = "Local\\2.4G-battery-viewer-tray";

fn main() {
    let started = std::time::Instant::now();
    let mut arguments = std::env::args().skip(1);
    let mode = arguments.next().unwrap_or_else(|| String::from("tray"));
    let prefix = match mode.as_str() {
        "once" => "once",
        "probe" => "probe",
        "listen" => "listen",
        "vendor-probe" => "vendor",
        "k02bs-scan" => "k02bs",
        "k02bs-caps" => "caps",
        "k02bs-query" => "query",
        "bt-probe" => "bt",
        "apex4-probe" => "apex4",
        "k7-probe" => "k7",
        "icon-preview" => "preview",
        "icon-styles" => "styles",
        _ => "tray",
    };

    if !matches!(mode.as_str(), "tray" | "panel") {
        console::attach_for_cli();
    }

    if let Some(path) = log::init_default(prefix) {
        log::console_line(&format!("LOG_FILE={path}"));
    }

    let code = match mode.as_str() {
        "tray" | "panel" => {
            // Per-monitor DPI awareness: without it Windows reports 96 DPI and
            // the tray icon is rendered at the wrong size on a scaled display.
            unsafe {
                if win::SetProcessDpiAwarenessContext(win::PER_MONITOR_AWARE_V2) == 0 {
                    win::SetProcessDPIAware();
                }
            }
            let open_panel = mode == "panel";
            if let Some(_instance) = instance::Guard::acquire(TRAY_INSTANCE, 0) {
                tray::run(open_panel)
            } else if open_panel || tray_icons::all_hidden() {
                tray::open_existing_panel()
            } else {
                logln!("[tray] another tray instance is already running; exiting");
                0
            }
        }
        "once" => {
            let g703 = battery::read_g703();
            let k02bs = battery::read_k02bs();
            let apex4 = flydigi::read_battery();
            let k7 = mchose::read_battery(false);
            logln!("G703 LIGHTSPEED : {:<10} [{}]", g703.summary(), g703.detail);
            logln!(
                "K02BS           : {:<10} [{}]",
                k02bs.summary(),
                k02bs.detail
            );
            logln!(
                "飞智八爪鱼 4    : {:<10} [{}]",
                apex4.summary(),
                apex4.detail
            );
            logln!("{} · {} [{}]", mchose::NAME, k7.summary(), k7.detail);
            0
        }
        "k7-probe" => {
            let reading = mchose::read_battery(true);
            logln!(
                "{} · {} [{}]",
                mchose::NAME,
                reading.summary(),
                reading.detail
            );
            if reading.percent.is_some() {
                0
            } else {
                1
            }
        }
        "apex4-probe" => {
            flydigi::probe();
            0
        }
        "probe" => {
            probe::run();
            0
        }
        "listen" => {
            let seconds = arguments
                .next()
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(20);
            probe::listen(seconds);
            0
        }
        "vendor-probe" => {
            let reading = battery::probe_k02bs();
            logln!(
                "K02BS vendor probe: {} [{}]",
                reading.summary(),
                reading.detail
            );
            0
        }
        "k02bs-scan" => {
            k02bs::scan();
            0
        }
        "k02bs-caps" => {
            k02bs::caps_dump();
            0
        }
        "k02bs-query" => {
            k02bs::query();
            0
        }
        "bt-probe" => {
            bt::probe();
            0
        }
        "icon-preview" => {
            let path = arguments
                .next()
                .unwrap_or_else(|| String::from("docs/icon-preview.bmp"));
            if preview::run(&path) {
                0
            } else {
                1
            }
        }
        "icon-styles" => {
            let dir = arguments.next().unwrap_or_else(|| String::from("docs"));
            if preview::run_all_styles(&dir) {
                0
            } else {
                1
            }
        }
        other => {
            logln!(
                "unknown mode '{other}'; modes: tray, panel, once, probe, apex4-probe, k7-probe, listen <secs>, vendor-probe, k02bs-scan, k02bs-caps, k02bs-query, bt-probe, icon-preview [path]"
            );
            2
        }
    };

    log::console_line(&format!("elapsed={:.1}s", started.elapsed().as_secs_f64()));
    if code != 0 {
        std::process::exit(code);
    }
}
