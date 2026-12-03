//! K7 V2 Ultra+ device-info query over the 2.4 GHz receiver.

use crate::battery::Reading;
use crate::hid::{self, HidDevice, InputReader, OutputWriter};
use crate::{instance, util};
use std::time::{Duration, Instant};

pub const NAME: &str = "迈从 K7 V2 Ultra+";
const VID: u16 = 0x3837;
const RECEIVERS: [u16; 2] = [0x1018, 0x1014];
const MOUSE: u16 = 0x4028;
const RID: u8 = 0x4D;
const SIZE: usize = 64;
const TIMEOUT: Duration = Duration::from_millis(1200);

fn request() -> [u8; SIZE] {
    let mut frame = [0; SIZE];
    frame[..9].copy_from_slice(&[RID, 1, 1, 0, 0, 9, 0, 0, 8]);
    frame
}

fn supports_report(device: &HidDevice, kind: i32) -> bool {
    device.value_caps(kind).iter().any(|c| c.ReportID == RID)
        || device.button_caps(kind).iter().any(|c| c.ReportID == RID)
}

fn parse_info(frame: &[u8], receiver: u16, product: &str) -> Result<Reading, &'static str> {
    if frame.len() != SIZE || frame[..3] != [RID, 1, 1] || frame[4..8] != [0, 9, 0, 0] {
        return Err("设备信息应答头不匹配");
    }
    // The powered-off receiver returns a one-byte FF status without a data
    // checksum. It conveys no battery sample, including when the mouse is waking.
    if frame[3] == 1 && frame[8] == 0xFF {
        return Ok(Reading::unknown("接收器在位，鼠标未就绪"));
    }
    let end = 8 + usize::from(frame[3]);
    if !(22..SIZE).contains(&end) {
        return Err("设备信息载荷长度无效");
    }
    if frame[2..end].iter().fold(0, |sum, b| sum ^ b) != frame[end] {
        return Err("设备信息校验失败");
    }
    let vid = u16::from_le_bytes([frame[8], frame[9]]);
    let pid = u16::from_le_bytes([frame[10], frame[11]]);
    // Our K7-branded 1018 reports 4026, also used by A5. Keep the product-name
    // check for this variant until the firmware provides an unambiguous mouse ID.
    let branded_variant = receiver == 0x1018
        && pid == 0x4026
        && product.trim().eq_ignore_ascii_case("MCHOSE K7 V2 Ultra+");
    if vid != VID || (pid != MOUSE && !branded_variant) {
        return Ok(Reading::absent(&format!(
            "接收器报告的鼠标身份为 {vid:04X}:{pid:04X}"
        )));
    }
    let (link, charge, level) = (frame[18], frame[19], frame[20]);
    // Link code 2 was observed on the live 2.4G receiver. Other states may
    // retain a previous percentage even when the mouse no longer answers.
    if link != 2 {
        return Ok(Reading::unknown(&format!(
            "无线连接状态未确认（link={link}）"
        )));
    }
    if level > 100 {
        return Err("设备上报的电量超出 0–100%");
    }
    Ok(Reading {
        present: true,
        stale: false,
        percent: Some(level),
        charging: match charge {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        },
        detail: format!("2.4G · {vid:04X}:{pid:04X} · link={link} charge={charge}"),
    })
}

fn query(device: &HidDevice, diagnostic: bool) -> Result<Reading, &'static str> {
    let reader = InputReader::open(&device.path, SIZE).ok_or("无法打开输入集合")?;
    let deadline = Instant::now() + TIMEOUT;
    if !OutputWriter::send_with_timeout(&device.path, &request(), TIMEOUT.as_millis() as u32) {
        return Err("设备信息查询发送失败或超时");
    }
    loop {
        let remaining = deadline
            .saturating_duration_since(Instant::now())
            .as_millis() as u32;
        if remaining == 0 {
            break;
        }
        let Some(frame) = reader.read(remaining) else {
            break;
        };
        if frame.first() == Some(&RID) && frame.get(4..6) == Some(&[0, 9]) {
            if diagnostic {
                logln!("[k7] RX {}", util::hex(&frame));
            }
            return parse_info(&frame, device.pid, &device.product);
        }
    }
    Err("接收器无设备信息应答")
}

pub fn read_battery(diagnostic: bool) -> Reading {
    let mut fallback = None;
    for p in hid::enumerate()
        .into_iter()
        .filter(|p| p.vid == VID && RECEIVERS.contains(&p.pid))
    {
        fallback.get_or_insert_with(|| Reading::unknown("未找到可访问的设备信息 HID 集合"));
        let Some(device) = HidDevice::open(&p.path) else {
            continue;
        };
        let caps = &device.caps;
        if (caps.UsagePage, caps.Usage) != (0xFF01, 1) || (device.vid, device.pid) != (VID, p.pid) {
            continue;
        }
        let input = supports_report(&device, hid::HIDP_INPUT);
        let output = supports_report(&device, hid::HIDP_OUTPUT);
        if diagnostic {
            logln!("[k7] {VID:04X}:{:04X} {:?} FF01:0001 · input/output={}/{} · 4D input/output={input}/{output}", device.pid, device.product, caps.InputReportByteLength, caps.OutputReportByteLength);
        }
        if !input
            || !output
            || caps.InputReportByteLength as usize != SIZE
            || caps.OutputReportByteLength as usize != SIZE
        {
            continue;
        }
        // Tray, once and diagnostics issue identical commands without unique sequence IDs.
        let Some(_guard) = instance::Guard::acquire(r"Local\2.4G-battery-viewer-k7", 0) else {
            return Reading::unknown("另一个实例正在查询 K7");
        };
        let reading = query(&device, diagnostic).unwrap_or_else(Reading::unknown);
        if reading.percent.is_some() {
            return reading;
        }
        fallback = Some(reading);
    }
    fallback.unwrap_or_else(|| Reading::absent("2.4G 接收器未连接"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRODUCT: &str = "MCHOSE K7 V2 Ultra+";

    fn captured() -> [u8; SIZE] {
        let mut frame = [0; SIZE];
        // Captured from the local K7-branded receiver with the mouse on 2.4 GHz.
        frame[..25].copy_from_slice(&[
            0x4D, 1, 1, 16, 0, 9, 0, 0, 0x37, 0x38, 0x26, 0x40, 4, 0, 0, 0, 0, 0x10, 2, 0, 82, 0,
            8, 0xE4, 0xD9,
        ]);
        frame
    }

    fn update_checksum(frame: &mut [u8; SIZE]) {
        frame[24] = frame[2..24].iter().fold(0, |sum, b| sum ^ b);
    }

    #[test]
    fn k7_capture_requires_matching_receiver_identity() {
        let frame = captured();
        let reading = parse_info(&frame, 0x1018, PRODUCT).unwrap();
        assert_eq!((reading.percent, reading.charging), (Some(82), Some(false)));
        for (receiver, product) in [(0x1018, "MCHOSE A5 V3 Ultra+"), (0x1014, PRODUCT)] {
            assert!(!parse_info(&frame, receiver, product).unwrap().present);
        }
    }

    #[test]
    fn powered_off_receiver_does_not_publish_a_battery_level() {
        let mut frame = [0; SIZE];
        frame[..9].copy_from_slice(&[RID, 1, 1, 1, 0, 9, 0, 0, 0xFF]);
        let reading = parse_info(&frame, 0x1018, PRODUCT).unwrap();
        assert!(reading.present);
        assert_eq!((reading.percent, reading.charging), (None, None));
        assert!(reading.detail.contains("未就绪"));
    }

    #[test]
    fn validates_frames_before_publishing() {
        let mut frame = captured();
        assert!(parse_info(&frame[..21], 0x1018, PRODUCT).is_err());
        frame[20] = 101;
        assert!(parse_info(&frame, 0x1018, PRODUCT).is_err());
        update_checksum(&mut frame);
        assert!(parse_info(&frame, 0x1018, PRODUCT).is_err());
        frame[3] = 255;
        assert!(parse_info(&frame, 0x1018, PRODUCT).is_err());
    }

    #[test]
    fn battery_boundaries_and_link_state() {
        let mut frame = captured();
        frame[10..12].copy_from_slice(&MOUSE.to_le_bytes());
        for (level, charge, charging) in [(0, 1, Some(true)), (100, 7, None)] {
            frame[19] = charge;
            frame[20] = level;
            update_checksum(&mut frame);
            let reading = parse_info(&frame, 0x1014, PRODUCT).unwrap();
            assert_eq!((reading.percent, reading.charging), (Some(level), charging));
        }
        frame[18] = 0;
        update_checksum(&mut frame);
        assert!(parse_info(&frame, 0x1014, PRODUCT)
            .unwrap()
            .percent
            .is_none());
    }
}
