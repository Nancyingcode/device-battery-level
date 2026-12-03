//! HID enumeration + raw I/O (SetupAPI + hid.dll). No external crates.

use crate::util;
use crate::win;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr;

const DIGCF_PRESENT: u32 = 0x0000_0002;
const DIGCF_DEVICEINTERFACE: u32 = 0x0000_0010;
/// hidclass handles one METHOD_NEITHER function code per collection; passing the
/// other fails with ERROR_INVALID_FUNCTION (1), which is how every report
/// descriptor silently became zero bytes. Both plausible encodings are tried.
const REPORT_DESCRIPTOR_IOCTLS: [u32; 2] = [0x000B_0007, 0x000B_000B];
const IOCTL_HID_GET_REPORT_DESCRIPTOR: u32 = REPORT_DESCRIPTOR_IOCTLS[0];
const HIDP_STATUS_SUCCESS: i32 = 0x0011_0000;

/// HIDP_REPORT_TYPE values for HidP_GetValueCaps / HidP_GetButtonCaps.
pub const HIDP_INPUT: i32 = 0;
pub const HIDP_OUTPUT: i32 = 1;
pub const HIDP_FEATURE: i32 = 2;

#[derive(Clone, Debug)]
pub struct HidPath {
    pub path: String,
    pub vid: u16,
    pub pid: u16,
    pub mi: Option<u8>,
    pub col: Option<u8>,
}

#[derive(Clone, Copy, Debug)]
pub struct ReportInfo {
    pub id: u8,
    pub bytes: usize,
}

#[derive(Default, Debug)]
pub struct ReportLayout {
    pub input: Vec<ReportInfo>,
    pub output: Vec<ReportInfo>,
    pub feature: Vec<ReportInfo>,
}

fn token_hex4(lower: &str, key: &str) -> Option<u16> {
    let start = lower.find(key)? + key.len();
    u16::from_str_radix(lower.get(start..start + 4)?, 16).ok()
}

fn token_hex2(lower: &str, key: &str) -> Option<u8> {
    let start = lower.find(key)? + key.len();
    u8::from_str_radix(lower.get(start..start + 2)?, 16).ok()
}

fn open_handle(path: &str, access: u32, extra_flags: u32) -> Option<win::Handle> {
    let wide = util::to_wide(path);
    let h = unsafe {
        win::CreateFileW(
            wide.as_ptr(),
            access,
            win::FILE_SHARE_READ | win::FILE_SHARE_WRITE,
            ptr::null(),
            win::OPEN_EXISTING,
            win::FILE_ATTRIBUTE_NORMAL | extra_flags,
            ptr::null_mut(),
        )
    };
    if win::bad_handle(h) {
        None
    } else {
        Some(h)
    }
}

pub fn enumerate() -> Vec<HidPath> {
    let mut out = Vec::new();
    unsafe {
        let set = win::SetupDiGetClassDevsW(
            &win::GUID_DEVINTERFACE_HID,
            ptr::null(),
            ptr::null_mut(),
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        );
        if win::bad_handle(set) {
            return out;
        }
        let mut index = 0u32;
        loop {
            let mut did: win::SpDeviceInterfaceData = std::mem::zeroed();
            did.cbSize = size_of::<win::SpDeviceInterfaceData>() as u32;
            if win::SetupDiEnumDeviceInterfaces(
                set,
                ptr::null(),
                &win::GUID_DEVINTERFACE_HID,
                index,
                &mut did,
            ) == 0
            {
                break;
            }
            index += 1;
            let mut buf = vec![0u8; 4096];
            let detail = buf.as_mut_ptr() as *mut win::SpDeviceInterfaceDetailData;
            (*detail).cbSize = if cfg!(target_pointer_width = "64") {
                8
            } else {
                6
            };
            let mut required = 0u32;
            if win::SetupDiGetDeviceInterfaceDetailW(
                set,
                &did,
                detail,
                buf.len() as u32,
                &mut required,
                ptr::null_mut(),
            ) == 0
            {
                continue;
            }
            let path = util::utf16_ptr_to_string(buf.as_ptr().add(4) as *const u16);
            if path.is_empty() {
                continue;
            }
            let lower = path.to_ascii_lowercase();
            out.push(HidPath {
                vid: token_hex4(&lower, "vid_").unwrap_or(0),
                pid: token_hex4(&lower, "pid_").unwrap_or(0),
                mi: token_hex2(&lower, "mi_"),
                col: token_hex2(&lower, "col"),
                path,
            });
        }
        win::SetupDiDestroyDeviceInfoList(set);
    }
    out
}

/// Minimal HID report descriptor parser: byte length per report id and type.
pub fn parse_report_descriptor(bytes: &[u8]) -> ReportLayout {
    let mut input_bits: BTreeMap<u8, u32> = BTreeMap::new();
    let mut output_bits: BTreeMap<u8, u32> = BTreeMap::new();
    let mut feature_bits: BTreeMap<u8, u32> = BTreeMap::new();

    let mut report_id: u8 = 0;
    let mut report_size: u32 = 0;
    let mut report_count: u32 = 0;

    let mut i = 0usize;
    while i < bytes.len() {
        let prefix = bytes[i];
        if prefix == 0xFE {
            if i + 3 > bytes.len() {
                break;
            }
            let dlen = bytes[i + 1] as usize;
            i += 3 + dlen;
            continue;
        }
        let size = match prefix & 0x03 {
            0 => 0usize,
            1 => 1,
            2 => 2,
            _ => 4,
        };
        if i + 1 + size > bytes.len() {
            break;
        }
        let typ = (prefix >> 2) & 0x03;
        let tag = (prefix >> 4) & 0x0F;
        let data = &bytes[i + 1..i + 1 + size];
        let value: u32 = match size {
            0 => 0,
            1 => data[0] as u32,
            2 => u16::from_le_bytes([data[0], data[1]]) as u32,
            _ => u32::from_le_bytes([data[0], data[1], data[2], data[3]]),
        };
        match typ {
            0x0 => {
                let bits = report_size.saturating_mul(report_count);
                match tag {
                    0x8 => {
                        *input_bits.entry(report_id).or_insert(0) += bits;
                    }
                    0x9 => {
                        *output_bits.entry(report_id).or_insert(0) += bits;
                    }
                    0xB => {
                        *feature_bits.entry(report_id).or_insert(0) += bits;
                    }
                    _ => {}
                }
            }
            0x1 => match tag {
                0x7 => report_size = value,
                0x8 => report_id = (value & 0xFF) as u8,
                0x9 => report_count = value,
                _ => {}
            },
            _ => {}
        }
        i += 1 + size;
    }

    let finish = |bits: BTreeMap<u8, u32>| -> Vec<ReportInfo> {
        bits.into_iter()
            .map(|(id, bits)| ReportInfo {
                id,
                bytes: (bits as usize).div_ceil(8) + if id == 0 { 0 } else { 1 },
            })
            .collect()
    };

    ReportLayout {
        input: finish(input_bits),
        output: finish(output_bits),
        feature: finish(feature_bits),
    }
}

/// Query-only handle: product string, caps and report descriptor.
pub struct HidDevice {
    pub handle: win::Handle,
    pub path: String,
    pub vid: u16,
    pub pid: u16,
    pub caps: win::HidpCaps,
    pub product: String,
}

impl HidDevice {
    pub fn open(path: &str) -> Option<HidDevice> {
        let handle = open_handle(path, win::GENERIC_READ | win::GENERIC_WRITE, 0)
            .or_else(|| open_handle(path, win::GENERIC_READ, 0))
            .or_else(|| open_handle(path, 0, 0))?;
        let mut dev = HidDevice {
            handle,
            path: path.to_string(),
            vid: 0,
            pid: 0,
            caps: unsafe { std::mem::zeroed() },
            product: String::new(),
        };
        let mut attrs: win::HidAttributes = unsafe { std::mem::zeroed() };
        attrs.Size = size_of::<win::HidAttributes>() as u32;
        if unsafe { win::HidD_GetAttributes(handle, &mut attrs) } != 0 {
            dev.vid = attrs.VendorID;
            dev.pid = attrs.ProductID;
        }
        let mut prep: *mut c_void = ptr::null_mut();
        if unsafe { win::HidD_GetPreparsedData(handle, &mut prep) } != 0 && !prep.is_null() {
            let mut caps: win::HidpCaps = unsafe { std::mem::zeroed() };
            let status = unsafe { win::HidP_GetCaps(prep, &mut caps) };
            if status == HIDP_STATUS_SUCCESS {
                dev.caps = caps;
            }
            unsafe { win::HidD_FreePreparsedData(prep) };
        }
        dev.product = dev.query_product();
        Some(dev)
    }

    fn query_product(&self) -> String {
        let mut buf = [0u16; 128];
        let ok = unsafe {
            win::HidD_GetProductString(
                self.handle,
                buf.as_mut_ptr() as *mut c_void,
                (buf.len() * 2) as u32,
            )
        };
        if ok == 0 {
            return String::new();
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len])
    }

    /// IOCTL_HID_GET_REPORT_DESCRIPTOR takes no input buffer:
    /// the descriptor is returned in the output buffer.
    pub fn report_descriptor(&self) -> Vec<u8> {
        for code in REPORT_DESCRIPTOR_IOCTLS {
            let mut buf = vec![0u8; 4096];
            let mut returned: u32 = 0;
            let ok = unsafe {
                win::DeviceIoControl(
                    self.handle,
                    code,
                    ptr::null_mut(),
                    0,
                    buf.as_mut_ptr() as *mut c_void,
                    buf.len() as u32,
                    &mut returned,
                    ptr::null_mut(),
                )
            };
            if ok == 0 {
                let err = unsafe { win::GetLastError() };
                logln!(
                    "[hid] report descriptor ioctl {code:#010X} failed err={err} {}",
                    self.path
                );
                continue;
            }
            // METHOD_NEITHER: hidclass writes the descriptor straight into this
            // buffer and reports no byte count, so a zero `returned` means
            // unknown, not empty. Truncating to it turned every descriptor into
            // zero bytes, which then made writes of an unresolvable report id
            // fail with ERROR_INVALID_PARAMETER.
            let len = if returned == 0 {
                buf.iter()
                    .rposition(|byte| *byte != 0)
                    .map_or(0, |index| index + 1)
            } else {
                (returned as usize).min(buf.len())
            };
            if len == 0 {
                logln!(
                    "[hid] report descriptor ioctl {code:#010X} returned no bytes {}",
                    self.path
                );
                continue;
            }
            buf.truncate(len);
            logln!(
                "[hid] report descriptor ioctl {code:#010X}: {len}B {}",
                self.path
            );
            return buf;
        }
        Vec::new()
    }

    pub fn get_feature(&self, buf: &mut [u8]) -> bool {
        unsafe {
            win::HidD_GetFeature(
                self.handle,
                buf.as_mut_ptr() as *mut c_void,
                buf.len() as u32,
            ) != 0
        }
    }

    pub fn get_input_report(&self, buf: &mut [u8]) -> bool {
        unsafe {
            win::HidD_GetInputReport(
                self.handle,
                buf.as_mut_ptr() as *mut c_void,
                buf.len() as u32,
            ) != 0
        }
    }

    pub fn set_feature(&self, buf: &[u8]) -> bool {
        unsafe {
            win::HidD_SetFeature(self.handle, buf.as_ptr() as *const c_void, buf.len() as u32) != 0
        }
    }

    fn with_preparsed<T>(&self, f: impl FnOnce(*mut c_void) -> T) -> Option<T> {
        let mut prep: *mut c_void = ptr::null_mut();
        if unsafe { win::HidD_GetPreparsedData(self.handle, &mut prep) } == 0 || prep.is_null() {
            return None;
        }
        let result = f(prep);
        unsafe { win::HidD_FreePreparsedData(prep) };
        Some(result)
    }

    /// Value capabilities of this collection, taken from the report descriptor
    /// hidclass already parsed. This names the report ids and usages without any
    /// IOCTL, so it still answers questions where reading the raw descriptor
    /// fails, and it cannot invent a report id the device never declared.
    pub fn value_caps(&self, report_type: i32) -> Vec<win::HidpValueCaps> {
        self.with_preparsed(|prep| {
            let mut wanted: u16 = 0;
            unsafe { win::HidP_GetValueCaps(report_type, ptr::null_mut(), &mut wanted, prep) };
            let capacity = std::cmp::max(wanted as usize, 64);
            let empty = unsafe { std::mem::zeroed::<win::HidpValueCaps>() };
            let mut buffer = vec![empty; capacity];
            let mut length = capacity as u16;
            let status = unsafe {
                win::HidP_GetValueCaps(report_type, buffer.as_mut_ptr(), &mut length, prep)
            };
            if status != HIDP_STATUS_SUCCESS {
                return Vec::new();
            }
            let filled = (length as usize).min(buffer.len());
            buffer.truncate(filled);
            buffer
        })
        .unwrap_or_default()
    }

    pub fn button_caps(&self, report_type: i32) -> Vec<win::HidpButtonCaps> {
        self.with_preparsed(|prep| {
            let mut wanted: u16 = 0;
            unsafe { win::HidP_GetButtonCaps(report_type, ptr::null_mut(), &mut wanted, prep) };
            let capacity = std::cmp::max(wanted as usize, 64);
            let empty = unsafe { std::mem::zeroed::<win::HidpButtonCaps>() };
            let mut buffer = vec![empty; capacity];
            let mut length = capacity as u16;
            let status = unsafe {
                win::HidP_GetButtonCaps(report_type, buffer.as_mut_ptr(), &mut length, prep)
            };
            if status != HIDP_STATUS_SUCCESS {
                return Vec::new();
            }
            let filled = (length as usize).min(buffer.len());
            buffer.truncate(filled);
            buffer
        })
        .unwrap_or_default()
    }
}

impl Drop for HidDevice {
    fn drop(&mut self) {
        unsafe { win::CloseHandle(self.handle) };
    }
}

/// Output-report writer (HID++ requests travel as output reports, not features).
pub struct OutputWriter {
    handle: win::Handle,
    len: usize,
}

impl OutputWriter {
    /// A stalled receiver must not hold up the other devices in the tray poll.
    pub fn send_with_timeout(path: &str, report: &[u8], timeout_ms: u32) -> bool {
        let Some(handle) = open_handle(path, win::GENERIC_WRITE, win::FILE_FLAG_OVERLAPPED) else {
            return false;
        };
        unsafe {
            let mut ov: win::Overlapped = std::mem::zeroed();
            let mut written = 0;
            // This handle has only one pending operation, so it can be waited on directly.
            let mut ok = win::WriteFile(
                handle,
                report.as_ptr().cast(),
                report.len() as u32,
                &mut written,
                &mut ov,
            ) != 0;
            if !ok && win::GetLastError() == win::ERROR_IO_PENDING {
                if win::WaitForSingleObject(handle, timeout_ms) == win::WAIT_OBJECT_0 {
                    ok = win::GetOverlappedResult(handle, &mut ov, &mut written, 0) != 0;
                } else {
                    win::CancelIoEx(handle, &mut ov);
                    // The kernel owns the borrowed buffer until cancellation completes.
                    win::GetOverlappedResult(handle, &mut ov, &mut written, 1);
                }
            }
            win::CloseHandle(handle);
            ok && written as usize == report.len()
        }
    }

    pub fn open(path: &str, len: usize) -> Option<OutputWriter> {
        if len < 2 {
            return None;
        }
        let handle = open_handle(path, win::GENERIC_WRITE, 0)?;
        Some(OutputWriter { handle, len })
    }

    /// Windows requires exactly OutputReportByteLength bytes per write.
    pub fn send(&self, report: &[u8]) -> bool {
        let mut buf = vec![0u8; self.len];
        let n = report.len().min(self.len);
        buf[..n].copy_from_slice(&report[..n]);
        let mut written: u32 = 0;
        unsafe {
            win::WriteFile(
                self.handle,
                buf.as_ptr() as *const c_void,
                buf.len() as u32,
                &mut written,
                ptr::null_mut(),
            ) != 0
        }
    }

    /// HidD_SetOutputReport is the documented fallback when WriteFile refuses
    /// the report; the buffer still starts with the report id when the
    /// collection declares one.
    pub fn set_output_report(&self, report: &[u8]) -> bool {
        let mut buf = vec![0u8; self.len];
        let n = report.len().min(self.len);
        buf[..n].copy_from_slice(&report[..n]);
        unsafe {
            win::HidD_SetOutputReport(self.handle, buf.as_ptr() as *const c_void, buf.len() as u32)
                != 0
        }
    }
}

impl Drop for OutputWriter {
    fn drop(&mut self) {
        unsafe { win::CloseHandle(self.handle) };
    }
}

pub struct InputReader {
    handle: win::Handle,
    event: win::Handle,
    len: usize,
}

impl InputReader {
    pub fn open(path: &str, len: usize) -> Option<InputReader> {
        let handle = open_handle(path, win::GENERIC_READ, win::FILE_FLAG_OVERLAPPED)?;
        let event = unsafe { win::CreateEventW(ptr::null(), 1, 0, ptr::null()) };
        if win::bad_handle(event) {
            unsafe { win::CloseHandle(handle) };
            return None;
        }
        Some(InputReader {
            handle,
            event,
            len: len.max(8),
        })
    }

    /// Reads one input report; None on timeout or error.
    pub fn read(&self, timeout_ms: u32) -> Option<Vec<u8>> {
        unsafe {
            let mut ov: win::Overlapped = std::mem::zeroed();
            ov.hEvent = self.event;
            let mut buf = vec![0u8; self.len];
            let mut read_bytes: u32 = 0;
            let ok = win::ReadFile(
                self.handle,
                buf.as_mut_ptr() as *mut c_void,
                buf.len() as u32,
                &mut read_bytes,
                &mut ov,
            );
            let mut transferred: u32 = 0;
            if ok != 0 {
                transferred = read_bytes;
            } else {
                if win::GetLastError() != win::ERROR_IO_PENDING {
                    return None;
                }
                if win::WaitForSingleObject(self.event, timeout_ms) != win::WAIT_OBJECT_0 {
                    win::CancelIoEx(self.handle, &mut ov);
                    win::WaitForSingleObject(self.event, 2000);
                    let mut dropped: u32 = 0;
                    let _ = win::GetOverlappedResult(self.handle, &mut ov, &mut dropped, 1);
                    return None;
                }
                if win::GetOverlappedResult(self.handle, &mut ov, &mut transferred, 0) == 0 {
                    return None;
                }
            }
            if transferred == 0 {
                return None;
            }
            buf.truncate(transferred as usize);
            Some(buf)
        }
    }
}

impl Drop for InputReader {
    fn drop(&mut self) {
        unsafe {
            win::CloseHandle(self.event);
            win::CloseHandle(self.handle);
        }
    }
}
