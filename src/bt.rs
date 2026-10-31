//! Bluetooth-side battery evidence for the XIBERIA K02BS.
//!
//! Windows exposes the headset's Bluetooth battery on its Hands-Free AG devnode.
//! Read it through SetupAPI: registry access to its backing store may be denied
//! even when the device property API succeeds as a normal user.
//!
//! `bt-probe` mode prints everything that was inspected, so the same code doubles
//! as the evidence run. Nothing here writes to the device, pairs, or unpairs.

use crate::util;
use crate::win;
use std::mem::size_of;
use std::ptr;

const BTHPORT_DEVICES: &str = "SYSTEM\\CurrentControlSet\\Services\\BTHPORT\\Parameters\\Devices";

const ENUM_FAMILIES: [&str; 3] = [
    "SYSTEM\\CurrentControlSet\\Enum\\BTHENUM",
    "SYSTEM\\CurrentControlSet\\Enum\\BTHLE",
    "SYSTEM\\CurrentControlSet\\Enum\\BTHHFENUM",
];

/// Verified against K02BS's Windows Bluetooth card and its Hands-Free AG node.
/// Only this property may become a percentage; unrelated small values are not
/// evidence of battery level.
const BT_PROPERTY_SET: &str = "{104ea319-6ee2-4701-bd47-8ddbf425bbe5}";
const BT_BATTERY_PID: u32 = 2;
const BT_BATTERY_KEY: win::Devpropkey = win::Devpropkey {
    fmtid: win::Guid {
        data1: 0x104EA319,
        data2: 0x6EE2,
        data3: 0x4701,
        data4: [0xBD, 0x47, 0x8D, 0xDB, 0xF4, 0x25, 0xBB, 0xE5],
    },
    pid: BT_BATTERY_PID,
};
const DEVPROP_TYPE_BYTE: u32 = 3;
const ENUM_PREFIX: &str = "SYSTEM\\CurrentControlSet\\Enum\\";

const HEADSET_MATCH: &str = "K02BS";
const MAX_DUMP_DEPTH: u32 = 4;
const FILETIME_TICKS_PER_SEC: u64 = 10_000_000;
const FILETIME_EPOCH_SECS: u64 = 11_644_473_600;

#[derive(Clone, Debug)]
pub struct PairedDevice {
    pub address: String,
    pub name: String,
    pub cod: Option<u32>,
    pub last_connected: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct BtReading {
    pub paired: bool,
    pub connected: Option<bool>,
    pub percent: Option<u8>,
    pub detail: String,
}

#[derive(Clone, Debug)]
pub struct PropertyEntry {
    pub fmtid: String,
    pub pid: String,
    pub kind: u32,
    pub data: Vec<u8>,
}

impl PropertyEntry {
    pub fn pid_number(&self) -> Option<u32> {
        u32::from_str_radix(&self.pid, 16).ok()
    }

    pub fn is_battery_key(&self) -> bool {
        self.fmtid.eq_ignore_ascii_case(BT_PROPERTY_SET)
            && self.pid_number() == Some(BT_BATTERY_PID)
    }
}

fn utf16_le(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .copied()
        .map(u16::from_le_bytes)
        .collect();
    String::from_utf16_lossy(&units)
        .trim_end_matches('\u{0}')
        .trim()
        .to_string()
}

/// Registry strings arrive in two shapes: proper UTF-16LE (`REG_SZ`, and most
/// pairing `Name` values) and plain single-byte text. The K02BS entry stores
/// `4B 30 32 42 53 00` - that is ASCII `K02BS`, not UTF-16; decoding it as
/// UTF-16 yielded `か䈲S`, so the name match failed and the paired headset
/// looked unpaired. Detect the shape instead of assuming one.
fn decode_text(bytes: &[u8]) -> String {
    if bytes.len() >= 4 && bytes.len().is_multiple_of(2) {
        let pairs = bytes.len() / 2;
        let zeros = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .filter(|pair| pair[1] == 0)
            .count();
        if zeros * 2 >= pairs {
            return utf16_le(bytes);
        }
    }
    let text: String = bytes
        .iter()
        .take_while(|byte| **byte != 0)
        .map(|byte| if byte.is_ascii() { *byte as char } else { '?' })
        .collect();
    text.trim().to_string()
}

fn dword(bytes: &[u8]) -> Option<u32> {
    if bytes.len() < 4 {
        return None;
    }
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn qword(bytes: &[u8]) -> Option<u64> {
    if bytes.len() < 8 {
        return None;
    }
    let mut raw = [0u8; 8];
    raw.copy_from_slice(&bytes[..8]);
    Some(u64::from_le_bytes(raw))
}

fn filetime_to_unix(ticks: u64) -> Option<u64> {
    (ticks / FILETIME_TICKS_PER_SEC).checked_sub(FILETIME_EPOCH_SECS)
}

fn utc_stamp(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let rest = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}Z",
        rest / 3600,
        (rest % 3600) / 60,
        rest % 60
    )
}

/// Howard Hinnant's days-to-civil conversion; exact over the whole FILETIME range.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        if month <= 2 { year + 1 } else { year },
        month as u32,
        day as u32,
    )
}

pub fn format_mac(address: &str) -> String {
    if address.len() != 12 {
        return address.to_uppercase();
    }
    let upper = address.to_uppercase();
    let bytes = upper.as_bytes();
    let mut parts = Vec::with_capacity(6);
    let mut index = 0;
    while index + 1 < bytes.len() {
        parts.push(String::from_utf8_lossy(&bytes[index..index + 2]).to_string());
        index += 2;
    }
    parts.join(":")
}

pub fn paired_devices() -> Vec<PairedDevice> {
    let mut found = Vec::new();
    let Some(root) = win::open_key(win::hkey_local_machine(), BTHPORT_DEVICES) else {
        return found;
    };
    for address in win::subkey_names(root) {
        if address.len() != 12 || !address.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        let Some(entry) = win::open_subkey(root, &address) else {
            continue;
        };
        let mut device = PairedDevice {
            address: address.clone(),
            name: String::new(),
            cod: None,
            last_connected: None,
        };
        if let Some((_kind, data)) = win::query_value(entry, Some("Name")) {
            device.name = decode_text(&data);
        }
        if let Some((_, data)) = win::query_value(entry, Some("COD")) {
            device.cod = dword(&data);
        }
        for value in ["LastConnected", "LastSeen"] {
            let Some((kind, data)) = win::query_value(entry, Some(value)) else {
                continue;
            };
            let ticks = if kind == win::REG_QWORD || data.len() >= 8 {
                qword(&data)
            } else {
                dword(&data).map(u64::from)
            };
            if let Some(seconds) = ticks.and_then(filetime_to_unix) {
                device.last_connected = Some(seconds);
                break;
            }
        }
        win::close_key(entry);
        found.push(device);
    }
    win::close_key(root);
    found
}

pub fn headset() -> Option<PairedDevice> {
    paired_devices()
        .into_iter()
        .find(|device| device.name.to_uppercase().contains(HEADSET_MATCH))
}

pub fn node_instances(address: &str) -> Vec<String> {
    let needle = address.to_uppercase();
    let mut found = Vec::new();
    for family in ENUM_FAMILIES {
        let Some(root) = win::open_key(win::hkey_local_machine(), family) else {
            continue;
        };
        for device in win::subkey_names(root) {
            let Some(device_key) = win::open_subkey(root, &device) else {
                continue;
            };
            for instance in win::subkey_names(device_key) {
                // Profile nodes carry the MAC in the instance component, not
                // the service UUID component (including the battery's HFP AG).
                let path = format!("{family}\\{device}\\{instance}");
                if path.to_uppercase().contains(&needle) {
                    found.push(path);
                }
            }
            win::close_key(device_key);
        }
        win::close_key(root);
    }
    found
}

pub fn properties(instance: &str) -> Vec<PropertyEntry> {
    let mut entries = Vec::new();
    let path = format!("{instance}\\Properties");
    let Some(root) = win::open_key(win::hkey_local_machine(), &path) else {
        return entries;
    };
    for fmtid in win::subkey_names(root) {
        let Some(set_key) = win::open_subkey(root, &fmtid) else {
            continue;
        };
        for pid in win::subkey_names(set_key) {
            let Some(pid_key) = win::open_subkey(set_key, &pid) else {
                continue;
            };
            if let Some((kind, data)) = win::query_value(pid_key, None) {
                entries.push(PropertyEntry {
                    fmtid: fmtid.clone(),
                    pid: pid.clone(),
                    kind,
                    data,
                });
            }
            win::close_key(pid_key);
        }
        win::close_key(set_key);
    }
    win::close_key(root);
    entries
}

fn percent_of(entry: &PropertyEntry) -> Option<u8> {
    let value: u32 = match entry.kind {
        win::REG_BINARY => match entry.data.len() {
            1 => entry.data[0] as u32,
            2 => u16::from_le_bytes([entry.data[0], entry.data[1]]) as u32,
            _ => dword(&entry.data)?,
        },
        win::REG_DWORD => dword(&entry.data)?,
        win::REG_QWORD => qword(&entry.data)? as u32,
        win::REG_SZ | win::REG_EXPAND_SZ => utf16_le(&entry.data).parse::<u32>().ok()?,
        _ => return None,
    };
    if value <= 100 {
        Some(value as u8)
    } else {
        None
    }
}

pub fn battery_percent(instances: &[String]) -> Option<(u8, String)> {
    for instance in instances {
        let Some((kind, data)) = device_property(instance, &BT_BATTERY_KEY) else {
            continue;
        };
        if let Some(percent) = device_percent(kind, &data) {
            return Some((
                percent,
                format!(
                    "SetupAPI {BT_PROPERTY_SET} pid {BT_BATTERY_PID} = {percent} · {}",
                    instance.strip_prefix(ENUM_PREFIX).unwrap_or(instance)
                ),
            ));
        }
    }
    None
}

fn device_percent(kind: u32, data: &[u8]) -> Option<u8> {
    // A successful query alone is not a reading: the type, size and range all
    // have to match the Windows Bluetooth battery property.
    match (kind, data) {
        (DEVPROP_TYPE_BYTE, [value]) if *value <= 100 => Some(*value),
        _ => None,
    }
}

fn device_property(instance: &str, key: &win::Devpropkey) -> Option<(u32, Vec<u8>)> {
    let instance_id = util::to_wide(instance.strip_prefix(ENUM_PREFIX)?);
    unsafe {
        let set = win::SetupDiCreateDeviceInfoList(ptr::null(), ptr::null_mut());
        if win::bad_handle(set) {
            return None;
        }
        let mut info: win::SpDevinfoData = std::mem::zeroed();
        info.cbSize = size_of::<win::SpDevinfoData>() as u32;
        let mut kind = 0;
        let mut required = 0;
        let mut buffer = [0u8; 8];
        let opened =
            win::SetupDiOpenDeviceInfoW(set, instance_id.as_ptr(), ptr::null_mut(), 0, &mut info);
        let read = opened != 0
            && win::SetupDiGetDevicePropertyW(
                set,
                &info,
                key,
                &mut kind,
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                &mut required,
                0,
            ) != 0;
        win::SetupDiDestroyDeviceInfoList(set);
        if read && required as usize <= buffer.len() {
            Some((kind, buffer[..required as usize].to_vec()))
        } else {
            None
        }
    }
}

fn connection_status(address: &str) -> Option<bool> {
    let address = u64::from_str_radix(address, 16).ok()?;
    unsafe {
        let mut params: win::BluetoothDeviceSearchParams = std::mem::zeroed();
        params.dwSize = size_of::<win::BluetoothDeviceSearchParams>() as u32;
        params.fReturnAuthenticated = 1;
        params.fReturnRemembered = 1;
        params.fReturnConnected = 1;
        // Only inspect Windows's known devices; do not start a radio inquiry.
        let mut info: win::BluetoothDeviceInfo = std::mem::zeroed();
        info.dwSize = size_of::<win::BluetoothDeviceInfo>() as u32;
        let find = win::BluetoothFindFirstDevice(&params, &mut info);
        if win::bad_handle(find) {
            return None;
        }
        let mut connected = None;
        loop {
            if info.Address == address {
                connected = Some(connected.unwrap_or(false) || info.fConnected != 0);
            }
            if win::BluetoothFindNextDevice(find, &mut info) == 0 {
                break;
            }
        }
        win::BluetoothFindDeviceClose(find);
        connected
    }
}

pub fn read_battery() -> BtReading {
    let Some(device) = headset() else {
        return BtReading {
            paired: false,
            connected: Some(false),
            percent: None,
            detail: String::from("K02BS 未配对蓝牙；2.4G 电量协议尚未适配"),
        };
    };
    let instances = node_instances(&device.address);
    let connected = connection_status(&device.address);
    let mut detail = String::from("K02BS · Windows 蓝牙");
    detail.push_str(match connected {
        Some(true) => " 已连接",
        Some(false) => " 已断开",
        None => " 连接状态未知",
    });
    match battery_percent(&instances) {
        Some((percent, _evidence)) => BtReading {
            paired: true,
            connected,
            percent: Some(percent),
            detail: format!("{detail} · 系统保留的电量 {percent}%"),
        },
        None => BtReading {
            paired: true,
            connected,
            percent: None,
            detail: format!("{detail} · 未取得电量读数（bt-probe 可导出诊断）"),
        },
    }
}

fn describe_value(kind: u32, data: &[u8]) -> String {
    match kind {
        win::REG_SZ | win::REG_EXPAND_SZ | win::REG_MULTI_SZ => format!("{:?}", utf16_le(data)),
        win::REG_DWORD => match dword(data) {
            Some(value) => format!("{value} (DWORD)"),
            None => util::hex(data),
        },
        win::REG_QWORD => match qword(data) {
            Some(value) => format!("{value} (QWORD)"),
            None => util::hex(data),
        },
        _ => {
            let text = decode_text(data);
            if text.len() >= 2 && text.chars().all(|c| c.is_ascii_graphic() || c == ' ') {
                format!("[{:?}] {}", text, util::hex(data))
            } else {
                util::hex(data)
            }
        }
    }
}

fn dump_key(depth: u32, key: win::Handle) {
    let indent = "  ".repeat(depth as usize);
    for name in win::value_names(key) {
        if let Some((kind, data)) = win::query_value(key, Some(&name)) {
            logln!(
                "{indent}{name} (kind {kind}) = {}",
                describe_value(kind, &data)
            );
        }
    }
    if let Some((kind, data)) = win::query_value(key, None) {
        logln!(
            "{indent}(Default) (kind {kind}) = {}",
            describe_value(kind, &data)
        );
    }
    if depth >= MAX_DUMP_DEPTH {
        return;
    }
    for child in win::subkey_names(key) {
        logln!("{indent}{child}\\");
        if let Some(sub) = win::open_subkey(key, &child) {
            dump_key(depth + 1, sub);
            win::close_key(sub);
        }
    }
}

pub fn probe() {
    logln!("===== Bluetooth battery evidence for K02BS (read-only) =====");
    let devices = paired_devices();
    logln!("BTHPORT pairing table: {} entries", devices.len());
    for device in &devices {
        logln!(
            "-- {} name={:?} cod={} last_connected={}",
            format_mac(&device.address),
            device.name,
            match device.cod {
                Some(cod) => format!("0x{cod:06X}"),
                None => String::from("unknown"),
            },
            match device.last_connected {
                Some(seconds) => utc_stamp(seconds),
                None => String::from("unknown"),
            }
        );
    }

    let Some(device) = headset() else {
        logln!("no K02BS entry: the headset is not paired over Bluetooth on this host");
        logln!("===== probe finished =====");
        return;
    };
    logln!(
        "headset {} name={:?}",
        format_mac(&device.address),
        device.name
    );

    if let Some(key) = win::open_key(
        win::hkey_local_machine(),
        &format!("{BTHPORT_DEVICES}\\{}", device.address),
    ) {
        logln!("-- pairing entry --");
        dump_key(0, key);
        win::close_key(key);
    }

    let instances = node_instances(&device.address);
    logln!(
        "-- devnodes carrying {} -- count={}",
        format_mac(&device.address),
        instances.len()
    );
    for instance in &instances {
        logln!("node {instance}");
        if let Some(key) = win::open_key(win::hkey_local_machine(), instance) {
            dump_key(1, key);
            win::close_key(key);
        }
        let entries = properties(instance);
        logln!("  properties={}", entries.len());
        for entry in &entries {
            let hint = match percent_of(entry) {
                Some(value) => format!("  <looks like {value}%>"),
                None => String::new(),
            };
            logln!(
                "  {} pid {} kind {} = {}{}",
                entry.fmtid,
                entry.pid,
                entry.kind,
                describe_value(entry.kind, &entry.data),
                hint
            );
        }
    }

    match battery_percent(&instances) {
        Some((percent, evidence)) => logln!("battery key: {percent}% [{evidence}]"),
        None => {
            logln!("no readable {BT_PROPERTY_SET} pid {BT_BATTERY_PID} value on the matched nodes")
        }
    }
    logln!(
        "Bluetooth connection: {:?}",
        connection_status(&device.address)
    );
    logln!("===== probe finished =====");
}

#[cfg(test)]
mod tests {
    use super::{device_percent, DEVPROP_TYPE_BYTE};

    #[test]
    fn bluetooth_battery_requires_a_byte_percentage() {
        assert_eq!(device_percent(DEVPROP_TYPE_BYTE, &[0]), Some(0));
        assert_eq!(device_percent(DEVPROP_TYPE_BYTE, &[50]), Some(50));
        assert_eq!(device_percent(DEVPROP_TYPE_BYTE, &[100]), Some(100));
        for data in [&[][..], &[50, 0][..], &[101][..], &[255][..]] {
            assert_eq!(device_percent(DEVPROP_TYPE_BYTE, data), None);
        }
        assert_eq!(device_percent(7, &[50]), None); // DEVPROP_TYPE_UINT32
    }
}
