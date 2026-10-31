//! Hardware probe: HID++ battery features on the Logitech receiver and a purely
//! passive listener for the vendor collections of the XIBERIA K02BS.

use crate::hid::{self, HidDevice, InputReader};
use crate::logi::Hidpp;
use crate::util;
use crate::win;
use std::time::{Duration, Instant};

pub const LOGITECH_VID: u16 = 0x046D;
pub const G703_RECEIVER_PID: u16 = 0xC539;
pub const XIBERIA_VID: u16 = 0x10D6;
pub const K02BS_PID: u16 = 0x4801;

pub fn run() {
    logln!("===== 2.4G battery viewer / probe =====");
    let paths = hid::enumerate();
    logln!("HID top-level collections: {}", paths.len());

    logln!("");
    logln!("----- Logitech receiver 046D:C539 (G703 LIGHTSPEED) -----");
    let logi: Vec<hid::HidPath> = paths
        .iter()
        .filter(|p| p.vid == LOGITECH_VID && p.pid == G703_RECEIVER_PID)
        .cloned()
        .collect();
    if logi.is_empty() {
        logln!("receiver not present");
    }
    for p in &logi {
        probe_logitech(p);
    }

    logln!("");
    logln!("----- XIBERIA K02BS 10D6:4801 -----");
    let xib: Vec<hid::HidPath> = paths
        .iter()
        .filter(|p| p.vid == XIBERIA_VID && p.pid == K02BS_PID)
        .cloned()
        .collect();
    if xib.is_empty() {
        logln!("K02BS not present");
    }
    for p in &xib {
        describe_only(p);
    }

    logln!("");
    logln!("===== probe finished =====");
}

fn describe_only(p: &hid::HidPath) {
    match HidDevice::open(&p.path) {
        Some(dev) => {
            logln!(
                "-- mi={:?} col={:?} product={:?} usage=0x{:04X}/0x{:04X} in/out/feat={}/{}/{}",
                p.mi,
                p.col,
                dev.product,
                dev.caps.UsagePage,
                dev.caps.Usage,
                dev.caps.InputReportByteLength,
                dev.caps.OutputReportByteLength,
                dev.caps.FeatureReportByteLength
            );
            let desc = dev.report_descriptor();
            if desc.is_empty() {
                logln!("   descriptor unavailable (err {})", unsafe {
                    win::GetLastError()
                });
            } else {
                let layout = hid::parse_report_descriptor(&desc);
                logln!(
                    "   descriptor {} bytes -> in={:?} out={:?}",
                    desc.len(),
                    layout.input,
                    layout.output
                );
                logln!("   descriptor: {}", util::hex(&desc));
            }
        }
        None => logln!(
            "-- mi={:?} col={:?} open FAILED err={}",
            p.mi,
            p.col,
            unsafe { win::GetLastError() }
        ),
    }
}

fn probe_logitech(p: &hid::HidPath) {
    let dev = match HidDevice::open(&p.path) {
        Some(d) => d,
        None => {
            logln!(
                "-- mi={:?} col={:?} info open FAILED err={}",
                p.mi,
                p.col,
                unsafe { win::GetLastError() }
            );
            return;
        }
    };
    let in_len = dev.caps.InputReportByteLength as usize;
    let out_len = dev.caps.OutputReportByteLength as usize;
    logln!(
        "-- mi={:?} col={:?} product={:?} usage=0x{:04X}/0x{:04X} in/out/feat={}/{}/{}",
        p.mi,
        p.col,
        dev.product,
        dev.caps.UsagePage,
        dev.caps.Usage,
        in_len,
        out_len,
        dev.caps.FeatureReportByteLength
    );
    let desc = dev.report_descriptor();
    if desc.is_empty() {
        logln!("   descriptor unavailable (err {})", unsafe {
            win::GetLastError()
        });
    } else {
        let layout = hid::parse_report_descriptor(&desc);
        logln!(
            "   descriptor {} bytes -> in={:?} out={:?}",
            desc.len(),
            layout.input,
            layout.output
        );
    }
    if in_len < 3 || out_len < 3 {
        logln!("   no usable output/input reports -> not a HID++ channel");
        return;
    }
    let hp = match Hidpp::open(&p.path, in_len, out_len) {
        Some(h) => h,
        None => {
            logln!("   Hidpp transport open FAILED err={}", unsafe {
                win::GetLastError()
            });
            return;
        }
    };
    drop(dev);
    logln!("   HID++ transport ready (in {in_len} / out {out_len})");

    let mut live: Vec<u8> = Vec::new();
    for index in [1u8, 2, 3, 4, 5, 6, 0xFF] {
        let t0 = Instant::now();
        let res = hp.call(index, 0x00, 0x01, &[]);
        let ms = t0.elapsed().as_millis();
        match res {
            Some(r) if r.len() >= 2 => {
                logln!("   dev {index:02X}: HID++ {}.{} [{ms} ms]", r[0], r[1]);
                live.push(index);
            }
            Some(r) => logln!(
                "   dev {index:02X}: short reply {} [{ms} ms]",
                util::hex(&r)
            ),
            None => logln!("   dev {index:02X}: no reply [{ms} ms]"),
        }
    }
    for index in live {
        probe_device(&hp, index);
    }
}

fn probe_device(hp: &Hidpp, index: u8) {
    if let Some(name) = hp.device_name(index) {
        logln!("   dev {index:02X}: name {name:?}");
    }
    let plan: [(u16, &[u8]); 4] = [
        (0x0003, &[0x00, 0x01]),
        (0x1004, &[0x00, 0x01]),
        (0x1001, &[0x00]),
        (0x1000, &[0x00]),
    ];
    for (fid, funcs) in plan {
        match hp.feature(index, fid) {
            Some(fi) => {
                for &f in funcs {
                    match hp.call(index, fi, f, &[]) {
                        Some(r) => {
                            logln!(
                                "   dev {index:02X}: feature {fid:#06X} idx {fi:#04X} func {f:#02X} -> {}",
                                util::hex(&r)
                            );
                            parse_battery(fid, f, &r);
                        }
                        None => logln!(
                            "   dev {index:02X}: feature {fid:#06X} idx {fi:#04X} func {f:#02X} -> no reply"
                        ),
                    }
                }
            }
            None => logln!("   dev {index:02X}: feature {fid:#06X} absent"),
        }
    }
    match hp.register(index, 0x07) {
        Some(r) => logln!("   dev {index:02X}: HID++1.0 reg 0x07 -> {}", util::hex(&r)),
        None => logln!("   dev {index:02X}: HID++1.0 reg 0x07 -> no reply"),
    }
}

fn parse_battery(feature_id: u16, function: u8, r: &[u8]) {
    match (feature_id, function) {
        (0x1000, 0x00) if !r.is_empty() => {
            logln!("      => BATTERY_LEVEL discharge={}%", r[0]);
        }
        (0x1001, 0x00) if r.len() >= 2 => {
            let mv = u16::from_le_bytes([r[0], r[1]]);
            logln!("      => BATTERY_VOLTAGE {mv} mV");
        }
        (0x1004, 0x00) if r.len() >= 2 => {
            logln!(
                "      => LEVEL_STATUS discharge={}% status=0x{:02X}",
                r[0],
                r[1]
            );
        }
        (0x1004, 0x01) => logln!("      => LEVEL_STATUS capabilities {}", util::hex(r)),
        _ => {}
    }
}

pub fn listen(secs: u64) {
    logln!("===== passive input listener: K02BS 10D6:4801, {secs}s per vendor collection =====");
    let paths = hid::enumerate();
    let targets: Vec<hid::HidPath> = paths
        .into_iter()
        .filter(|p| p.vid == XIBERIA_VID && p.pid == K02BS_PID)
        .collect();
    if targets.is_empty() {
        logln!("K02BS not present");
        return;
    }
    for p in &targets {
        let (in_len, usage_page) = match HidDevice::open(&p.path) {
            Some(d) => (d.caps.InputReportByteLength as usize, d.caps.UsagePage),
            None => {
                logln!(
                    "-- mi={:?} col={:?} open FAILED err={}",
                    p.mi,
                    p.col,
                    unsafe { win::GetLastError() }
                );
                continue;
            }
        };
        if in_len == 0 {
            logln!(
                "-- mi={:?} col={:?} usage=0x{usage_page:04X} has no input reports",
                p.mi,
                p.col
            );
            continue;
        }
        let window = if usage_page >= 0xFF00 { secs } else { 2 };
        logln!(
            "-- mi={:?} col={:?} usage=0x{usage_page:04X} len={in_len} window={window}s",
            p.mi,
            p.col
        );
        match InputReader::open(&p.path, in_len) {
            Some(reader) => {
                let deadline = Instant::now() + Duration::from_secs(window);
                let mut seen = 0usize;
                while Instant::now() < deadline {
                    if let Some(data) = reader.read(300) {
                        seen += 1;
                        logln!("   input#{seen} {}", util::hex(&data));
                    }
                }
                logln!("   captured {seen} report(s)");
            }
            None => logln!("   reader open FAILED err={}", unsafe {
                win::GetLastError()
            }),
        }
    }
    logln!("===== listen finished =====");
}
