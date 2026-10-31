//! Flydigi Apex 4: current battery levels from Space Station 4.x, the 3.x local
//! UDP service, or native HID. 3.x 的旧百分比换算只在能读到 1–100 时才作为
//! 参考显示，0 与 −1 一律视为未知。

use crate::battery::Reading;
use crate::hid::{self, HidDevice, InputReader, OutputWriter};
use crate::{instance, util};
use std::time::{Duration, Instant};

const VID: u16 = 0x04B4;
const PID: u16 = 0x2412;
const STATUS_QUERY: [u8; 12] = [5, 0xEC, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
const QUERY_LOCK: &str = "Local\\2.4G-battery-viewer-apex4";
const TIMEOUT_MS: u32 = 600;

fn unavailable(present: bool, detail: &str) -> Reading {
    Reading {
        percent: None,
        charging: None,
        present,
        stale: false,
        detail: detail.to_string(),
    }
}

fn is_apex4(model: u8) -> bool {
    matches!(model, 84 | 86 | 87 | 92 | 93 | 102 | 103 | 104)
}

fn parse_status(report: &[u8]) -> Option<Reading> {
    // Ordinary 04 FE input reports put sensor data at the same offsets. Only
    // an EC info reply identifies the model and gives byte 11 battery meaning.
    let is_info_reply = report.len() == 32 && report[0] == 4 && report[15] == 0xEC;
    if !is_info_reply || !is_apex4(report[3]) {
        return None;
    }
    let raw = report[11];
    let state = raw >> 4;
    let level = raw & 0x0F;
    if state > 2 || level > 5 || report[13] > 1 {
        return None;
    }
    // Apex 4 firmware 6.8.2.8 was observed reporting 04, while the old
    // Space Station decoder clamped it against 62..72 and produced false 0%.
    // The heartbeat byte uses a 0..5 level; zero can mean not sampled yet.
    let percent = if level == 0 { None } else { Some(level * 20) };
    let connection = if report[13] == 1 { "USB" } else { "2.4G" };
    Some(Reading {
        percent,
        charging: Some(state == 1),
        present: true,
        stale: false,
        detail: format!(
            "飞智八爪鱼 4 · DInput HID · {connection} · 电量档位 {level}/5（20% 步进）· 原始 {raw:02X}",
        ),
    })
}

pub fn read_battery() -> Reading {
    let all_paths = hid::enumerate();
    let paths: Vec<_> = all_paths
        .iter()
        .filter(|path| path.vid == VID && path.pid == PID && path.mi == Some(2))
        .collect();
    let xinput_present = all_paths
        .iter()
        .filter(|path| path.vid == 0x045E && path.pid == 0x028E)
        .filter_map(|path| HidDevice::open(&path.path))
        .any(|device| device.product.to_ascii_lowercase().contains("flydigi"));
    if paths.is_empty() && !xinput_present {
        return unavailable(false, "未找到飞智手柄的 2.4G / USB 接口");
    }
    // CLI queries and tray polling must not consume each other's status reply.
    let Some(_guard) = instance::Guard::acquire(QUERY_LOCK, 2000) else {
        return unavailable(true, "另一个实例正在查询八爪鱼 4");
    };
    if paths.is_empty() {
        // 空间站 4 卸载后它的 protobuf 管道随之消失，4.x 查询会返回 None；
        // 此时回退到 3.x 的本地 UDP 通道，而不是让整条读取链断在这里。
        if let Some(reading) = crate::flydigi_service::read_battery() {
            return reading;
        }
        return crate::flydigi_ss3::read_battery();
    }
    for path in paths {
        let Some(device) = HidDevice::open(&path.path) else {
            continue;
        };
        let caps = &device.caps;
        let is_status_channel = caps.UsagePage == 0xFFA0
            && caps.InputReportByteLength == 32
            && caps.OutputReportByteLength >= STATUS_QUERY.len() as u16;
        if !is_status_channel {
            continue;
        }
        logln!(
            "[apex4] {} · {} · in/out {}/{}",
            path.path,
            device.product,
            caps.InputReportByteLength,
            caps.OutputReportByteLength
        );
        let Some(reader) = InputReader::open(&path.path, caps.InputReportByteLength as usize)
        else {
            continue;
        };
        let Some(writer) = OutputWriter::open(&path.path, caps.OutputReportByteLength as usize)
        else {
            continue;
        };
        for _ in 0..2 {
            // EC only requests identity and battery; no mapping takeover,
            // mode switch, firmware command or persistent configuration write.
            if !writer.send(&STATUS_QUERY) {
                logln!("[apex4] status query write failed");
                continue;
            }
            let deadline = Instant::now() + Duration::from_millis(TIMEOUT_MS as u64);
            while Instant::now() < deadline {
                let remaining = deadline.saturating_duration_since(Instant::now());
                let Some(report) = reader.read(remaining.as_millis().max(1) as u32) else {
                    break;
                };
                if let Some(reading) = parse_status(&report) {
                    return reading;
                }
                if report.get(15) == Some(&0xEC) {
                    logln!("[apex4] ignored info reply {}", util::hex(&report));
                }
            }
        }
    }
    unavailable(
        true,
        "飞智接口在位，未取得八爪鱼 4 的有效电量应答（手柄可能休眠或通道被占用）",
    )
}

pub fn probe() {
    let mut interface_present = false;
    for path in hid::enumerate() {
        if path.vid == VID || path.vid == 0x045E {
            logln!(
                "[apex4] HID {:04X}:{:04X} mi={:?} {}",
                path.vid,
                path.pid,
                path.mi,
                path.path
            );
            if let Some(device) = HidDevice::open(&path.path) {
                interface_present |=
                    path.vid == VID || device.product.to_ascii_lowercase().contains("flydigi");
                logln!(
                    "[apex4] product={} usage={:04X}/{:04X} in/out/feature={}/{}/{}",
                    device.product,
                    device.caps.UsagePage,
                    device.caps.Usage,
                    device.caps.InputReportByteLength,
                    device.caps.OutputReportByteLength,
                    device.caps.FeatureReportByteLength
                );
            }
        }
    }
    let reading = read_battery();
    logln!("飞智八爪鱼 4: {} [{}]", reading.summary(), reading.detail);
    if !interface_present {
        if let Some(service) = crate::flydigi_service::read_battery() {
            logln!(
                "[apex4] service without HID: {} [{}]",
                service.summary(),
                service.detail
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(raw: u8) -> [u8; 32] {
        let mut report = [0; 32];
        report[0] = 4;
        report[3] = 84;
        report[11] = raw;
        report[15] = 0xEC;
        report
    }

    #[test]
    fn observed_apex4_level_cannot_become_false_empty_battery() {
        let reading = parse_status(&info(0x04)).unwrap();
        assert_eq!(reading.percent, Some(80));
        assert_eq!(reading.charging, Some(false));
        assert!(reading.present);
        assert!(!reading.stale);
        assert!(reading.detail.contains("4/5"));
    }

    #[test]
    fn battery_levels_and_charging_are_independent() {
        for level in 1..=5 {
            for charging in [false, true] {
                let raw = level | if charging { 0x10 } else { 0 };
                let reading = parse_status(&info(raw)).unwrap();
                assert_eq!(reading.percent, Some(level * 20));
                assert_eq!(reading.charging, Some(charging));
            }
        }
        assert_eq!(parse_status(&info(0)).unwrap().percent, None);
    }

    #[test]
    fn malformed_reports_and_other_flydigi_models_are_rejected() {
        let valid = info(4);
        for length in 0..valid.len() {
            assert!(parse_status(&valid[..length]).is_none());
        }
        for (index, value) in [
            (0, 5),
            (3, 85),
            (11, 6),
            (11, 0x62),
            (11, 0xFF),
            (13, 2),
            (15, 0xFE),
        ] {
            let mut report = valid;
            report[index] = value;
            assert!(
                parse_status(&report).is_none(),
                "accepted {index}={value:02X}"
            );
        }
    }
}
