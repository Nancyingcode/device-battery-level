#![allow(non_snake_case, non_camel_case_types, dead_code)]

//! Hand-written Win32 bindings used by the viewer (no external crates).

use std::ffi::c_void;

pub type Handle = *mut c_void;

pub const WAIT_OBJECT_0: u32 = 0;
pub const WAIT_TIMEOUT: u32 = 258;
pub const ERROR_IO_PENDING: u32 = 997;
pub const ERROR_INVALID_PARAMETER: u32 = 87;

pub const GENERIC_READ: u32 = 0x8000_0000;
pub const GENERIC_WRITE: u32 = 0x4000_0000;
pub const FILE_SHARE_READ: u32 = 0x0000_0001;
pub const FILE_SHARE_WRITE: u32 = 0x0000_0002;
pub const OPEN_EXISTING: u32 = 3;
pub const FILE_ATTRIBUTE_NORMAL: u32 = 0x0000_0080;
pub const FILE_FLAG_OVERLAPPED: u32 = 0x4000_0000;

pub const ATTACH_PARENT_PROCESS: u32 = 0xFFFF_FFFF;
pub const STD_INPUT_HANDLE: u32 = -10i32 as u32;
pub const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
pub const STD_ERROR_HANDLE: u32 = -12i32 as u32;

pub const WAIT_ABANDONED: u32 = 0x0000_0080;
pub const ERROR_ALREADY_EXISTS: u32 = 183;

pub const WM_NULL: u32 = 0x0000;
pub const WM_DESTROY: u32 = 0x0002;
pub const WM_ACTIVATE: u32 = 0x0006;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_INITDIALOG: u32 = 0x0110;
pub const WM_COMMAND: u32 = 0x0111;
pub const WM_TIMER: u32 = 0x0113;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_RBUTTONUP: u32 = 0x0205;
pub const WM_APP: u32 = 0x8000;

pub const MF_STRING: u32 = 0x0000;
pub const MF_SEPARATOR: u32 = 0x0800;
pub const MF_GRAYED: u32 = 0x0001;
pub const TPM_RIGHTBUTTON: u32 = 0x0002;
pub const TPM_NONOTIFY: u32 = 0x0080;
pub const TPM_RETURNCMD: u32 = 0x0100;
pub const TPM_BOTTOMALIGN: u32 = 0x0020;
pub const TPM_LEFTALIGN: u32 = 0x0000;

pub const WS_OVERLAPPED: u32 = 0x0000_0000;
pub const SW_HIDE: i32 = 0;
pub const SW_SHOW: i32 = 5;

pub const NIM_ADD: u32 = 0x0000_0000;
pub const NIM_MODIFY: u32 = 0x0000_0001;
pub const NIM_DELETE: u32 = 0x0000_0002;
pub const NIM_SETVERSION: u32 = 0x0000_0004;
pub const NIF_MESSAGE: u32 = 0x0000_0001;
pub const NIF_ICON: u32 = 0x0000_0002;
pub const NIF_TIP: u32 = 0x0000_0004;
pub const NIF_SHOWTIP: u32 = 0x0000_0080;
pub const NOTIFYICON_VERSION_4: u32 = 4;

pub const BI_RGB: u32 = 0;
pub const DIB_RGB_COLORS: u32 = 0;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Guid {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

pub const GUID_DEVINTERFACE_HID: Guid = Guid {
    data1: 0x4D1E55B2,
    data2: 0xF16F,
    data3: 0x11CF,
    data4: [0x88, 0xCB, 0x00, 0x11, 0x11, 0x00, 0x00, 0x30],
};

pub fn bad_handle(h: Handle) -> bool {
    h.is_null() || h as usize == usize::MAX
}

#[repr(C)]
pub struct SystemTime {
    pub wYear: u16,
    pub wMonth: u16,
    pub wDayOfWeek: u16,
    pub wDay: u16,
    pub wHour: u16,
    pub wMinute: u16,
    pub wSecond: u16,
    pub wMilliseconds: u16,
}

#[repr(C)]
pub struct Overlapped {
    pub Internal: usize,
    pub InternalHigh: usize,
    pub Offset: u32,
    pub OffsetHigh: u32,
    pub hEvent: Handle,
}

#[repr(C)]
pub struct HidAttributes {
    pub Size: u32,
    pub VendorID: u16,
    pub ProductID: u16,
    pub VersionNumber: u16,
}

#[repr(C)]
pub struct HidpCaps {
    pub Usage: u16,
    pub UsagePage: u16,
    pub InputReportByteLength: u16,
    pub OutputReportByteLength: u16,
    pub FeatureReportByteLength: u16,
    pub Reserved: [u16; 17],
    pub NumberLinkCollectionNodes: u16,
    pub NumberInputButtonCaps: u16,
    pub NumberInputValueCaps: u16,
    pub NumberInputDataIndices: u16,
    pub NumberOutputButtonCaps: u16,
    pub NumberOutputValueCaps: u16,
    pub NumberOutputDataIndices: u16,
    pub NumberFeatureButtonCaps: u16,
    pub NumberFeatureValueCaps: u16,
    pub NumberFeatureDataIndices: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct HidpUsageRange {
    pub UsageMin: u16,
    pub UsageMax: u16,
    pub StringMin: u16,
    pub StringMax: u16,
    pub DesignatorMin: u16,
    pub DesignatorMax: u16,
    pub DataIndexMin: u16,
    pub DataIndexMax: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct HidpUsageNotRange {
    pub Usage: u16,
    pub Reserved1: u16,
    pub StringIndex: u16,
    pub Reserved2: u16,
    pub DesignatorIndex: u16,
    pub Reserved3: u16,
    pub DataIndex: u16,
    pub Reserved4: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union HidpUsage {
    pub Range: HidpUsageRange,
    pub NotRange: HidpUsageNotRange,
}

/// HIDP_VALUE_CAPS. Field order and widths follow hidpi.h exactly: the BOOLEAN
/// members are one byte each, which is what puts UnitsExp on a 4-byte boundary.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct HidpValueCaps {
    pub UsagePage: u16,
    pub ReportID: u8,
    pub IsAlias: u8,
    pub BitField: u16,
    pub LinkCollection: u16,
    pub LinkUsage: u16,
    pub LinkUsagePage: u16,
    pub IsRange: u8,
    pub IsStringRange: u8,
    pub IsDesignatorRange: u8,
    pub IsAbsolute: u8,
    pub HasNull: u8,
    pub Reserved: u8,
    pub BitSize: u16,
    pub ReportCount: u16,
    pub Reserved2: [u16; 5],
    pub UnitsExp: u32,
    pub Units: u32,
    pub LogicalMin: i32,
    pub LogicalMax: i32,
    pub PhysicalMin: i32,
    pub PhysicalMax: i32,
    pub usage: HidpUsage,
}

/// hidpi.h fixes this structure at 72 bytes, with the usage union at offset 56.
/// HidP_GetButtonCaps writes an array using that stride, including reserved fields.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct HidpButtonCaps {
    pub UsagePage: u16,
    pub ReportID: u8,
    pub IsAlias: u8,
    pub BitField: u16,
    pub LinkCollection: u16,
    pub LinkUsage: u16,
    pub LinkUsagePage: u16,
    pub IsRange: u8,
    pub IsStringRange: u8,
    pub IsDesignatorRange: u8,
    pub IsAbsolute: u8,
    pub ReportCount: u16,
    pub Reserved2: u16,
    pub Reserved: [u32; 9],
    pub usage: HidpUsage,
}

#[cfg(test)]
mod hid_caps_tests {
    use super::{HidpButtonCaps, HidpValueCaps};
    use std::mem::{align_of, offset_of, size_of};

    #[test]
    fn capability_arrays_match_the_windows_sdk_abi() {
        // The native API uses sizeof(HIDP_*_CAPS) as the array stride; a shorter
        // binding corrupts later entries and can let native writes exceed Vec.
        assert_eq!(size_of::<HidpButtonCaps>(), 72);
        assert_eq!(align_of::<HidpButtonCaps>(), 4);
        assert_eq!(offset_of!(HidpButtonCaps, usage), 56);
        assert_eq!(size_of::<HidpValueCaps>(), 72);
        assert_eq!(offset_of!(HidpValueCaps, usage), 56);
    }

    #[test]
    #[cfg(target_pointer_width = "64")]
    fn bluetooth_and_device_properties_match_the_windows_sdk_abi() {
        use super::{BluetoothDeviceInfo, BluetoothDeviceSearchParams, Devpropkey, SpDevinfoData};

        assert_eq!(size_of::<BluetoothDeviceInfo>(), 560);
        assert_eq!(offset_of!(BluetoothDeviceInfo, Address), 8);
        assert_eq!(offset_of!(BluetoothDeviceInfo, fConnected), 20);
        assert_eq!(size_of::<BluetoothDeviceSearchParams>(), 40);
        assert_eq!(offset_of!(BluetoothDeviceSearchParams, hRadio), 32);
        assert_eq!(size_of::<SpDevinfoData>(), 32);
        assert_eq!(size_of::<Devpropkey>(), 20);
    }
}

impl HidpValueCaps {
    /// IsRange decides which half of the union is valid; a non-range cap carries
    /// a single usage, so both ends of the reported interval are that usage.
    pub fn usage_range(&self) -> (u16, u16) {
        unsafe {
            if self.IsRange != 0 {
                (self.usage.Range.UsageMin, self.usage.Range.UsageMax)
            } else {
                let usage = self.usage.NotRange.Usage;
                (usage, usage)
            }
        }
    }
}

impl HidpButtonCaps {
    pub fn usage_range(&self) -> (u16, u16) {
        unsafe {
            if self.IsRange != 0 {
                (self.usage.Range.UsageMin, self.usage.Range.UsageMax)
            } else {
                let usage = self.usage.NotRange.Usage;
                (usage, usage)
            }
        }
    }
}

#[repr(C)]
pub struct SpDeviceInterfaceData {
    pub cbSize: u32,
    pub InterfaceClassGuid: Guid,
    pub Flags: u32,
    pub Reserved: usize,
}

#[repr(C)]
pub struct SpDeviceInterfaceDetailData {
    pub cbSize: u32,
    pub DevicePath: [u16; 1],
}

#[repr(C)]
pub struct SpDevinfoData {
    pub cbSize: u32,
    pub ClassGuid: Guid,
    pub DevInst: u32,
    pub Reserved: usize,
}

#[repr(C)]
pub struct Devpropkey {
    pub fmtid: Guid,
    pub pid: u32,
}

#[repr(C)]
pub struct BluetoothDeviceInfo {
    pub dwSize: u32,
    pub Address: u64,
    pub ulClassofDevice: u32,
    pub fConnected: i32,
    pub fRemembered: i32,
    pub fAuthenticated: i32,
    pub stLastSeen: SystemTime,
    pub stLastUsed: SystemTime,
    pub szName: [u16; 248],
}

#[repr(C)]
pub struct BluetoothDeviceSearchParams {
    pub dwSize: u32,
    pub fReturnAuthenticated: i32,
    pub fReturnRemembered: i32,
    pub fReturnUnknown: i32,
    pub fReturnConnected: i32,
    pub fIssueInquiry: i32,
    pub cTimeoutMultiplier: u8,
    pub hRadio: Handle,
}

#[repr(C)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
pub struct Msg {
    pub hwnd: Handle,
    pub message: u32,
    pub wParam: usize,
    pub lParam: isize,
    pub time: u32,
    pub pt: Point,
}

pub type WndProc = unsafe extern "system" fn(Handle, u32, usize, isize) -> isize;

#[repr(C)]
pub struct WndClassW {
    pub style: u32,
    pub lpfnWndProc: Option<WndProc>,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: Handle,
    pub hIcon: Handle,
    pub hCursor: Handle,
    pub hbrBackground: Handle,
    pub lpszMenuName: *const u16,
    pub lpszClassName: *const u16,
}

#[repr(C)]
pub struct IconInfo {
    pub fIcon: i32,
    pub xHotspot: u32,
    pub yHotspot: u32,
    pub hbmMask: Handle,
    pub hbmColor: Handle,
}

#[repr(C)]
pub struct BitmapInfoHeader {
    pub biSize: u32,
    pub biWidth: i32,
    pub biHeight: i32,
    pub biPlanes: u16,
    pub biBitCount: u16,
    pub biCompression: u32,
    pub biSizeImage: u32,
    pub biXPelsPerMeter: i32,
    pub biYPelsPerMeter: i32,
    pub biClrUsed: u32,
    pub biClrImportant: u32,
}

#[repr(C)]
pub struct RgbQuad {
    pub rgbBlue: u8,
    pub rgbGreen: u8,
    pub rgbRed: u8,
    pub rgbReserved: u8,
}

#[repr(C)]
pub struct BitmapInfo {
    pub bmiHeader: BitmapInfoHeader,
    pub bmiColors: [RgbQuad; 1],
}

#[repr(C)]
pub struct NotifyIconDataW {
    pub cbSize: u32,
    pub hWnd: Handle,
    pub uID: u32,
    pub uFlags: u32,
    pub uCallbackMessage: u32,
    pub hIcon: Handle,
    pub szTip: [u16; 128],
    pub dwState: u32,
    pub dwStateMask: u32,
    pub szInfo: [u16; 256],
    pub uTimeoutOrVersion: u32,
    pub szInfoTitle: [u16; 64],
    pub dwInfoFlags: u32,
    pub guidItem: Guid,
    pub hBalloonIcon: Handle,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn AttachConsole(process_id: u32) -> i32;
    pub fn AllocConsole() -> i32;
    pub fn SetStdHandle(which: u32, handle: Handle) -> i32;
    pub fn GetStdHandle(which: u32) -> Handle;
    pub fn GetFileType(handle: Handle) -> u32;
    pub fn CreateMutexW(attrs: *const c_void, owner: i32, name: *const u16) -> Handle;
    pub fn ReleaseMutex(h: Handle) -> i32;
    pub fn GetLocalTime(st: *mut SystemTime);
    pub fn CreateFileW(
        path: *const u16,
        access: u32,
        share: u32,
        sa: *const c_void,
        disposition: u32,
        flags: u32,
        template: Handle,
    ) -> Handle;
    pub fn ReadFile(
        h: Handle,
        buf: *mut c_void,
        to_read: u32,
        read: *mut u32,
        ov: *mut Overlapped,
    ) -> i32;
    pub fn WriteFile(
        h: Handle,
        buf: *const c_void,
        to_write: u32,
        written: *mut u32,
        ov: *mut Overlapped,
    ) -> i32;
    pub fn CloseHandle(h: Handle) -> i32;
    pub fn GetLastError() -> u32;
    pub fn CreateEventW(sa: *const c_void, manual: i32, initial: i32, name: *const u16) -> Handle;
    pub fn WaitForSingleObject(h: Handle, ms: u32) -> u32;
    pub fn GetOverlappedResult(
        h: Handle,
        ov: *mut Overlapped,
        transferred: *mut u32,
        wait: i32,
    ) -> i32;
    pub fn CancelIoEx(h: Handle, ov: *mut Overlapped) -> i32;
    pub fn DeviceIoControl(
        h: Handle,
        code: u32,
        in_buf: *mut c_void,
        in_size: u32,
        out_buf: *mut c_void,
        out_size: u32,
        returned: *mut u32,
        ov: *mut Overlapped,
    ) -> i32;
    pub fn GetModuleHandleW(name: *const u16) -> Handle;
}

#[link(name = "hid")]
unsafe extern "system" {
    pub fn HidD_GetAttributes(h: Handle, attrs: *mut HidAttributes) -> u8;
    pub fn HidD_GetFeature(h: Handle, buf: *mut c_void, len: u32) -> u8;
    pub fn HidD_GetInputReport(h: Handle, buf: *mut c_void, len: u32) -> u8;
    pub fn HidD_SetFeature(h: Handle, buf: *const c_void, len: u32) -> u8;
    pub fn HidD_SetOutputReport(h: Handle, buf: *const c_void, len: u32) -> u8;
    pub fn HidD_GetProductString(h: Handle, buf: *mut c_void, len: u32) -> u8;
    pub fn HidD_GetPreparsedData(h: Handle, prep: *mut *mut c_void) -> u8;
    pub fn HidD_FreePreparsedData(prep: *mut c_void) -> u8;
    pub fn HidP_GetCaps(prep: *mut c_void, caps: *mut HidpCaps) -> i32;
    pub fn HidP_GetValueCaps(
        report_type: i32,
        caps: *mut HidpValueCaps,
        length: *mut u16,
        prep: *mut c_void,
    ) -> i32;
    pub fn HidP_GetButtonCaps(
        report_type: i32,
        caps: *mut HidpButtonCaps,
        length: *mut u16,
        prep: *mut c_void,
    ) -> i32;
}

#[link(name = "setupapi")]
unsafe extern "system" {
    pub fn SetupDiCreateDeviceInfoList(class_guid: *const Guid, parent: Handle) -> Handle;
    pub fn SetupDiOpenDeviceInfoW(
        set: Handle,
        instance_id: *const u16,
        parent: Handle,
        flags: u32,
        data: *mut SpDevinfoData,
    ) -> i32;
    pub fn SetupDiGetDevicePropertyW(
        set: Handle,
        data: *const SpDevinfoData,
        key: *const Devpropkey,
        kind: *mut u32,
        buffer: *mut u8,
        size: u32,
        required: *mut u32,
        flags: u32,
    ) -> i32;
    pub fn SetupDiGetClassDevsW(
        class_guid: *const Guid,
        enumerator: *const u16,
        parent: Handle,
        flags: u32,
    ) -> Handle;
    pub fn SetupDiEnumDeviceInterfaces(
        set: Handle,
        dev_info: *const c_void,
        class_guid: *const Guid,
        index: u32,
        data: *mut SpDeviceInterfaceData,
    ) -> i32;
    pub fn SetupDiGetDeviceInterfaceDetailW(
        set: Handle,
        did: *const SpDeviceInterfaceData,
        detail: *mut SpDeviceInterfaceDetailData,
        size: u32,
        required: *mut u32,
        dev_info: *mut c_void,
    ) -> i32;
    pub fn SetupDiDestroyDeviceInfoList(set: Handle) -> i32;
}

#[link(name = "bthprops")]
unsafe extern "system" {
    pub fn BluetoothFindFirstDevice(
        params: *const BluetoothDeviceSearchParams,
        info: *mut BluetoothDeviceInfo,
    ) -> Handle;
    pub fn BluetoothFindNextDevice(find: Handle, info: *mut BluetoothDeviceInfo) -> i32;
    pub fn BluetoothFindDeviceClose(find: Handle) -> i32;
}

/// DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, passed as an isize.
pub const PER_MONITOR_AWARE_V2: isize = -4;

#[link(name = "user32")]
unsafe extern "system" {
    pub fn SetProcessDpiAwarenessContext(value: isize) -> i32;
    pub fn SetProcessDPIAware() -> i32;
    pub fn RegisterClassW(wc: *const WndClassW) -> u16;
    pub fn FindWindowW(class: *const u16, title: *const u16) -> Handle;
    pub fn CreateWindowExW(
        ex_style: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: Handle,
        menu: Handle,
        instance: Handle,
        param: *const c_void,
    ) -> Handle;
    pub fn DefWindowProcW(hwnd: Handle, msg: u32, w: usize, l: isize) -> isize;
    pub fn GetMessageW(msg: *mut Msg, hwnd: Handle, min: u32, max: u32) -> i32;
    pub fn TranslateMessage(msg: *const Msg) -> i32;
    pub fn DispatchMessageW(msg: *const Msg) -> isize;
    pub fn PostQuitMessage(code: i32);
    pub fn PostMessageW(hwnd: Handle, msg: u32, w: usize, l: isize) -> i32;
    pub fn SetTimer(hwnd: Handle, id: usize, elapse: u32, func: *const c_void) -> usize;
    pub fn KillTimer(hwnd: Handle, id: usize) -> i32;
    pub fn DestroyWindow(hwnd: Handle) -> i32;
    pub fn ShowWindow(hwnd: Handle, cmd: i32) -> i32;
    pub fn CreateDialogParamW(
        instance: Handle,
        template: *const u16,
        owner: Handle,
        procedure: WndProc,
        param: isize,
    ) -> Handle;
    pub fn IsDialogMessageW(hwnd: Handle, message: *mut Msg) -> i32;
    pub fn GetParent(hwnd: Handle) -> Handle;
    pub fn GetDlgItem(hwnd: Handle, id: i32) -> Handle;
    pub fn SetDlgItemTextW(hwnd: Handle, id: i32, text: *const u16) -> i32;
    pub fn CheckDlgButton(hwnd: Handle, id: i32, checked: u32) -> i32;
    pub fn IsDlgButtonChecked(hwnd: Handle, id: i32) -> u32;
    pub fn EnableWindow(hwnd: Handle, enable: i32) -> i32;
    pub fn CreatePopupMenu() -> Handle;
    pub fn AppendMenuW(menu: Handle, flags: u32, id: usize, item: *const u16) -> i32;
    pub fn TrackPopupMenu(
        menu: Handle,
        flags: u32,
        x: i32,
        y: i32,
        reserved: i32,
        hwnd: Handle,
        rect: *const Rect,
    ) -> i32;
    pub fn DestroyMenu(menu: Handle) -> i32;
    pub fn GetCursorPos(pt: *mut Point) -> i32;
    pub fn SetForegroundWindow(hwnd: Handle) -> i32;
    pub fn CreateIconIndirect(info: *const IconInfo) -> Handle;
    pub fn DestroyIcon(icon: Handle) -> i32;
    pub fn LoadIconW(instance: Handle, name: *const u16) -> Handle;
    pub fn LoadCursorW(instance: Handle, name: *const u16) -> Handle;
    pub fn MessageBoxW(hwnd: Handle, text: *const u16, caption: *const u16, flags: u32) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    pub fn CreateCompatibleDC(hdc: Handle) -> Handle;
    pub fn DeleteDC(hdc: Handle) -> i32;
    pub fn CreateDIBSection(
        hdc: Handle,
        bmi: *const BitmapInfo,
        usage: u32,
        bits: *mut *mut c_void,
        section: Handle,
        offset: u32,
    ) -> Handle;
    pub fn CreateBitmap(w: i32, h: i32, planes: u32, bit_count: u32, bits: *const c_void)
        -> Handle;
    pub fn SelectObject(hdc: Handle, obj: Handle) -> Handle;
    pub fn DeleteObject(obj: Handle) -> i32;
    pub fn CreateSolidBrush(color: u32) -> Handle;
    pub fn FillRect(hdc: Handle, rect: *const Rect, brush: Handle) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    pub fn Shell_NotifyIconW(msg: u32, data: *const NotifyIconDataW) -> i32;
}

pub const KEY_QUERY_VALUE: u32 = 0x0001;
pub const REG_DWORD: u32 = 4;

#[link(name = "advapi32")]
unsafe extern "system" {
    pub fn RegOpenKeyExW(
        key: Handle,
        sub_key: *const u16,
        options: u32,
        sam: u32,
        result: *mut Handle,
    ) -> i32;
    pub fn RegQueryValueExW(
        key: Handle,
        value_name: *const u16,
        reserved: *mut u32,
        kind: *mut u32,
        data: *mut u8,
        size: *mut u32,
    ) -> i32;
    pub fn RegCloseKey(key: Handle) -> i32;
}

pub const HKEY_LOCAL_MACHINE: usize = 0x8000_0002;
/// KEY_QUERY_VALUE | KEY_ENUMERATE_SUB_KEYS | KEY_NOTIFY.
pub const KEY_READ_ENUM: u32 = 0x0001 | 0x0008 | 0x0010;
pub const ERROR_SUCCESS: i32 = 0;
pub const ERROR_MORE_DATA: i32 = 234;
pub const REG_SZ: u32 = 1;
pub const REG_EXPAND_SZ: u32 = 2;
pub const REG_BINARY: u32 = 3;
pub const REG_MULTI_SZ: u32 = 7;
pub const REG_QWORD: u32 = 11;

#[link(name = "advapi32")]
unsafe extern "system" {
    pub fn RegEnumKeyExW(
        key: Handle,
        index: u32,
        name: *mut u16,
        name_len: *mut u32,
        reserved: *mut u32,
        class: *mut u16,
        class_len: *mut u32,
        last_write: *mut c_void,
    ) -> i32;
    pub fn RegEnumValueW(
        key: Handle,
        index: u32,
        name: *mut u16,
        name_len: *mut u32,
        reserved: *mut u32,
        kind: *mut u32,
        data: *mut u8,
        size: *mut u32,
    ) -> i32;
}

pub fn hkey_local_machine() -> Handle {
    HKEY_LOCAL_MACHINE as Handle
}

/// Opens a subkey for reading; every caller must close it with `RegCloseKey`.
pub fn open_key(root: Handle, path: &str) -> Option<Handle> {
    let wide = crate::util::to_wide(path);
    let mut key: Handle = std::ptr::null_mut();
    let status = unsafe { RegOpenKeyExW(root, wide.as_ptr(), 0, KEY_READ_ENUM, &mut key) };
    if status != ERROR_SUCCESS {
        None
    } else {
        Some(key)
    }
}

pub fn open_subkey(parent: Handle, name: &str) -> Option<Handle> {
    open_key(parent, name)
}

pub fn close_key(key: Handle) {
    unsafe {
        RegCloseKey(key);
    }
}

pub fn subkey_names(parent: Handle) -> Vec<String> {
    let mut found = Vec::new();
    let mut index = 0u32;
    while index < 8192 {
        let mut buffer = vec![0u16; 512];
        let mut len = buffer.len() as u32;
        let status = unsafe {
            RegEnumKeyExW(
                parent,
                index,
                buffer.as_mut_ptr(),
                &mut len,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if status != ERROR_SUCCESS {
            break;
        }
        buffer.truncate(len as usize);
        found.push(String::from_utf16_lossy(&buffer));
        index += 1;
    }
    found
}

pub fn value_names(parent: Handle) -> Vec<String> {
    let mut found = Vec::new();
    let mut index = 0u32;
    while index < 8192 {
        let mut buffer = vec![0u16; 512];
        let mut len = buffer.len() as u32;
        let mut kind: u32 = 0;
        let mut data = vec![0u8; 8];
        let mut size = data.len() as u32;
        let status = unsafe {
            RegEnumValueW(
                parent,
                index,
                buffer.as_mut_ptr(),
                &mut len,
                std::ptr::null_mut(),
                &mut kind,
                data.as_mut_ptr(),
                &mut size,
            )
        };
        if status != ERROR_SUCCESS && status != ERROR_MORE_DATA {
            break;
        }
        buffer.truncate(len as usize);
        found.push(String::from_utf16_lossy(&buffer));
        index += 1;
    }
    found
}

/// Reads one value of an open key; `name` `None` is the default (unnamed) value.
pub fn query_value(key: Handle, name: Option<&str>) -> Option<(u32, Vec<u8>)> {
    let wide = name.map(crate::util::to_wide);
    let name_ptr = match &wide {
        Some(buffer) => buffer.as_ptr(),
        None => std::ptr::null(),
    };
    let mut kind: u32 = 0;
    let mut size: u32 = 0;
    unsafe {
        let status = RegQueryValueExW(
            key,
            name_ptr,
            std::ptr::null_mut(),
            &mut kind,
            std::ptr::null_mut(),
            &mut size,
        );
        if status != ERROR_SUCCESS || size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        let status = RegQueryValueExW(
            key,
            name_ptr,
            std::ptr::null_mut(),
            &mut kind,
            data.as_mut_ptr(),
            &mut size,
        );
        if status != ERROR_SUCCESS {
            return None;
        }
        data.truncate(size as usize);
        Some((kind, data))
    }
}

/// HKEY_CURRENT_USER, cast in a function so no pointer literal sits in a const.
fn hkey_current_user() -> Handle {
    0x8000_0001usize as Handle
}

/// Which taskbar the notification area draws on: `Some(true)` when Windows is in
/// light mode (`SystemUsesLightTheme`).
pub fn light_taskbar() -> Option<bool> {
    let path =
        crate::util::to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let name = crate::util::to_wide("SystemUsesLightTheme");
    unsafe {
        let mut key: Handle = std::ptr::null_mut();
        if RegOpenKeyExW(
            hkey_current_user(),
            path.as_ptr(),
            0,
            KEY_QUERY_VALUE,
            &mut key,
        ) != 0
        {
            return None;
        }
        let mut data: u32 = 0;
        let mut size: u32 = 4;
        let mut kind: u32 = 0;
        let status = RegQueryValueExW(
            key,
            name.as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            &mut data as *mut u32 as *mut u8,
            &mut size,
        );
        RegCloseKey(key);
        if status != 0 || kind != REG_DWORD {
            return None;
        }
        Some(data != 0)
    }
}

// ---- Winsock: Space Station 3.x exposes its device list over local UDP ----

pub const AF_INET: i32 = 2;
pub const SOCK_DGRAM: i32 = 2;
pub const SOL_SOCKET: i32 = 0xFFFF;
pub const SO_RCVTIMEO: i32 = 0x1006;
pub const INVALID_SOCKET: usize = usize::MAX;

/// WSADATA is 408 bytes on 64-bit Windows; only wVersion is inspected.
#[repr(C)]
pub struct WsaData {
    pub wVersion: u16,
    pub wHighVersion: u16,
    pub szDescription: [u8; 257],
    pub szSystemStatus: [u8; 129],
    pub iMaxSockets: u16,
    pub iMaxUdpDg: u16,
    pub lpVendorInfo: *mut u8,
}

#[repr(C)]
pub struct SockaddrIn {
    pub sin_family: i16,
    pub sin_port: u16,
    pub sin_addr: u32,
    pub sin_zero: [u8; 8],
}

#[link(name = "ws2_32")]
unsafe extern "system" {
    pub fn WSAStartup(version: u16, data: *mut WsaData) -> i32;
    pub fn WSACleanup() -> i32;
    pub fn WSAGetLastError() -> i32;
    pub fn socket(family: i32, kind: i32, protocol: i32) -> usize;
    pub fn bind(s: usize, addr: *const SockaddrIn, len: i32) -> i32;
    pub fn sendto(
        s: usize,
        buf: *const u8,
        len: i32,
        flags: i32,
        to: *const SockaddrIn,
        to_len: i32,
    ) -> i32;
    pub fn recvfrom(
        s: usize,
        buf: *mut u8,
        len: i32,
        flags: i32,
        from: *mut SockaddrIn,
        from_len: *mut i32,
    ) -> i32;
    pub fn setsockopt(s: usize, level: i32, name: i32, value: *const u8, len: i32) -> i32;
    pub fn closesocket(s: usize) -> i32;
}
