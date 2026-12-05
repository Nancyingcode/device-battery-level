//! Icon sheets: every style drawn at every notification-area slot size,
//! enlarged so the anti-aliased pixels stay visible.
//!
//! Sheet layout (one file per style):
//!   rows: G703, K02BS, Apex 4; each at 57 %, 35 %, 12 %, 100 %, 0 %, unknown,
//!         charging at 99 % and charging without a percentage
//!   columns: 16, 20, 24, 32, 40 and 48 px slot sizes

use crate::icon::{self, Glyph, PixelImage, Style};
use std::fs::{self, File};
use std::io::{BufWriter, Write};

const SIZES: [i32; 6] = [16, 20, 24, 32, 40, 48];
const STATES: [(Option<u8>, bool); 8] = [
    (Some(57), false),
    (Some(35), false),
    (Some(12), false),
    (Some(100), false),
    (Some(0), false),
    (None, false),
    (Some(99), true),
    (None, true),
];
const GLYPHS: [Glyph; 3] = [Glyph::Mouse, Glyph::Headset, Glyph::Gamepad];
const CELL: i32 = 48;
const PAD: i32 = 6;
const ZOOM: i32 = 4;

/// One sheet in the style selected by `BATTERY_VIEWER_ICON_STYLE`.
pub fn run(path: &str) -> bool {
    sheet(icon::Style::from_env(), path)
}

/// One sheet per style: `style-1-badge.bmp`, `style-2-ring.bmp`,
/// `style-3-capsule.bmp`, `style-4-device.bmp`.
pub fn run_all_styles(dir: &str) -> bool {
    if fs::create_dir_all(dir).is_err() {
        logln!("[preview] cannot create directory {dir}");
        return false;
    }
    let mut ok = true;
    for style in Style::all() {
        let path = format!("{}/{}", dir, style_file_name(style));
        ok = sheet(style, &path) && ok;
    }
    ok
}

pub fn style_file_name(style: Style) -> String {
    format!("style-{}-{}.bmp", style.index() + 1, style.label())
}

fn sheet(style: Style, path: &str) -> bool {
    let rows = (GLYPHS.len() * STATES.len()) as i32;
    let cols = SIZES.len() as i32;
    let width = PAD + cols * (CELL + PAD);
    let height = PAD + rows * (CELL + PAD);
    // QA sheet: use the taskbar's own colour, because the notification area
    // paints these icons on that colour and ink contrast only reads correctly
    // there. Light mode is the fallback, matching the device style's default.
    let background = if crate::win::light_taskbar().unwrap_or(true) {
        0xFFF3_F3F3u32
    } else {
        0xFF20_2020u32
    };
    let mut sheet = vec![background; (width * height) as usize];

    for (glyph_index, glyph) in GLYPHS.iter().enumerate() {
        for (state_index, (percent, charging)) in STATES.iter().enumerate() {
            let row = (glyph_index * STATES.len() + state_index) as i32;
            let top = PAD + row * (CELL + PAD);
            let mut left = PAD;
            for size in SIZES {
                let image = icon::render_styled(style, *glyph, *percent, *charging, size);
                let offset_y = top + (CELL - size) / 2;
                blend_into(&mut sheet, width, height, &image, left, offset_y);
                left += size + PAD;
            }
        }
    }

    let big_w = width * ZOOM;
    let big_h = height * ZOOM;
    let mut big = vec![0u32; (big_w * big_h) as usize];
    for y in 0..big_h {
        for x in 0..big_w {
            big[(y * big_w + x) as usize] = sheet[((y / ZOOM) * width + (x / ZOOM)) as usize];
        }
    }

    if let Some(parent) = std::path::Path::new(path).parent() {
        let _ = fs::create_dir_all(parent);
    }
    match write_bmp(path, big_w, big_h, &big) {
        Ok(()) => {
            logln!(
                "[preview] {} sheet -> {path} ({big_w}x{big_h}; columns {SIZES:?} px at {ZOOM}x; rows G703, K02BS, Apex 4; each 57/35/12/100/0/unknown/charging99/chargingUnknown)",
                style.label()
            );
            true
        }
        Err(error) => {
            logln!("[preview] cannot write {path}: {error}");
            false
        }
    }
}

fn blend_into(sheet: &mut [u32], width: i32, height: i32, image: &PixelImage, ox: i32, oy: i32) {
    for y in 0..image.height {
        let py = oy + y;
        if py < 0 || py >= height {
            continue;
        }
        for x in 0..image.width {
            let px = ox + x;
            if px < 0 || px >= width {
                continue;
            }
            let src = image.pixels[(y * image.width + x) as usize];
            let alpha = (src >> 24) & 0xFF;
            if alpha == 0 {
                continue;
            }
            let index = (py * width + px) as usize;
            let dst = sheet[index];
            let blend = |s: u32, d: u32| -> u32 { (s * alpha + d * (255 - alpha)) / 255 };
            let r = blend((src >> 16) & 0xFF, (dst >> 16) & 0xFF);
            let g = blend((src >> 8) & 0xFF, (dst >> 8) & 0xFF);
            let b = blend(src & 0xFF, dst & 0xFF);
            sheet[index] = 0xFF00_0000 | (r << 16) | (g << 8) | b;
        }
    }
}

fn write_bmp(path: &str, width: i32, height: i32, pixels: &[u32]) -> std::io::Result<()> {
    let row_bytes = (((width * 3) + 3) / 4) * 4;
    let image_bytes = row_bytes * height;
    let file_size = 14 + 40 + image_bytes;
    let mut file = BufWriter::new(File::create(path)?);

    file.write_all(b"BM")?;
    file.write_all(&(file_size as u32).to_le_bytes())?;
    file.write_all(&0u16.to_le_bytes())?;
    file.write_all(&0u16.to_le_bytes())?;
    file.write_all(&54u32.to_le_bytes())?;

    file.write_all(&40u32.to_le_bytes())?;
    file.write_all(&width.to_le_bytes())?;
    file.write_all(&height.to_le_bytes())?;
    file.write_all(&1u16.to_le_bytes())?;
    file.write_all(&24u16.to_le_bytes())?;
    file.write_all(&0u32.to_le_bytes())?;
    file.write_all(&(image_bytes as u32).to_le_bytes())?;
    file.write_all(&2835i32.to_le_bytes())?;
    file.write_all(&2835i32.to_le_bytes())?;
    file.write_all(&0u32.to_le_bytes())?;
    file.write_all(&0u32.to_le_bytes())?;

    let mut row = vec![0u8; row_bytes as usize];
    for y in (0..height).rev() {
        for x in 0..width {
            let value = pixels[(y * width + x) as usize];
            let index = (x * 3) as usize;
            row[index] = (value & 0xFF) as u8;
            row[index + 1] = ((value >> 8) & 0xFF) as u8;
            row[index + 2] = ((value >> 16) & 0xFF) as u8;
        }
        file.write_all(&row)?;
    }
    file.flush()
}
