//! Read-only Space Station 4.x IPC. The official background service keeps
//! owning the driver; its single-client status pipe needs the UI to exit.

use crate::battery::Reading;
use crate::{util, win};
use std::ffi::c_void;
use std::io;
use std::ptr;
use std::time::{Duration, Instant};

const HEADER: &[u8] = b"FDG_PROTOCOL\n";
const GET_DEVICES: u64 = 4097;
const DEVICE_CHANGED: u64 = 4098;
const MAX_MESSAGE: usize = 1024 * 1024;

#[derive(Clone, Copy)]
enum Value<'a> {
    Number(u64),
    Bytes(&'a [u8]),
    Fixed,
}

fn varint(bytes: &[u8], cursor: &mut usize) -> Option<u64> {
    let mut value = 0;
    for shift in (0..70).step_by(7) {
        let byte = *bytes.get(*cursor)?;
        *cursor += 1;
        if shift == 63 && byte > 1 {
            return None;
        }
        value |= u64::from(byte & 0x7F) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

fn fields(bytes: &[u8]) -> Option<Vec<(u32, Value<'_>)>> {
    let mut cursor = 0;
    let mut result = Vec::new();
    while cursor < bytes.len() {
        let tag = varint(bytes, &mut cursor)?;
        let number = u32::try_from(tag >> 3).ok()?;
        if number == 0 || number > 0x1FFF_FFFF {
            return None;
        }
        let value = match tag & 7 {
            0 => Value::Number(varint(bytes, &mut cursor)?),
            2 => {
                let length = usize::try_from(varint(bytes, &mut cursor)?).ok()?;
                let end = cursor.checked_add(length)?;
                let value = Value::Bytes(bytes.get(cursor..end)?);
                cursor = end;
                value
            }
            1 | 5 => {
                let size = if tag & 7 == 1 { 8 } else { 4 };
                let end = cursor.checked_add(size)?;
                bytes.get(cursor..end)?;
                cursor = end;
                Value::Fixed
            }
            _ => return None,
        };
        result.push((number, value));
    }
    Some(result)
}

fn device_reading(bytes: &[u8]) -> Option<Reading> {
    let mut code = None;
    let mut connected = false;
    let mut level = None;
    for (number, value) in fields(bytes)? {
        match (number, value) {
            (4, Value::Bytes(value)) => code = Some(value),
            (8, Value::Number(value)) => connected = value == 1,
            (9, Value::Number(value)) => level = u8::try_from(value).ok(),
            _ => {}
        }
    }
    if code == Some(b"k2".as_slice()) {
        logln!("[apex4] service k2 connected={connected} battery_level={level:?}");
    }
    if code != Some(b"k2".as_slice()) || !connected {
        return None;
    }
    // 4.x exposes a level, not a percentage. Its enum value 6 means charging
    // and carries no remaining-capacity figure; do not turn that into 100%.
    let (percent, charging, detail) = match level {
        Some(value @ 1..=5) => (
            Some(value * 20),
            Some(false),
            format!("电量档位 {value}/5（约 {}%，20% 步进）", value * 20),
        ),
        Some(6) => (
            None,
            Some(true),
            String::from("充电中，服务未提供剩余电量档位"),
        ),
        Some(0) | None => (None, None, String::from("电量档位尚未就绪")),
        Some(value) => (None, None, format!("服务返回无法识别的电量档位 {value}")),
    };
    Some(Reading {
        percent,
        charging,
        present: true,
        stale: false,
        detail: format!("飞智空间站 4.x 本地服务 · 八爪鱼 4（k2）· {detail}"),
    })
}

fn response_reading(bytes: &[u8]) -> Option<Reading> {
    let response = fields(bytes)?;
    let success = response
        .iter()
        .any(|(number, value)| matches!((number, value), (2, Value::Number(1))));
    if !success {
        return None;
    }
    let command = response
        .iter()
        .find_map(|(number, value)| match (number, value) {
            (1, Value::Number(value)) => Some(*value),
            _ => None,
        })?;
    let container_field = match command {
        GET_DEVICES => 5,
        DEVICE_CHANGED => 6,
        _ => return None,
    };
    logln!(
        "[apex4] service response command={command} bytes={}",
        bytes.len()
    );
    for (number, value) in response {
        if number != container_field {
            continue;
        }
        if let Value::Bytes(container) = value {
            for (number, value) in fields(container)? {
                if let (1, Value::Bytes(device)) = (number, value) {
                    if let Some(reading) = device_reading(device) {
                        return Some(reading);
                    }
                }
            }
            // A completed device list is authoritative even when a receiver
            // still exposes its virtual Xbox HID after the controller sleeps.
            if command == GET_DEVICES {
                return Some(Reading {
                    percent: None,
                    charging: None,
                    present: false,
                    stale: false,
                    detail: String::from("飞智空间站 4.x 未检测到在线的八爪鱼 4"),
                });
            }
        }
    }
    None
}

struct Pipe(win::Handle);

impl Drop for Pipe {
    fn drop(&mut self) {
        unsafe {
            win::CloseHandle(self.0);
        }
    }
}

impl Pipe {
    fn transfer(&self, bytes: &mut [u8], write: bool, deadline: Instant) -> io::Result<usize> {
        let event = unsafe { win::CreateEventW(ptr::null(), 1, 0, ptr::null()) };
        if win::bad_handle(event) {
            return Err(io::Error::last_os_error());
        }
        let _event = Pipe(event);
        let mut ov: win::Overlapped = unsafe { std::mem::zeroed() };
        ov.hEvent = event;
        let mut count = 0;
        let ok = unsafe {
            if write {
                win::WriteFile(
                    self.0,
                    bytes.as_ptr().cast::<c_void>(),
                    bytes.len() as u32,
                    &mut count,
                    &mut ov,
                )
            } else {
                win::ReadFile(
                    self.0,
                    bytes.as_mut_ptr().cast::<c_void>(),
                    bytes.len() as u32,
                    &mut count,
                    &mut ov,
                )
            }
        };
        if ok == 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(win::ERROR_IO_PENDING as i32) {
                return Err(error);
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            let wait = unsafe {
                win::WaitForSingleObject(event, remaining.as_millis().min(u32::MAX as u128) as u32)
            };
            if wait != win::WAIT_OBJECT_0 {
                // Cancellation must complete before these stack buffers and
                // OVERLAPPED go away, even when the service stops mid-query.
                unsafe {
                    win::CancelIoEx(self.0, &mut ov);
                    win::GetOverlappedResult(self.0, &mut ov, &mut count, 1);
                }
                return Err(io::Error::new(io::ErrorKind::TimedOut, "飞智服务响应超时"));
            }
        }
        if unsafe { win::GetOverlappedResult(self.0, &mut ov, &mut count, 0) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(count as usize)
    }

    fn transfer_all(&self, bytes: &mut [u8], write: bool, deadline: Instant) -> io::Result<()> {
        let mut offset = 0;
        while offset < bytes.len() {
            if Instant::now() >= deadline {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "飞智服务响应超时"));
            }
            let count = self.transfer(&mut bytes[offset..], write, deadline)?;
            if count == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "飞智服务断开连接",
                ));
            }
            offset += count;
        }
        Ok(())
    }

    fn read_message(&self, deadline: Instant) -> io::Result<Vec<u8>> {
        let mut prefix = vec![0; HEADER.len() + 4];
        self.transfer_all(&mut prefix, false, deadline)?;
        if &prefix[..HEADER.len()] != HEADER {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "飞智服务协议头无效",
            ));
        }
        let length = u32::from_le_bytes(prefix[HEADER.len()..].try_into().unwrap()) as usize;
        if length > MAX_MESSAGE {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "飞智服务消息长度超限",
            ));
        }
        let mut bytes = vec![0; length];
        self.transfer_all(&mut bytes, false, deadline)?;
        Ok(bytes)
    }
}

pub fn read_battery() -> Option<Reading> {
    let name = util::to_wide(r"\\.\pipe\fcs.sock");
    let handle = unsafe {
        win::CreateFileW(
            name.as_ptr(),
            win::GENERIC_READ | win::GENERIC_WRITE,
            0,
            ptr::null(),
            win::OPEN_EXISTING,
            win::FILE_FLAG_OVERLAPPED,
            ptr::null_mut(),
        )
    };
    if win::bad_handle(handle) {
        let error = io::Error::last_os_error();
        logln!("[apex4] fcs.sock open failed: {error}");
        if error.raw_os_error() == Some(2) {
            return None;
        }
        let detail = if error.raw_os_error() == Some(231) {
            String::from("空间站 4.x 电量接口被界面占用；请完全退出空间站主程序并保留后台服务")
        } else {
            format!("空间站 4.x 电量接口连接失败：{error}")
        };
        return Some(Reading {
            percent: None,
            charging: None,
            present: true,
            stale: false,
            detail,
        });
    }
    let pipe = Pipe(handle);
    let deadline = Instant::now() + Duration::from_millis(1500);
    // IpcCommand: GetConnectedDevices (4097), Controller category, empty args.
    // This is a status query; no Init, AcquireController or setting commands.
    let mut request = HEADER.to_vec();
    request.extend_from_slice(&7u32.to_le_bytes());
    request.extend_from_slice(&[0x08, 0x81, 0x20, 0x10, 1, 0x1A, 0]);
    let result = (|| -> io::Result<Reading> {
        pipe.transfer_all(&mut request, true, deadline)?;
        while Instant::now() < deadline {
            let message = pipe.read_message(deadline)?;
            if let Some(reading) = response_reading(&message) {
                return Ok(reading);
            }
        }
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "服务未返回已连接的八爪鱼 4 电量",
        ))
    })();
    Some(result.unwrap_or_else(|error| Reading {
        percent: None,
        charging: None,
        present: true,
        stale: false,
        detail: format!("飞智空间站 4.x 状态读取失败：{error}"),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_varint(mut value: u64) -> Vec<u8> {
        let mut result = Vec::new();
        while value > 0x7F {
            result.push((value as u8 & 0x7F) | 0x80);
            value >>= 7;
        }
        result.push(value as u8);
        result
    }

    fn bytes_field(number: u8, value: &[u8]) -> Vec<u8> {
        let mut result = vec![number << 3 | 2];
        result.extend(encode_varint(value.len() as u64));
        result.extend_from_slice(value);
        result
    }

    fn device(code: &str, connected: bool, level: Option<u8>) -> Vec<u8> {
        let mut value = bytes_field(4, code.as_bytes());
        value.extend_from_slice(&[8 << 3, u8::from(connected)]);
        if let Some(level) = level {
            value.extend_from_slice(&[9 << 3, level]);
        }
        value
    }

    fn response(command: u64, devices: &[Vec<u8>]) -> Vec<u8> {
        let mut value = vec![8];
        value.extend(encode_varint(command));
        value.extend_from_slice(&[16, 1]);
        let container: Vec<u8> = devices
            .iter()
            .flat_map(|device| bytes_field(1, device))
            .collect();
        let field = if command == DEVICE_CHANGED { 6 } else { 5 };
        value.extend(bytes_field(field, &container));
        value
    }

    #[test]
    fn list_and_change_events_report_apex4_levels() {
        for command in [GET_DEVICES, DEVICE_CHANGED] {
            let payload = response(command, &[device("k2", true, Some(4))]);
            let reading = response_reading(&payload).unwrap();
            assert_eq!(reading.percent, Some(80));
            assert_eq!(reading.charging, Some(false));
            assert!(!reading.stale);
        }
    }

    #[test]
    fn charging_and_uninitialised_levels_are_not_fabricated_percentages() {
        let charging = device_reading(&device("k2", true, Some(6))).unwrap();
        assert_eq!(charging.percent, None);
        assert_eq!(charging.charging, Some(true));
        assert_eq!(charging.summary(), "充电中");
        for level in [None, Some(0)] {
            assert_eq!(
                device_reading(&device("k2", true, level)).unwrap().percent,
                None
            );
        }
        let unknown = device_reading(&device("k2", true, Some(7))).unwrap();
        assert!(unknown.present);
        assert_eq!(unknown.percent, None);
    }

    #[test]
    fn offline_and_other_models_cannot_mask_the_connected_apex4() {
        let payload = response(
            GET_DEVICES,
            &[
                device("k5", true, Some(5)),
                device("k2", false, Some(5)),
                device("k2", true, Some(3)),
            ],
        );
        assert_eq!(response_reading(&payload).unwrap().percent, Some(60));
        assert!(response_reading(&response(1, &[device("k2", true, Some(5))])).is_none());
    }

    #[test]
    fn completed_lists_distinguish_an_offline_controller_from_a_timeout() {
        for devices in [
            vec![],
            vec![device("k2", false, Some(4))],
            vec![device("k5", true, Some(5))],
        ] {
            let reading = response_reading(&response(GET_DEVICES, &devices)).unwrap();
            assert!(!reading.present);
            assert_eq!(reading.percent, None);
            assert_eq!(reading.summary(), "未连接");
            assert!(response_reading(&response(DEVICE_CHANGED, &devices)).is_none());
        }
    }

    #[test]
    fn failed_responses_do_not_publish_battery_data() {
        let mut payload = response(GET_DEVICES, &[device("k2", true, Some(4))]);
        payload[4] = 0;
        assert!(response_reading(&payload).is_none());
    }

    #[test]
    fn protobuf_rejects_overflow_lengths_and_truncated_wire_values() {
        for invalid in [
            vec![0],
            vec![8, 0x80],
            vec![10, 8, 1],
            vec![9, 1],
            vec![13, 1],
            vec![11],
            vec![8, 255, 255, 255, 255, 255, 255, 255, 255, 255, 2],
            vec![10, 255, 255, 255, 255, 255, 255, 255, 255, 255, 1],
        ] {
            assert!(fields(&invalid).is_none());
        }
        let mut cursor = 0;
        assert_eq!(
            varint(&encode_varint(u64::MAX), &mut cursor),
            Some(u64::MAX)
        );
        let payload = response(GET_DEVICES, &[device("k2", true, Some(4))]);
        for length in 0..payload.len() {
            assert!(response_reading(&payload[..length]).is_none());
        }
    }
}
