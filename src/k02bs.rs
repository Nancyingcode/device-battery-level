//! XIBERIA K02BS (10D6:4801) vendor-collection diagnostics: `k02bs-scan`.
//!
//! The headset exposes one HID interface with four collections (usage pages
//! 0x000C, 0x000B, 0xFF90 and 0xFF82). This module records what the device is
//! willing to tell a standard HID client: per-interface caps, the raw report
//! descriptor and its parsed report-id layout, feature-report replies, and
//! spontaneous input reports.
//!
//! Writing to a vendor collection is opt-in (`K02BS_SCAN_WRITE=1`): one blind
//! 64-byte frame already knocked the headset off the USB bus, so a scan must
//! never do that as a side effect. No percentage is ever invented.

use crate::battery::{K02BS_PID, XIBERIA_VID};
use crate::hid::{self, HidDevice, InputReader, OutputWriter};
use crate::util;
use crate::win;

/// How long one collection is watched for a spontaneous input report.
const PASSIVE_MS: u32 = 2000;
/// How long every collection is polled for a reply after one query frame.
const REPLY_MS: u32 = 200;
/// Highest report id tried when the descriptor cannot name one: ids are one byte,
/// so this covers every id a descriptor could declare.
const REPORT_ID_LIMIT: u8 = 0xFF;
/// Vendor writes stay off unless this variable is exactly "1".
const WRITE_ENV: &str = "K02BS_SCAN_WRITE";
/// ERROR_DEVICE_NOT_CONNECTED: the device left the bus between two writes.
const ERROR_DEVICE_NOT_CONNECTED: u32 = 1167;
/// ERROR_FILE_NOT_FOUND: an interface path vanished after a re-enumeration.
const ERROR_FILE_NOT_FOUND: u32 = 2;

fn writes_enabled() -> bool {
    std::env::var(WRITE_ENV)
        .map(|value| value == "1")
        .unwrap_or(false)
}

fn device_present() -> bool {
    hid::enumerate()
        .iter()
        .any(|path| path.vid == XIBERIA_VID && path.pid == K02BS_PID)
}

/// Legacy opt-in experiment frames. Their meaning on K02BS is unknown; they
/// must never be used by normal battery polling.
const CANDIDATE_FRAMES: [&[u8]; 12] = [
    &[0x01],
    &[0x02],
    &[0x03],
    &[0x04],
    &[0x05],
    &[0x0A],
    &[0x00, 0x01],
    &[0x00, 0x03],
    &[0x00, 0x04],
    &[0x01, 0x00],
    &[0x02, 0x01],
    &[0x80, 0x01],
];

struct VendorCollection {
    path: String,
    usage_page: u16,
    in_len: usize,
    out_len: usize,
    layout: hid::ReportLayout,
}

fn dump_hex(label: &str, bytes: &[u8]) {
    if bytes.is_empty() {
        logln!("[k02bs]   {label}: (空)");
        return;
    }
    for (row, chunk) in bytes.chunks(32).enumerate() {
        logln!("[k02bs]   {label}[{:04X}] {}", row * 32, util::hex(chunk));
    }
}

fn summary(reports: &[hid::ReportInfo]) -> String {
    if reports.is_empty() {
        return String::from("无");
    }
    let mut text = String::new();
    for info in reports {
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(&format!("id={:#04X}/{}B", info.id, info.bytes));
    }
    text
}

/// Feature and input GET_REPORT requests are separate read paths; a missing
/// feature report does not rule out a device implementing GET_REPORT(INPUT).
fn query_features(device: &HidDevice, layout: &hid::ReportLayout, descriptor_known: bool) -> usize {
    if device.caps.FeatureReportByteLength == 0 {
        logln!("[k02bs]   feature: HID caps 未声明 Feature Report");
        return 0;
    }
    if layout.feature.is_empty() {
        if descriptor_known {
            logln!("[k02bs]   feature: 描述符里没有 Feature Report");
        } else {
            logln!("[k02bs]   feature: 描述符没取到，无法判断有没有 Feature Report");
        }
        return 0;
    }
    let mut hits = 0usize;
    for info in &layout.feature {
        let mut buffer = vec![0u8; info.bytes.max(2)];
        if info.id != 0 {
            buffer[0] = info.id;
        }
        if device.get_feature(&mut buffer) {
            hits += 1;
            logln!(
                "[k02bs]   feature id={:#04X} 应答 {}",
                info.id,
                util::hex(&buffer)
            );
        } else {
            let err = unsafe { win::GetLastError() };
            logln!("[k02bs]   feature id={:#04X} 无应答 err={err}", info.id);
        }
    }
    hits
}

fn query_inputs(device: &HidDevice) -> usize {
    let len = device.caps.InputReportByteLength as usize;
    if len == 0 {
        return 0;
    }
    let mut ids: Vec<u8> = device
        .value_caps(hid::HIDP_INPUT)
        .iter()
        .map(|caps| caps.ReportID)
        .chain(
            device
                .button_caps(hid::HIDP_INPUT)
                .iter()
                .map(|caps| caps.ReportID),
        )
        .collect();
    ids.sort_unstable();
    ids.dedup();
    let mut hits = 0;
    for id in ids {
        let mut buffer = vec![0u8; len];
        buffer[0] = id;
        if device.get_input_report(&mut buffer) {
            if buffer[0] != id {
                logln!(
                    "[k02bs]   GET_REPORT(INPUT) id={id:#04X} 返回的 report id 不匹配，丢弃 {}",
                    util::hex(&buffer)
                );
                continue;
            }
            hits += 1;
            logln!(
                "[k02bs]   GET_REPORT(INPUT) id={id:#04X} 返回 {}（原始数据，尚未验证含义）",
                util::hex(&buffer)
            );
        } else {
            let err = unsafe { win::GetLastError() };
            logln!("[k02bs]   GET_REPORT(INPUT) id={id:#04X} 失败 err={err}");
        }
    }
    hits
}

fn send_frame(writer: &OutputWriter, buffer: &[u8]) -> Result<(), u32> {
    if writer.send(buffer) {
        return Ok(());
    }
    let err = unsafe { win::GetLastError() };
    if err == win::ERROR_INVALID_PARAMETER && writer.set_output_report(buffer) {
        return Ok(());
    }
    Err(err)
}

fn write_frame(
    writer: &OutputWriter,
    report_id: u8,
    sizes: [usize; 2],
    frame: &[u8],
) -> Result<usize, u32> {
    let mut last = win::ERROR_INVALID_PARAMETER;
    for size in sizes {
        if size < 2 {
            continue;
        }
        let mut buffer = vec![0u8; size];
        let mut base = 0usize;
        if report_id != 0 {
            buffer[0] = report_id;
            base = 1;
        }
        for (index, byte) in frame.iter().enumerate() {
            if base + index < buffer.len() {
                buffer[base + index] = *byte;
            }
        }
        match send_frame(writer, &buffer) {
            Ok(()) => return Ok(size),
            Err(err) => last = err,
        }
    }
    Err(last)
}

/// hidclass rejects a write whose leading byte is not a report id its descriptor
/// declares, and reports that as ERROR_INVALID_PARAMETER. When the descriptor is
/// unavailable the accepted id is found by writing an all-zero payload per id: a
/// rejection proves only that the id is undeclared, never that the device is
/// silent.
fn discover_output_ids(path: &str, out_len: usize) -> Vec<(u8, usize)> {
    let Some(writer) = OutputWriter::open(path, out_len) else {
        let err = unsafe { win::GetLastError() };
        logln!("[k02bs]   试写通道打开失败 err={err}");
        return Vec::new();
    };
    let mut accepted = Vec::new();
    let mut rejected = 0usize;
    let mut other: Vec<(u8, u32)> = Vec::new();
    for id in 0u8..=REPORT_ID_LIMIT {
        let mut buffer = vec![0u8; out_len];
        if id != 0 {
            buffer[0] = id;
        }
        match send_frame(&writer, &buffer) {
            Ok(()) => {
                logln!("[k02bs]   试写接受 report id={id:#04X}（{out_len}B 全零载荷）");
                accepted.push((id, out_len));
            }
            Err(err) if err == win::ERROR_INVALID_PARAMETER => rejected += 1,
            Err(err) => other.push((id, err)),
        }
    }
    logln!(
        "[k02bs]   试写汇总 0x00..=0x{REPORT_ID_LIMIT:02X}：接受 {} 个，被拒(87) {rejected} 个，其它错误 {} 个",
        accepted.len(),
        other.len()
    );
    for (id, err) in other.iter().take(10) {
        logln!("[k02bs]     其它错误 report id={id:#04X} err={err}");
    }
    if accepted.is_empty() {
        logln!("[k02bs]   没有任何 report id 被 hidclass 接受，输出报文没有发出去");
    }
    accepted
}

fn candidate_ids(collection: &VendorCollection) -> Vec<(u8, usize)> {
    let declared: Vec<(u8, usize)> = collection
        .layout
        .output
        .iter()
        .map(|info| (info.id, info.bytes))
        .collect();
    if !declared.is_empty() {
        logln!(
            "[k02bs] 描述符声明了 {} 个输出 report id，按它发送",
            declared.len()
        );
        return declared;
    }
    discover_output_ids(&collection.path, collection.out_len)
}

fn dump_caps(device: &HidDevice) {
    for (label, report_type) in [
        ("input", hid::HIDP_INPUT),
        ("output", hid::HIDP_OUTPUT),
        ("feature", hid::HIDP_FEATURE),
    ] {
        let values = device.value_caps(report_type);
        let buttons = device.button_caps(report_type);
        logln!(
            "[k02bs]   {label}: value caps {}, button caps {}",
            values.len(),
            buttons.len()
        );
        for caps in &values {
            let (min, max) = caps.usage_range();
            logln!(
                "[k02bs]     value id={:#04X} usage_page={:#06X} usage={:#06X}..{:#06X} bit_size={} count={} logical={}..{} absolute={}",
                caps.ReportID,
                caps.UsagePage,
                min,
                max,
                caps.BitSize,
                caps.ReportCount,
                caps.LogicalMin,
                caps.LogicalMax,
                caps.IsAbsolute
            );
        }
        for caps in &buttons {
            let (min, max) = caps.usage_range();
            logln!(
                "[k02bs]     button id={:#04X} usage_page={:#06X} usage={:#06X}..{:#06X} count={} absolute={}",
                caps.ReportID,
                caps.UsagePage,
                min,
                max,
                caps.ReportCount,
                caps.IsAbsolute
            );
        }
    }
}

/// `k02bs-caps`: what the device declares, read through HidP_GetValueCaps and
/// HidP_GetButtonCaps. hidclass computes both from the report descriptor it
/// already parsed, so they hold even where reading the raw descriptor fails.
/// Read-only: no report is ever written here.
pub fn caps_dump() {
    logln!("===== K02BS 10D6:4801 capability dump =====");
    let mut found = 0usize;
    for path in hid::enumerate() {
        if path.vid != XIBERIA_VID || path.pid != K02BS_PID {
            continue;
        }
        let Some(device) = HidDevice::open(&path.path) else {
            let err = unsafe { win::GetLastError() };
            logln!("[k02bs] 接口打开失败 {} err={err}", path.path);
            continue;
        };
        found += 1;
        logln!(
            "[k02bs] 集合 col={:?} usage_page=0x{:04X} usage=0x{:04X} in/out/feature={}/{}/{}",
            path.col,
            device.caps.UsagePage,
            device.caps.Usage,
            device.caps.InputReportByteLength,
            device.caps.OutputReportByteLength,
            device.caps.FeatureReportByteLength
        );
        dump_caps(&device);
    }
    logln!("===== K02BS capability dump 结束：{found} 个集合 =====");
}

/// Legacy opt-in experiment commands, not verified battery queries. Device
/// presence after a write does not establish that the command is harmless.
const QUERY_COMMANDS: [u8; 12] = [
    0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x10, 0x20, 0x30, 0xF0, 0xF1, 0xFF,
];

/// Restrict legacy candidate queries to reports with parseable output values.
/// Constant output fields do not appear in value caps, so an empty list must
/// not be taken as proof that the collection has no output report.
fn writable_vendor_collection() -> Option<(String, usize, usize, u8)> {
    for path in hid::enumerate() {
        if path.vid != XIBERIA_VID || path.pid != K02BS_PID {
            continue;
        }
        let Some(device) = HidDevice::open(&path.path) else {
            continue;
        };
        let usage_page = device.caps.UsagePage;
        let in_len = device.caps.InputReportByteLength as usize;
        let out_len = device.caps.OutputReportByteLength as usize;
        if usage_page < 0xFF00 || in_len < 2 || out_len < 2 {
            continue;
        }
        let declared: Vec<u8> = device
            .value_caps(hid::HIDP_OUTPUT)
            .iter()
            .filter(|caps| caps.ReportID != 0)
            .map(|caps| caps.ReportID)
            .collect();
        if declared.is_empty() {
            logln!(
                "[k02bs] usage_page=0x{usage_page:04X} 没有可解析的输出值字段，跳过候选查询（不能据此断言没有输出报文）"
            );
            continue;
        }
        drop(device);
        let id = declared[0];
        logln!(
            "[k02bs] usage_page=0x{usage_page:04X} 声明输出 report id={id:#04X}，长度 in/out={in_len}/{out_len}"
        );
        return Some((path.path.clone(), in_len, out_len, id));
    }
    None
}

/// `k02bs-query`: ask the device over the single vendor write path it declares.
/// Writes stay off unless K02BS_SCAN_WRITE=1; each frame is followed by a read on
/// the same collection and by a liveness check, and a device that leaves the bus
/// ends the run immediately.
pub fn query() {
    let write_enabled = writes_enabled();
    logln!("===== K02BS 10D6:4801 vendor query =====");
    let Some((path, in_len, out_len, report_id)) = writable_vendor_collection() else {
        logln!("[k02bs] 没有找到声明了输出报文的厂商集合，无法查询");
        logln!("===== K02BS query 结束 =====");
        return;
    };
    if !write_enabled {
        logln!(
            "[k02bs] 未启用写入：{WRITE_ENV} 不等于 1，只报告目标通道，不发送任何帧（设为 1 才会查询）"
        );
        logln!("===== K02BS query 结束（只读，未发送）=====");
        return;
    }
    let Some(reader) = InputReader::open(&path, in_len) else {
        let err = unsafe { win::GetLastError() };
        logln!("[k02bs] 输入通道打开失败 err={err}，不发帧");
        return;
    };
    let Some(writer) = OutputWriter::open(&path, out_len) else {
        let err = unsafe { win::GetLastError() };
        logln!("[k02bs] 输出通道打开失败 err={err}");
        return;
    };

    let mut sent = 0usize;
    let mut replies = 0usize;
    let mut lost = false;

    for command in QUERY_COMMANDS {
        let mut buffer = vec![0u8; out_len];
        buffer[0] = report_id;
        buffer[1] = command;
        match send_frame(&writer, &buffer) {
            Ok(()) => {
                sent += 1;
                logln!("[k02bs] 已发送 id={report_id:#04X} cmd={command:#04X}");
            }
            Err(err) => {
                logln!("[k02bs] 写入失败 cmd={command:#04X} err={err}");
                if err == ERROR_DEVICE_NOT_CONNECTED {
                    lost = true;
                    logln!("[k02bs] 设备在写入后从 USB 上掉线，立刻停止");
                    break;
                }
                continue;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(120));
        match reader.read(300) {
            Some(reply) => {
                replies += 1;
                logln!("[k02bs]   应答 cmd={command:#04X} <- {}", util::hex(&reply));
            }
            None => logln!("[k02bs]   无应答 cmd={command:#04X}"),
        }
        if !device_present() {
            lost = true;
            logln!("[k02bs] 设备已离开总线，立刻停止");
            break;
        }
    }

    logln!("===== K02BS query 结束：已发送 {sent} 条，应答 {replies} 条 =====");
    if lost {
        logln!("[k02bs] 结论：写入让设备掉线；这条通道不接受这些帧，不再继续尝试。");
    } else if sent == 0 {
        logln!("[k02bs] 结论：一条都没发出去，这次查询对协议没有证明力。");
    } else if replies == 0 {
        logln!("[k02bs] 结论：帧已按设备声明的输出 id 发出，设备没有任何应答；这支持「必须知道确切命令字才能问出电量」。");
    } else {
        logln!("[k02bs] 结论：设备有应答，字节见上；按报文找 0-100 的百分比或 2800-4600 的 16 位电压。");
    }
}

pub fn scan() {
    let write_enabled = writes_enabled();
    logln!("===== K02BS 10D6:4801 vendor scan =====");
    logln!(
        "[k02bs] 模式：{}（厂商集合写入只在 {WRITE_ENV}=1 时进行）",
        if write_enabled {
            "诊断 + 候选帧"
        } else {
            "只读诊断"
        }
    );
    let mut collections: Vec<VendorCollection> = Vec::new();
    let mut feature_hits = 0usize;
    let mut input_hits = 0usize;

    for path in hid::enumerate() {
        if path.vid != XIBERIA_VID || path.pid != K02BS_PID {
            continue;
        }
        let Some(device) = HidDevice::open(&path.path) else {
            let err = unsafe { win::GetLastError() };
            logln!("[k02bs] 接口打开失败 {} err={err}", path.path);
            continue;
        };
        let usage_page = device.caps.UsagePage;
        let in_len = device.caps.InputReportByteLength as usize;
        let out_len = device.caps.OutputReportByteLength as usize;
        let feature_len = device.caps.FeatureReportByteLength as usize;
        let descriptor = device.report_descriptor();
        let descriptor_known = !descriptor.is_empty();
        let layout = hid::parse_report_descriptor(&descriptor);
        logln!(
            "[k02bs] 接口 mi={:?} col={:?} usage_page=0x{usage_page:04X} in/out/feature={in_len}/{out_len}/{feature_len} 描述符 {}B 产品=[{}]",
            path.mi,
            path.col,
            descriptor.len(),
            device.product.as_str()
        );
        if descriptor_known {
            logln!(
                "[k02bs]   布局 input: {} | output: {} | feature: {}",
                summary(&layout.input),
                summary(&layout.output),
                summary(&layout.feature)
            );
        } else {
            logln!("[k02bs]   原始报告描述符不可用，不能据此判断报文布局（解析能力见 k02bs-caps）");
        }
        dump_hex("descriptor", &descriptor);
        feature_hits += query_features(&device, &layout, descriptor_known);
        input_hits += query_inputs(&device);
        collections.push(VendorCollection {
            path: path.path.clone(),
            usage_page,
            in_len,
            out_len,
            layout,
        });
    }

    if collections.is_empty() {
        logln!("[k02bs] 未发现 10D6:4801 的 HID 接口（设备可能未连接）");
        logln!("===== K02BS scan 结束 =====");
        return;
    }

    let mut readers: Vec<(String, InputReader)> = Vec::new();
    for collection in &collections {
        if collection.in_len < 2 {
            continue;
        }
        match InputReader::open(&collection.path, collection.in_len) {
            Some(reader) => readers.push((collection.path.clone(), reader)),
            None => {
                let err = unsafe { win::GetLastError() };
                logln!(
                    "[k02bs] 输入通道打开失败 usage_page=0x{:04X} err={err}",
                    collection.usage_page
                );
            }
        }
    }

    // Spontaneous reports: the device may push the level only on change, so an
    // idle window proves nothing on its own, but it is cheap evidence.
    let mut passive = 0usize;
    for (path, reader) in &readers {
        match reader.read(PASSIVE_MS) {
            Some(report) => {
                passive += 1;
                logln!("[k02bs] 被动报文 <- {path}");
                logln!("[k02bs]   {}", util::hex(&report));
            }
            None => logln!("[k02bs] 被动监听 {PASSIVE_MS} ms 无报文 <- {path}"),
        }
    }

    if !write_enabled {
        logln!(
            "[k02bs] 未启用写入：输出 report id 试写与候选帧全部跳过（被动报文 {passive} 条，feature 应答 {feature_hits} 条，有效 input GET_REPORT 返回 {input_hits} 条）"
        );
        logln!(
            "[k02bs] 依据：早前用 report id 0x55 发出一条全零候选帧后，设备以 err={ERROR_DEVICE_NOT_CONNECTED} 掉线并重新枚举，因此盲发默认关闭。"
        );
        logln!("===== K02BS scan 结束（只读）=====");
        return;
    }

    let mut sent = 0usize;
    let mut rejected = 0usize;
    let mut replies = 0usize;
    let mut lost = false;

    'collections: for collection in &collections {
        if collection.usage_page < 0xFF00 {
            logln!(
                "[k02bs] usage_page=0x{:04X} 是标准集合，跳过写入（{WRITE_ENV} 只作用于厂商集合）",
                collection.usage_page
            );
            continue;
        }
        if collection.out_len < 2 {
            logln!(
                "[k02bs] usage_page=0x{:04X} 没有输出报文，跳过候选帧",
                collection.usage_page
            );
            continue;
        }
        let ids = candidate_ids(collection);
        if ids.is_empty() {
            logln!(
                "[k02bs] usage_page=0x{:04X} 没有找到被接受的输出 report id，候选帧没有发出去（这不等于设备沉默）",
                collection.usage_page
            );
            continue;
        }
        let Some(writer) = OutputWriter::open(&collection.path, collection.out_len) else {
            let err = unsafe { win::GetLastError() };
            if err == ERROR_FILE_NOT_FOUND || err == ERROR_DEVICE_NOT_CONNECTED {
                lost = true;
                logln!(
                    "[k02bs] 输出通道打开失败 usage_page=0x{:04X} err={err}（该接口已不在总线上）",
                    collection.usage_page
                );
            } else {
                logln!(
                    "[k02bs] 输出通道打开失败 usage_page=0x{:04X} err={err}",
                    collection.usage_page
                );
            }
            continue;
        };
        for (report_id, size) in ids.into_iter().take(2) {
            logln!(
                "[k02bs] 候选帧 -> usage_page=0x{:04X} report id={report_id:#04X} {size}B",
                collection.usage_page
            );
            let sizes = if size == collection.out_len {
                [collection.out_len, collection.out_len]
            } else {
                [size, collection.out_len]
            };
            for frame in CANDIDATE_FRAMES {
                match write_frame(&writer, report_id, sizes, frame) {
                    Ok(written) => {
                        sent += 1;
                        logln!("[k02bs]   已发送 {}（{written}B）", util::hex(frame));
                        for (path, reader) in &readers {
                            if let Some(report) = reader.read(REPLY_MS) {
                                replies += 1;
                                logln!("[k02bs]     应答 <- {path}");
                                logln!("[k02bs]       {}", util::hex(&report));
                            }
                        }
                    }
                    Err(err) => {
                        rejected += 1;
                        logln!("[k02bs]   写入失败 {} err={err}", util::hex(frame));
                        if err == ERROR_DEVICE_NOT_CONNECTED {
                            lost = true;
                            logln!("[k02bs]   设备在写入后从 USB 上掉线，停止后续写入");
                            break 'collections;
                        }
                    }
                }
            }
        }
    }

    logln!(
        "===== K02BS scan 结束：被动报文 {passive} 条，已发送候选帧 {sent} 条，写入被拒 {rejected} 条，应答 {replies} 条，feature 应答 {feature_hits} 条 ====="
    );

    if lost {
        logln!(
            "[k02bs] 结论：写入把设备从 USB 上打掉了（err={ERROR_DEVICE_NOT_CONNECTED}）；此刻设备{}。盲发厂商帧既不安全也拿不到数据，这条路已关掉。",
            if device_present() {
                "已重新枚举回来"
            } else {
                "还没回来，请重新插拔"
            }
        );
        logln!("[k02bs] 要继续只能抓包：在官方软件查询电量时用 USBPcap 记录控制传输，再据此写出正确的查询帧。");
    } else if replies > 0 || feature_hits > 0 {
        logln!("[k02bs] 结论：设备有应答，字节见上；下一步按报文定位电量字段（0-100 的百分比或 16 位电压）。");
    } else if sent == 0 {
        logln!("[k02bs] 结论：候选帧一条都没发出去，这次扫描对「设备是否应答」没有证明力；先解决输出报文格式（report id 与长度），不能据此宣称 K02BS 不可读。");
    } else if passive == 0 {
        logln!("[k02bs] 结论：候选帧已按 hidclass 接受的 report id 发出，设备在被动与应答两侧都保持沉默且没有掉线；这支持「标准 HID 通道读不到电量」，继续只能靠私有协议 + 抓包。");
    }
}
