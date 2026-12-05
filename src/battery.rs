//! Battery providers: Logitech HID++ 2.0 over the Lightspeed receiver (G703)
//! and a controlled vendor-HID probe for the XIBERIA K02BS.

use crate::hid::{self, HidDevice, InputReader, OutputWriter};
use crate::instance;
use crate::logi::Hidpp;
use crate::util;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const LOGITECH_VID: u16 = 0x046D;
pub const G703_RECEIVER_PID: u16 = 0xC539;
pub const XIBERIA_VID: u16 = 0x10D6;
pub const K02BS_PID: u16 = 0x4801;

/// A reading stays quotable for this long after the device stopped answering.
const STALE_MAX_SECS: u64 = 1800;
/// The mouse sleeps when idle, so the first contact can take a while.
const DISCOVERY_TIMEOUT_MS: u64 = 900;
const FEATURE_TIMEOUT_MS: u64 = 1200;
/// Cross-process lock: two readers of the same HID++ collection steal each
/// other's input reports, which looks exactly like an absent device.
const HIDPP_LOCK: &str = "Local\\2.4G-battery-viewer-hidpp";
const HIDPP_LOCK_WAIT_MS: u32 = 8000;

/// Single-cell Li-ion discharge curve measured in millivolts.
const MV_CURVE: [(u16, i32); 10] = [
    (4200, 100),
    (4100, 95),
    (4000, 88),
    (3930, 80),
    (3860, 70),
    (3800, 60),
    (3740, 48),
    (3680, 35),
    (3600, 18),
    (3450, 3),
];

#[derive(Clone, Debug)]
pub struct Reading {
    pub percent: Option<u8>,
    pub charging: Option<bool>,
    pub present: bool,
    pub stale: bool,
    pub detail: String,
}

impl Reading {
    pub(crate) fn absent(detail: &str) -> Reading {
        Reading {
            percent: None,
            charging: None,
            present: false,
            stale: false,
            detail: detail.to_string(),
        }
    }

    pub(crate) fn unknown(detail: &str) -> Reading {
        Reading {
            percent: None,
            charging: None,
            present: true,
            stale: false,
            detail: detail.to_string(),
        }
    }

    pub fn summary(&self) -> String {
        match (self.percent, self.charging) {
            (Some(value), _) if self.stale => format!("\u{2248}{value}%"),
            (Some(value), Some(true)) => format!("{value}% 充电中"),
            (Some(value), _) => format!("{value}%"),
            (None, _) if !self.present => String::from("未连接"),
            (None, Some(true)) => String::from("充电中"),
            (None, _) => String::from("不可读"),
        }
    }
}

#[derive(Clone)]
struct Channel {
    path: String,
    in_len: usize,
    out_len: usize,
    dev: u8,
    f_status: Option<u8>,
    f_level: Option<u8>,
    f_voltage: Option<u8>,
}

static G703_CHANNEL: Mutex<Option<Channel>> = Mutex::new(None);
static G703_LAST: Mutex<Option<(Reading, Instant)>> = Mutex::new(None);
static K02BS_LAST: Mutex<Option<(Reading, Instant)>> = Mutex::new(None);

fn lock<T>(slot: &Mutex<T>) -> MutexGuard<'_, T> {
    match slot.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn remember(reading: &Reading) {
    let mut slot = lock(&G703_LAST);
    *slot = Some((reading.clone(), Instant::now()));
}

fn last_good() -> Option<(Reading, u64)> {
    let guard = lock(&G703_LAST);
    let (reading, at) = guard.as_ref()?;
    let age = at.elapsed().as_secs();
    if age > STALE_MAX_SECS {
        return None;
    }
    Some((reading.clone(), age))
}

fn receiver_present() -> bool {
    hid::enumerate()
        .iter()
        .any(|path| path.vid == LOGITECH_VID && path.pid == G703_RECEIVER_PID)
}

pub fn read_g703() -> Reading {
    // The tray polls on a background thread and a CLI diagnostic may run at the
    // same time; without this lock one process eats the other's replies.
    let _hidpp_guard = match instance::Guard::acquire(HIDPP_LOCK, HIDPP_LOCK_WAIT_MS) {
        Some(guard) => guard,
        None => return Reading::absent("另一个实例正在查询 G703（HID++ 通道被占用）"),
    };
    {
        let mut cache = lock(&G703_CHANNEL);
        if let Some(channel) = cache.clone() {
            if let Some(reading) = poll_g703(&channel) {
                remember(&reading);
                return reading;
            }
            logln!("[g703] cached HID++ channel stopped answering, rediscovering");
            *cache = None;
        }
    }

    for pass in 0..2u32 {
        for channel in discover_g703() {
            if let Some(reading) = poll_g703(&channel) {
                logln!(
                    "[g703] channel {} dev {:#04X} status={:?} level={:?} voltage={:?}",
                    channel.path,
                    channel.dev,
                    channel.f_status,
                    channel.f_level,
                    channel.f_voltage
                );
                remember(&reading);
                let mut cache = lock(&G703_CHANNEL);
                *cache = Some(channel);
                return reading;
            }
        }
        if pass == 0 {
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    if !receiver_present() {
        return Reading::absent("接收器 046D:C539 未连接");
    }

    match last_good() {
        Some((last, age)) => {
            let detail = format!(
                "{} 秒前读到 {}；此刻接收器通道无应答（设备休眠）",
                age,
                last.summary()
            );
            logln!("[g703] {detail}");
            Reading {
                percent: last.percent,
                charging: None,
                present: true,
                stale: true,
                detail,
            }
        }
        None => Reading::absent("接收器 046D:C539 上没有可应答的 HID++ 通道"),
    }
}

fn discover_g703() -> Vec<Channel> {
    let mut found = Vec::new();
    for path in hid::enumerate() {
        if path.vid != LOGITECH_VID || path.pid != G703_RECEIVER_PID {
            continue;
        }
        let device = match HidDevice::open(&path.path) {
            Some(value) => value,
            None => continue,
        };
        let in_len = device.caps.InputReportByteLength as usize;
        let out_len = device.caps.OutputReportByteLength as usize;
        drop(device);
        if in_len < 7 || out_len < 7 {
            continue;
        }
        let hidpp = match Hidpp::open(&path.path, in_len, out_len) {
            Some(value) => value,
            None => continue,
        };
        let mut device_index = None;
        for index in [1u8, 2, 3, 4, 5, 6] {
            if let Some(reply) = hidpp.call_to(index, 0x00, 0x01, &[], DISCOVERY_TIMEOUT_MS) {
                if reply.len() >= 2 {
                    device_index = Some(index);
                    break;
                }
            }
        }
        let Some(index) = device_index else {
            logln!(
                "[g703] {} in/out {in_len}/{out_len}: no HID++ reply (device may be asleep)",
                path.path
            );
            continue;
        };
        let f_status = hidpp.feature(index, 0x1004);
        let f_level = hidpp.feature(index, 0x1000);
        let f_voltage = hidpp.feature(index, 0x1001);
        if f_status.is_none() && f_level.is_none() && f_voltage.is_none() {
            logln!("[g703] dev {index:#04X}: no battery feature (0x1000/0x1001/0x1004)");
        }
        found.push(Channel {
            path: path.path.clone(),
            in_len,
            out_len,
            dev: index,
            f_status,
            f_level,
            f_voltage,
        });
    }
    found
}

fn poll_g703(channel: &Channel) -> Option<Reading> {
    let hidpp = Hidpp::open(&channel.path, channel.in_len, channel.out_len)?;
    let mut version: Option<Vec<u8>> = None;
    for attempt in 0..2u32 {
        if let Some(reply) = hidpp.call_to(channel.dev, 0x00, 0x01, &[], DISCOVERY_TIMEOUT_MS) {
            if reply.len() >= 2 {
                version = Some(reply);
                break;
            }
        }
        if attempt == 0 {
            std::thread::sleep(Duration::from_millis(150));
        }
    }
    let version = version?;
    let base = format!(
        "HID++ {}.{} dev {:#04X}",
        version[0], version[1], channel.dev
    );

    if let Some(feature) = channel.f_status {
        if let Some(reply) = hidpp.call_to(channel.dev, feature, 0x00, &[], FEATURE_TIMEOUT_MS) {
            if let Some(percent) = status_percent(&reply) {
                return Some(Reading {
                    percent: Some(percent),
                    charging: status_charging(&reply),
                    present: true,
                    stale: false,
                    detail: format!(
                        "{base} · 0x1004 {}",
                        util::hex(&reply[..reply.len().min(6)])
                    ),
                });
            }
        }
    }

    if let Some(feature) = channel.f_level {
        if let Some(reply) = hidpp.call_to(channel.dev, feature, 0x00, &[], FEATURE_TIMEOUT_MS) {
            if let Some(percent) = level_percent(&reply) {
                return Some(Reading {
                    percent: Some(percent),
                    charging: None,
                    present: true,
                    stale: false,
                    detail: format!(
                        "{base} · 0x1000 {}",
                        util::hex(&reply[..reply.len().min(6)])
                    ),
                });
            }
        }
    }

    if let Some(feature) = channel.f_voltage {
        if let Some(reply) = hidpp.call_to(channel.dev, feature, 0x00, &[], FEATURE_TIMEOUT_MS) {
            if reply.len() >= 2 {
                let little = u16::from_le_bytes([reply[0], reply[1]]);
                let big = u16::from_be_bytes([reply[0], reply[1]]);
                let raw = util::hex(&reply[..reply.len().min(4)]);
                if plausible_mv(little) {
                    return Some(voltage_reading(&base, little, "小端", &raw, &reply));
                }
                if plausible_mv(big) {
                    return Some(voltage_reading(&base, big, "大端", &raw, &reply));
                }
                return Some(Reading {
                    percent: None,
                    charging: None,
                    present: true,
                    stale: false,
                    detail: format!("{base} · 0x1001 原始 {raw}（无法解释为电压）"),
                });
            }
        }
    }

    logln!("[g703] {base}: 有应答，但电量特性都没有返回");
    None
}

fn voltage_reading(base: &str, millivolts: u16, order: &str, raw: &str, reply: &[u8]) -> Reading {
    // 0x1001 uses bit 7 for external power and bits 0..2 for charge status.
    // Charge voltage can reach 4200 mV before charging finishes, so only the
    // device's full status may produce 100% (Linux hidpp20_battery_map_status_voltage).
    let (charging, full, status) = match reply.get(2).copied() {
        Some(flags) if flags & 0x80 == 0 => (Some(false), false, "未充电"),
        Some(flags) => match flags & 0x07 {
            0 => (Some(true), false, "充电中"),
            1 => (Some(false), true, "已充满"),
            2 => (Some(false), false, "已接电，未充电"),
            _ => (None, false, "充电状态未知"),
        },
        None => (None, false, "充电状态未知"),
    };
    let percent = if full {
        100
    } else {
        percent_from_mv(millivolts).min(99)
    };
    Reading {
        percent: Some(percent),
        charging,
        present: true,
        stale: false,
        detail: format!("{base} · 0x1001 {millivolts} mV（{order}）原始 {raw} · {status}"),
    }
}

fn status_percent(reply: &[u8]) -> Option<u8> {
    let level = *reply.first()? & 0x7F;
    if level > 100 {
        None
    } else {
        Some(level)
    }
}

fn status_charging(reply: &[u8]) -> Option<bool> {
    match reply.get(4).copied() {
        Some(0) => Some(false),
        Some(1) | Some(2) => Some(true),
        _ => None,
    }
}

fn level_percent(reply: &[u8]) -> Option<u8> {
    let raw = *reply.first()?;
    if raw & 0x80 == 0 {
        return None;
    }
    let level = raw & 0x7F;
    if level > 100 {
        None
    } else {
        Some(level)
    }
}

fn percent_from_mv(millivolts: u16) -> u8 {
    let highest = MV_CURVE[0];
    let lowest = MV_CURVE[MV_CURVE.len() - 1];
    if millivolts >= highest.0 {
        return 100;
    }
    if millivolts <= lowest.0 {
        return 0;
    }
    for pair in MV_CURVE.windows(2) {
        let (high_mv, high_percent) = pair[0];
        let (low_mv, low_percent) = pair[1];
        if millivolts <= high_mv && millivolts >= low_mv {
            let span = (high_mv - low_mv).max(1) as i32;
            let step = high_percent - low_percent;
            let offset = (millivolts - low_mv) as i32;
            return (low_percent + step * offset / span).clamp(0, 100) as u8;
        }
    }
    0
}

fn plausible_mv(millivolts: u16) -> bool {
    (2800..=4600).contains(&millivolts)
}

pub fn read_k02bs() -> Reading {
    let bt = crate::bt::read_battery();
    let last = lock(&K02BS_LAST)
        .as_ref()
        .map(|(reading, at)| (reading.clone(), at.elapsed().as_secs()));
    // The USB receiver stays present in Bluetooth mode; it must not mask a
    // working Bluetooth reading. Windows retains battery properties after
    // disconnection, so only a confirmed live link may refresh our cache.
    let receiver_present = k02bs_vendor_present();
    let reading = k02bs_reading(&bt, receiver_present, last);
    if reading.percent.is_some() && !reading.stale {
        *lock(&K02BS_LAST) = Some((reading.clone(), Instant::now()));
    }
    reading
}

fn k02bs_reading(
    bt: &crate::bt::BtReading,
    receiver_present: bool,
    last: Option<(Reading, u64)>,
) -> Reading {
    let bluetooth_connected = bt.connected == Some(true);
    if bluetooth_connected && bt.percent.is_some() {
        return Reading {
            percent: bt.percent,
            charging: None,
            present: true,
            stale: false,
            detail: bt.detail.clone(),
        };
    }
    let can_show_recent_reading = receiver_present || bluetooth_connected;
    if can_show_recent_reading {
        if let Some((last, age)) = last.filter(|(_, age)| *age <= STALE_MAX_SECS) {
            return Reading {
                percent: last.percent,
                charging: None,
                present: true,
                stale: true,
                detail: format!(
                    "{age} 秒前的 Windows 蓝牙读数；当前未取得新电量，最多保留 30 分钟；{}",
                    bt.detail
                ),
            };
        }
    }
    if receiver_present {
        return Reading::unknown(&format!(
            "K02BS 2.4G 接收器在位；2.4G 电量协议尚未适配；{}",
            bt.detail
        ));
    }
    let known_disconnected = !bt.paired || bt.connected == Some(false);
    if known_disconnected {
        Reading::absent(&bt.detail)
    } else {
        Reading::unknown(&bt.detail)
    }
}

fn k02bs_vendor_present() -> bool {
    for path in hid::enumerate() {
        if path.vid != XIBERIA_VID || path.pid != K02BS_PID {
            continue;
        }
        if let Some(device) = HidDevice::open(&path.path) {
            let in_len = device.caps.InputReportByteLength as usize;
            let out_len = device.caps.OutputReportByteLength as usize;
            if device.caps.UsagePage >= 0xFF00 && in_len >= 8 && out_len >= 8 {
                return true;
            }
        }
    }
    false
}

/// Legacy experiment frames; their device-side meaning is unknown. They are
/// not verified status queries and are never used by normal battery polling.
const VENDOR_FRAMES: [&[u8]; 9] = [
    &[0x01],
    &[0x02],
    &[0x03],
    &[0x04],
    &[0x05],
    &[0x0A],
    &[0x00, 0x01],
    &[0x00, 0x03],
    &[0x00, 0x04],
];

/// Controlled experiment: send a handful of candidate status queries to the
/// vendor collections and log every reply. No percentage is invented when the
/// device stays silent.
pub fn probe_k02bs() -> Reading {
    let mut targets = Vec::new();
    for path in hid::enumerate() {
        if path.vid != XIBERIA_VID || path.pid != K02BS_PID {
            continue;
        }
        if let Some(device) = HidDevice::open(&path.path) {
            let in_len = device.caps.InputReportByteLength as usize;
            let out_len = device.caps.OutputReportByteLength as usize;
            let usage = device.caps.UsagePage;
            drop(device);
            if usage >= 0xFF00 && in_len >= 8 && out_len >= 8 {
                targets.push((path.path.clone(), in_len, out_len, usage));
            }
        }
    }
    if targets.is_empty() {
        return Reading::absent("K02BS 厂商集合未找到");
    }
    for (path, in_len, out_len, usage) in targets {
        logln!("[k02bs] vendor collection {path} usage 0x{usage:04X} in/out {in_len}/{out_len}");
        if let Some(reading) = vendor_query(&path, in_len, out_len) {
            return reading;
        }
    }
    let reading = Reading::unknown("候选查询均无应答，协议未知");
    logln!("[k02bs] {}", reading.detail);
    reading
}

fn vendor_query(path: &str, in_len: usize, out_len: usize) -> Option<Reading> {
    let writer = OutputWriter::open(path, out_len)?;
    let reader = InputReader::open(path, in_len)?;
    for frame in VENDOR_FRAMES {
        let mut buffer = vec![0u8; out_len];
        for (index, byte) in frame.iter().enumerate() {
            if index < buffer.len() {
                buffer[index] = *byte;
            }
        }
        if !writer.send(&buffer) {
            continue;
        }
        if let Some(reply) = reader.read(600) {
            logln!(
                "[k02bs] query {} -> reply {}",
                util::hex(frame),
                util::hex(&reply)
            );
            return Some(Reading {
                percent: None,
                charging: None,
                present: true,
                stale: false,
                detail: format!("设备有应答 {}（厂商协议未解析）", util::hex(&reply)),
            });
        }
    }
    None
}

#[cfg(test)]
mod g703_tests {
    use super::voltage_reading;

    #[test]
    fn charging_at_4200_mv_is_not_a_full_battery() {
        let reading = voltage_reading("HID++", 4200, "大端", "10 68 80", &[0x10, 0x68, 0x80]);
        assert_eq!(reading.percent, Some(99));
        assert_eq!(reading.charging, Some(true));
        assert_eq!(reading.summary(), "99% 充电中");
    }

    #[test]
    fn voltage_flags_require_external_power_and_a_recognised_status() {
        for flags in 0..=u8::MAX {
            let reading = voltage_reading("HID++", 4200, "大端", "", &[0x10, 0x68, flags]);
            let expected = match (flags & 0x80, flags & 0x07) {
                (0, _) => (Some(false), Some(99)),
                (_, 0) => (Some(true), Some(99)),
                (_, 1) => (Some(false), Some(100)),
                (_, 2) => (Some(false), Some(99)),
                _ => (None, Some(99)),
            };
            assert_eq!(
                (reading.charging, reading.percent),
                expected,
                "flags {flags:#04X}"
            );
        }
    }

    #[test]
    fn full_status_overrides_the_voltage_estimate() {
        let reading = voltage_reading("HID++", 4100, "大端", "10 04 81", &[0x10, 0x04, 0x81]);
        assert_eq!(reading.percent, Some(100));
        assert_eq!(reading.charging, Some(false));
        assert!(reading.detail.ends_with("已充满"));
    }

    #[test]
    fn missing_flags_do_not_claim_charging_or_full() {
        let reading = voltage_reading("HID++", 4200, "大端", "10 68", &[0x10, 0x68]);
        assert_eq!(reading.percent, Some(99));
        assert_eq!(reading.charging, None);
        let discharging = voltage_reading("HID++", 3787, "大端", "0E CB 00", &[0x0E, 0xCB, 0]);
        assert_eq!(discharging.percent, Some(57));
        assert_eq!(discharging.charging, Some(false));
    }
}

#[cfg(test)]
mod k02bs_tests {
    use super::{k02bs_reading, Reading, STALE_MAX_SECS};
    use crate::bt::BtReading;

    fn bluetooth(connected: Option<bool>, percent: Option<u8>) -> BtReading {
        BtReading {
            paired: true,
            connected,
            percent,
            detail: String::from("Windows 蓝牙"),
        }
    }

    fn last_reading() -> Reading {
        k02bs_reading(&bluetooth(Some(true), Some(50)), false, None)
    }

    #[test]
    fn live_bluetooth_battery_works_with_or_without_the_usb_receiver() {
        for receiver_present in [false, true] {
            let reading = k02bs_reading(&bluetooth(Some(true), Some(50)), receiver_present, None);
            assert_eq!(reading.percent, Some(50));
            assert!(!reading.stale);
            assert!(reading.present);
            assert_eq!(reading.charging, None);
        }
    }

    #[test]
    fn disconnected_windows_properties_cannot_become_fresh_readings() {
        for connected in [Some(false), None] {
            let reading = k02bs_reading(&bluetooth(connected, Some(50)), true, None);
            assert_eq!(reading.percent, None);
            assert!(reading.present);
        }
    }

    #[test]
    fn switching_to_receiver_marks_the_last_live_reading_as_stale() {
        let reading = k02bs_reading(
            &bluetooth(Some(false), Some(99)),
            true,
            Some((last_reading(), STALE_MAX_SECS)),
        );
        assert_eq!(reading.percent, Some(50));
        assert!(reading.stale);
        assert_eq!(reading.summary(), "≈50%");
    }

    #[test]
    fn expired_bluetooth_readings_stop_showing_a_percentage() {
        let reading = k02bs_reading(
            &bluetooth(Some(false), Some(50)),
            true,
            Some((last_reading(), STALE_MAX_SECS + 1)),
        );
        assert_eq!(reading.percent, None);
        assert!(reading.present);
    }

    #[test]
    fn disconnected_headset_without_receiver_is_absent_even_with_a_cached_level() {
        let reading = k02bs_reading(
            &bluetooth(Some(false), Some(50)),
            false,
            Some((last_reading(), 1)),
        );
        assert!(!reading.present);
        assert_eq!(reading.percent, None);
    }
}
