//! Logitech HID++ client: requests travel as HID output reports
//! (0x10 short / 0x11 long) and replies arrive as input reports, which is how
//! Windows exposes the Lightspeed receiver's vendor collections.

use crate::hid::{InputReader, OutputWriter};
use crate::util;
use std::time::{Duration, Instant};

const DEFAULT_TIMEOUT_MS: u64 = 600;

pub struct Hidpp {
    out: OutputWriter,
    reader: InputReader,
}

impl Hidpp {
    pub fn open(path: &str, in_len: usize, out_len: usize) -> Option<Hidpp> {
        let out = OutputWriter::open(path, out_len)?;
        let reader = InputReader::open(path, in_len)?;
        Some(Hidpp { out, reader })
    }

    /// HID++ 2.0 long request (report 0x11) with an explicit reply timeout.
    pub fn call_to(
        &self,
        dev: u8,
        feature: u8,
        function: u8,
        params: &[u8],
        timeout_ms: u64,
    ) -> Option<Vec<u8>> {
        let mut request = vec![0x11u8, dev, feature, (function << 4) & 0xF0];
        request.extend_from_slice(params);
        if !self.out.send(&request) {
            return None;
        }
        let deadline = Instant::now() + Duration::from_millis(timeout_ms);
        while Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let slice = remaining.as_millis().clamp(1, 80) as u32;
            let data = match self.reader.read(slice) {
                Some(value) => value,
                None => continue,
            };
            if data.len() < 3 {
                continue;
            }
            if data[0] != 0x10 && data[0] != 0x11 {
                logln!("[hidpp] notification {}", util::hex(&data));
                continue;
            }
            if data[2] == 0xFF {
                logln!("[hidpp] error reply {}", util::hex(&data));
                continue;
            }
            if data[1] != dev || data[2] != feature {
                continue;
            }
            let header = if data[0] == 0x11 { 4 } else { 3 };
            if data[0] == 0x11 && data.len() > 3 && (data[3] >> 4) != function {
                continue;
            }
            if data.len() <= header {
                return Some(Vec::new());
            }
            return Some(data[header..].to_vec());
        }
        None
    }

    pub fn call(&self, dev: u8, feature: u8, function: u8, params: &[u8]) -> Option<Vec<u8>> {
        self.call_to(dev, feature, function, params, DEFAULT_TIMEOUT_MS)
    }

    pub fn feature(&self, dev: u8, feature_id: u16) -> Option<u8> {
        let params = [(feature_id >> 8) as u8, (feature_id & 0xFF) as u8];
        let reply = self.call(dev, 0x00, 0x00, &params)?;
        match reply.first().copied() {
            Some(0) | None => None,
            Some(index) => Some(index),
        }
    }

    pub fn device_name(&self, dev: u8) -> Option<String> {
        let feature = self.feature(dev, 0x0005)?;
        let count = self.call(dev, feature, 0x00, &[])?;
        let chunks = *count.first()? as usize;
        let mut name = String::new();
        for index in 0..chunks.min(8) {
            let part = self.call(dev, feature, 0x10, &[index as u8])?;
            let length = (*part.first()? as usize).min(part.len().saturating_sub(1));
            name.push_str(&String::from_utf8_lossy(&part[1..1 + length]));
        }
        Some(name)
    }

    /// HID++ 1.0 short request (report 0x10) for register reads.
    pub fn register(&self, dev: u8, register: u8) -> Option<Vec<u8>> {
        let request = vec![0x10u8, dev, register];
        if !self.out.send(&request) {
            return None;
        }
        let deadline = Instant::now() + Duration::from_millis(DEFAULT_TIMEOUT_MS);
        while Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let slice = remaining.as_millis().clamp(1, 80) as u32;
            let data = match self.reader.read(slice) {
                Some(value) => value,
                None => continue,
            };
            if data.len() < 3 {
                continue;
            }
            if data[0] != 0x10 && data[0] != 0x11 {
                continue;
            }
            if data[2] == 0xFF {
                continue;
            }
            if data[1] != dev || data[2] != register {
                continue;
            }
            if data.len() <= 3 {
                return Some(Vec::new());
            }
            return Some(data[3..].to_vec());
        }
        None
    }
}
