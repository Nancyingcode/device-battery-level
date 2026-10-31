//! Read-only Space Station 3.x IPC.
//!
//! 3.x 没有 4.x 那种 protobuf 管道：后台 `FDGMonitorService` 走本地 UDP。
//! 帧格式取自官方 `LibCommon.DataTransCommandBuilder`（反射得到，不是猜测）：
//! key（大端 u16）+ 正文字节数（大端 u16）+ UTF-8 JSON。服务端在 7778 收，
//! 而它的发送端固定指向 127.0.0.1:7777，所以读取方必须先占用 7777；空间站
//! 界面会绑同一个端口，这与 4.x「界面占用 fcs.sock」是同构的单客户端限制。
//!
//! 这条通路只读取官方后台自己算出的 `BatteryPercent`，不抢驱动、不发设备命令。

use crate::battery::Reading;
use crate::win;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Once;
use std::time::{Duration, Instant};

/// 服务端接收端口：`SocketClient("127.0.0.1", 7777, 7778)` 的第三个参数。
const SERVICE_PORT: u16 = 7778;
/// 客户端接收端口：服务的发送端固定连到这里，读取方必须自己绑定它。
const CLIENT_PORT: u16 = 7777;
/// `BuildMsgCmd`，客户端主动请求。
const KEY_REQUEST: u16 = 1;
/// `BuildEventMsgCmd`，服务端事件推送，设备信息在这里。
const KEY_EVENT: u16 = 3;
const WSAEADDRINUSE: i32 = 10048;
const WSAETIMEDOUT: i32 = 10060;
const RECV_TIMEOUT_MS: u32 = 400;
const TOTAL_WAIT_MS: u64 = 2000;
const SERVICE_KEY: &str = "SYSTEM\\CurrentControlSet\\Services\\FDGMonitorService";

fn wsa_ready() -> bool {
    static ONCE: Once = Once::new();
    static READY: AtomicBool = AtomicBool::new(false);
    ONCE.call_once(|| {
        let mut data: win::WsaData = unsafe { std::mem::zeroed() };
        READY.store(
            unsafe { win::WSAStartup(0x0202, &mut data) } == 0,
            Ordering::SeqCst,
        );
    });
    READY.load(Ordering::SeqCst)
}

/// Closes the UDP socket on every return path, including early failures.
struct Socket(usize);

impl Drop for Socket {
    fn drop(&mut self) {
        unsafe {
            win::closesocket(self.0);
        }
    }
}

fn loopback(port: u16) -> win::SockaddrIn {
    win::SockaddrIn {
        sin_family: win::AF_INET as i16,
        sin_port: port.to_be(),
        // 127.0.0.1，写成网络字节序的内存布局。
        sin_addr: u32::from_ne_bytes([127, 0, 0, 1]),
        sin_zero: [0; 8],
    }
}

/// True when the 3.x background service is registered on this machine; the
/// registry is read only, nothing is written or started.
fn installed() -> bool {
    match win::open_key(win::hkey_local_machine(), SERVICE_KEY) {
        Some(key) => {
            win::close_key(key);
            true
        }
        None => false,
    }
}

fn build_frame(key: u16, body: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(body.len() + 4);
    frame.extend_from_slice(&key.to_be_bytes());
    frame.extend_from_slice(&(body.len() as u16).to_be_bytes());
    frame.extend_from_slice(body);
    frame
}

/// Splits one datagram into its key and JSON body using the declared length;
/// a truncated datagram still yields the bytes that did arrive.
fn parse_frame(bytes: &[u8]) -> Option<(u16, &str)> {
    if bytes.len() < 4 {
        return None;
    }
    let key = u16::from_be_bytes([bytes[0], bytes[1]]);
    let declared = u16::from_be_bytes([bytes[2], bytes[3]]) as usize;
    let length = declared.min(bytes.len() - 4);
    Some((key, std::str::from_utf8(&bytes[4..4 + length]).ok()?))
}

fn skip_string(bytes: &[u8], quote: usize) -> Option<usize> {
    let mut index = quote + 1;
    while index < bytes.len() {
        match bytes[index] {
            b'\\' => index += 2,
            b'"' => return Some(index),
            _ => index += 1,
        }
    }
    None
}

fn skip_value(bytes: &[u8], start: usize, end: usize) -> Option<usize> {
    match *bytes.get(start)? {
        b'"' => Some(skip_string(bytes, start)? + 1),
        b'{' | b'[' => {
            let mut depth = 0usize;
            let mut index = start;
            while index < end {
                match bytes[index] {
                    b'"' => {
                        index = skip_string(bytes, index)? + 1;
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(index + 1);
                        }
                    }
                    _ => {}
                }
                index += 1;
            }
            None
        }
        _ => {
            let mut index = start;
            while index < end
                && bytes[index] != b','
                && bytes[index] != b'}'
                && bytes[index] != b']'
            {
                index += 1;
            }
            if index == start {
                None
            } else {
                Some(index)
            }
        }
    }
}

/// Splits the members of one JSON object into raw value slices. 嵌套对象整体
/// 保留为一个值，所以同名但不同层的字段不会互相串味（`ExtChipInfo` 就有
/// 自己的版本字段）。
fn split_object(text: &str) -> Option<Vec<(&str, &str)>> {
    let bytes = text.as_bytes();
    if bytes.len() < 2 || bytes[0] != b'{' || bytes[bytes.len() - 1] != b'}' {
        return None;
    }
    let end = bytes.len() - 1;
    let mut index = 1;
    let mut members = Vec::new();
    loop {
        while index < end && (bytes[index] == b',' || (bytes[index] as char).is_ascii_whitespace())
        {
            index += 1;
        }
        if index >= end {
            break;
        }
        if bytes[index] != b'"' {
            return None;
        }
        let key_start = index + 1;
        index = skip_string(bytes, index)?;
        let key = &text[key_start..index];
        index += 1;
        while index < end && bytes[index] != b':' {
            index += 1;
        }
        if index >= end {
            return None;
        }
        index += 1;
        while index < end && (bytes[index] as char).is_ascii_whitespace() {
            index += 1;
        }
        let value_start = index;
        index = skip_value(bytes, index, end)?;
        members.push((key, &text[value_start..index]));
    }
    Some(members)
}

/// 返回字符串字段去掉外层引号后的原始切片，转义序列留给调用方还原。
fn field_raw_string<'a>(fields: &[(&str, &'a str)], name: &str) -> Option<&'a str> {
    let trimmed = fields.iter().find(|(key, _)| *key == name)?.1.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        Some(&trimmed[1..trimmed.len() - 1])
    } else {
        None
    }
}

fn field_str<'a>(fields: &[(&str, &'a str)], name: &str) -> Option<&'a str> {
    field_raw_string(fields, name)
}

fn field_int(fields: &[(&str, &str)], name: &str) -> Option<i64> {
    fields
        .iter()
        .find(|(key, _)| *key == name)
        .and_then(|(_, value)| value.trim().parse().ok())
}

/// JSON 里 `IsConnect` 实测是布尔值，不能按整数解析；两种写法都要认，
/// 缺字段或类型异常返回 None，由调用方决定显示什么，而不是猜成在线。
fn field_bool(fields: &[(&str, &str)], name: &str) -> Option<bool> {
    let raw = fields.iter().find(|(key, _)| *key == name)?.1.trim();
    match raw {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

/// 还原 JSON 字符串里的转义序列（例如引号和反斜杠），才能继续按 JSON 解析。
fn unescape(raw: &str) -> Option<String> {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next()? {
            '"' => out.push('"'),
            '\\' => out.push('\\'),
            '/' => out.push('/'),
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            'b' | 'f' => {}
            'u' => {
                let hex: String = chars.by_ref().take(4).collect();
                out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
            }
            _ => return None,
        }
    }
    Some(out)
}

fn is_apex4(fields: &[(&str, &str)]) -> bool {
    let by_code = field_str(fields, "GameHadleName") == Some("k2")
        || field_str(fields, "FirmwareName") == Some("k2");
    let by_name = field_str(fields, "ProductName") == Some("Controller (Flydigi APEX 4)");
    by_code || by_name
}

fn unknown(detail: &str) -> Reading {
    Reading {
        percent: None,
        charging: None,
        present: true,
        stale: false,
        detail: detail.to_string(),
    }
}

fn disconnected(detail: &str) -> Reading {
    Reading {
        percent: None,
        charging: None,
        present: false,
        stale: false,
        detail: detail.to_string(),
    }
}

fn device_reading(fields: &[(&str, &str)]) -> Reading {
    let level = field_int(fields, "BatteryPercent").unwrap_or(-1);
    let firmware = field_str(fields, "FirmwareVersion").unwrap_or("?");
    let mode = field_str(fields, "ConnectMode").unwrap_or("?");
    // 3.x 用 clamp(raw, 98, 114) 把原始字节换算成百分比，就是被废弃的
    // 0x62…0x72 旧范围：k2 上报 00 或 1–5 档位时它都会得到 0。所以这里的
    // 0 与 -1 只能表示「后台没有有效电量」，不能显示成 0%。
    let percent = if (1..=100).contains(&level) {
        Some(level as u8)
    } else {
        None
    };
    let detail = match percent {
        Some(_) => format!(
            "飞智空间站 3 本地服务 · 八爪鱼 4（k2）· 固件 {firmware} · {mode} · 后台换算 {level}%（3.x 旧换算，仅供参考）"
        ),
        None => format!(
            "飞智空间站 3 本地服务 · 八爪鱼 4（k2）· 固件 {firmware} · {mode} · 后台未取得有效电量（BatteryPercent={level}；3.x 用 98–114 旧换算，对设备上报 0 必然为 0）"
        ),
    };
    Reading {
        percent,
        // 3.x 的设备信息只有百分比，没有充电状态字段。
        charging: None,
        present: true,
        stale: false,
        detail,
    }
}

/// 解析一条事件正文。服务端有两条回推路径：`NotifyGamepadInfoUpdate` 直接发
/// 设备字典 `{"24": {...}}`，`SendEventMsg` 则把同一份字典再序列化进 `ActionData`。
fn event_reading(body: &str) -> Option<Reading> {
    let entries = split_object(body)?;
    if let Some(raw) = field_raw_string(&entries, "ActionData") {
        let inner = match unescape(raw) {
            Some(text) => text,
            None => return Some(unknown("空间站 3 事件里的转义内容无法还原")),
        };
        return match device_dictionary(&inner) {
            Some(reading) => Some(reading),
            None => Some(unknown("空间站 3 事件里的设备信息不是预期结构")),
        };
    }
    device_dictionary(body)
}

/// Reads one `{id: device}` dictionary; `None` means the text is not one.
fn device_dictionary(text: &str) -> Option<Reading> {
    let entries = split_object(text)?;
    for (_, value) in entries {
        let Some(fields) = split_object(value) else {
            continue;
        };
        if !is_apex4(&fields) {
            continue;
        }
        // 实测 `IsConnect` 是布尔值：只有明确 true 才算在线，明确 false 才算
        // 未连接，缺字段时不臆测（不能用「不等于 0 即在线」那种写法）。
        return Some(match field_bool(&fields, "IsConnect") {
            Some(true) => device_reading(&fields),
            Some(false) => disconnected("空间站 3 后台报告八爪鱼 4 未连接"),
            None => unknown("空间站 3 事件缺少 IsConnect 字段，无法判断在线状态"),
        });
    }
    // 设备字典完整但没有任何 k2 条目，说明手柄此刻不在线。
    Some(disconnected("空间站 3 后台的设备列表中暂时没有八爪鱼 4"))
}

pub fn read_battery() -> Reading {
    if !installed() {
        return disconnected("未检测到空间站 3 后台服务（FDGMonitorService）");
    }
    if !wsa_ready() {
        return unknown("空间站 3 本地通道初始化失败（WSAStartup）");
    }
    let handle = unsafe { win::socket(win::AF_INET, win::SOCK_DGRAM, 0) };
    if handle == win::INVALID_SOCKET {
        return unknown(&format!(
            "空间站 3 本地套接字创建失败：WSA {}",
            unsafe { win::WSAGetLastError() }
        ));
    }
    let socket = Socket(handle);
    let addr_len = std::mem::size_of::<win::SockaddrIn>() as i32;
    let local = loopback(CLIENT_PORT);
    if unsafe { win::bind(socket.0, &local, addr_len) } != 0 {
        let error = unsafe { win::WSAGetLastError() };
        // 界面占着 7777 时报 10048，与 4.x 的 231 属同一类单客户端冲突。
        return if error == WSAEADDRINUSE {
            unknown(&format!(
                "空间站 3 的本地通道 127.0.0.1:{CLIENT_PORT} 被占用（通常是空间站主程序在运行）；请完全退出界面并保留后台服务"
            ))
        } else {
            unknown(&format!("空间站 3 本地通道绑定失败：WSA {error}"))
        };
    }
    let timeout: u32 = RECV_TIMEOUT_MS;
    unsafe {
        win::setsockopt(
            socket.0,
            win::SOL_SOCKET,
            win::SO_RCVTIMEO,
            &timeout as *const u32 as *const u8,
            std::mem::size_of::<u32>() as i32,
        );
    }

    // ActionNew=1（GamepadConnect）对应 FDGTransData 里「客户端主动获取手柄信息」
    // 的分支；服务端随后用 key=3 的事件帧回推设备字典。
    let request = build_frame(
        KEY_REQUEST,
        br#"{"Action":"","ActionData":"","ActionNew":1}"#,
    );
    let remote = loopback(SERVICE_PORT);
    let sent = unsafe {
        win::sendto(
            socket.0,
            request.as_ptr(),
            request.len() as i32,
            0,
            &remote,
            addr_len,
        )
    };
    if sent <= 0 {
        return unknown(&format!(
            "空间站 3 本地通道已占用 {CLIENT_PORT}，但请求发送失败：WSA {}",
            unsafe { win::WSAGetLastError() }
        ));
    }

    let deadline = Instant::now() + Duration::from_millis(TOTAL_WAIT_MS);
    let mut buffer = vec![0u8; 65_535];
    let mut last_error = 0i32;
    while Instant::now() < deadline {
        let mut from: win::SockaddrIn = unsafe { std::mem::zeroed() };
        let mut from_len = addr_len;
        let count = unsafe {
            win::recvfrom(
                socket.0,
                buffer.as_mut_ptr(),
                buffer.len() as i32,
                0,
                &mut from,
                &mut from_len,
            )
        };
        if count <= 0 {
            last_error = unsafe { win::WSAGetLastError() };
            continue;
        }
        let Some((key, body)) = parse_frame(&buffer[..count as usize]) else {
            continue;
        };
        if key != KEY_EVENT {
            continue;
        }
        if let Some(reading) = event_reading(body) {
            return reading;
        }
    }
    // WSAETIMEDOUT 表示一条回包都没收到，不能写成「已应答」：本机实测曾出现
    // 服务在管理器里显示 Running、日志却已停止写入的残留进程状态（仍占着端口）。
    let detail = if last_error == WSAETIMEDOUT {
        format!(
            "空间站 3 本地通道 {CLIENT_PORT} 已占用，但 {TOTAL_WAIT_MS} ms 内没有收到任何回包（WSA {last_error}）；后台服务可能已停止工作，需要重启 FDGMonitorService"
        )
    } else {
        format!(
            "空间站 3 后台有回包，但 {TOTAL_WAIT_MS} ms 内没有收到设备信息事件（WSA {last_error}）"
        )
    };
    unknown(&detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_use_big_endian_key_and_declared_length() {
        let body = "{\"24\":{}}";
        let bytes = build_frame(KEY_EVENT, body.as_bytes());
        assert_eq!(bytes[0], 0x00);
        assert_eq!(bytes[1], 0x03);
        assert_eq!(
            u16::from_be_bytes([bytes[2], bytes[3]]) as usize,
            body.len()
        );
        let (key, parsed) = parse_frame(&bytes).unwrap();
        assert_eq!(key, KEY_EVENT);
        assert_eq!(parsed, body);
        // 截断的报文也只用「实际到达的字节」，不越界读长度字段。
        let (_, truncated) = parse_frame(&bytes[..bytes.len() - 2]).unwrap();
        assert_eq!(truncated.len(), body.len() - 2);
        assert!(parse_frame(&bytes[..3]).is_none());
    }

    #[test]
    fn zero_level_is_unknown_and_never_a_flat_battery() {
        let body = "{\"24\":{\"FirmwareVersion\":\"6.8.3.7\",\"BatteryPercent\":0,\"GameHadleName\":\"k2\",\"ConnectMode\":\"XInput\",\"IsConnect\":true}}";
        let reading = event_reading(body).unwrap();
        assert!(reading.present);
        assert_eq!(reading.percent, None);
        assert_eq!(reading.charging, None);
        assert!(reading.detail.contains("BatteryPercent=0"));

        let not_ready =
            "{\"24\":{\"BatteryPercent\":-1,\"GameHadleName\":\"k2\",\"IsConnect\":true}}";
        let reading = event_reading(not_ready).unwrap();
        assert_eq!(reading.percent, None);
        assert!(reading.detail.contains("BatteryPercent=-1"));
    }

    #[test]
    fn a_reported_percentage_is_kept_but_flagged_as_the_old_conversion() {
        let body = "{\"24\":{\"GameHadleName\":\"k2\",\"BatteryPercent\":60,\"IsConnect\":true}}";
        let reading = event_reading(body).unwrap();
        assert_eq!(reading.percent, Some(60));
        assert!(reading.detail.contains("旧换算"));
    }

    #[test]
    fn other_devices_and_disconnected_entries_are_not_present() {
        let other = "{\"25\":{\"GameHadleName\":\"k1\",\"BatteryPercent\":80,\"IsConnect\":true}}";
        assert!(!event_reading(other).unwrap().present);
        let offline =
            "{\"24\":{\"GameHadleName\":\"k2\",\"BatteryPercent\":0,\"IsConnect\":false}}";
        assert!(!event_reading(offline).unwrap().present);
        assert!(event_reading("not json").is_none());
    }

    #[test]
    fn nested_fields_do_not_leak_into_the_device_level() {
        let body = "{\"24\":{\"GameHadleName\":\"k2\",\"ExtChipInfo\":{\"LcdVersion\":\"0.2.0.3\",\"BatteryPercent\":99},\"BatteryPercent\":0,\"IsConnect\":true}}";
        let reading = event_reading(body).unwrap();
        assert_eq!(reading.percent, None);
    }

    #[test]
    fn action_data_wrapper_is_unwrapped_before_parsing() {
        let inner = r#"{"24":{"GameHadleName":"k2","BatteryPercent":40,"IsConnect":true}}"#;
        let escaped: String = inner
            .chars()
            .flat_map(|c| if c == '"' { vec!['\\', '"'] } else { vec![c] })
            .collect();
        let body = format!(r#"{{"Action":"Undefined","ActionData":"{escaped}","ActionNew":0}}"#);
        let reading = event_reading(&body).unwrap();
        assert_eq!(reading.percent, Some(40));
        assert!(reading.present);
    }

    #[test]
    #[cfg(target_pointer_width = "64")]
    fn wsadata_matches_the_windows_sdk_abi() {
        assert_eq!(std::mem::size_of::<win::WsaData>(), 408);
        assert_eq!(std::mem::size_of::<win::SockaddrIn>(), 16);
    }
}
