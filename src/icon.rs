//! Smooth, anti-aliased notification-area icons.
//!
//! The icon is drawn at exactly the slot size the notification area reports
//! (`GetSystemMetrics(SM_CXSMICON)` under Per-Monitor V2 DPI awareness: 16 px
//! at 100 %, 24 px at 150 %, 32 px at 200 %). Every primitive is rasterised at
//! 4x4 samples per pixel and box-filtered down, which is what makes the edges
//! round; the previous renderer wrote hard pixels, so circles broke into dots
//! and two digits merged into one blob.
//!
//! Four visual styles, selected with `BATTERY_VIEWER_ICON_STYLE`:
//!   badge    filled rounded badge — squircle for the mouse, circle for the
//!            headset — with the percentage knocked out in white
//!   ring     outline gauge with a round-capped arc — circle for the headset,
//!            rounded-square perimeter for the mouse — percentage inside
//!   capsule  rounded battery capsule filling horizontally (mouse) or
//!            vertically (headset); the fill length is the level
//!   device   mouse body and headset cups fill from the bottom with the level;
//!            outlines and status colours follow the taskbar theme

use crate::win;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr;

const SM_CXSMICON: i32 = 49;
pub const MIN_ICON_SIZE: i32 = 16;
pub const MAX_ICON_SIZE: i32 = 48;
/// 4x4 samples per device pixel: 16 coverage steps, enough for smooth arcs.
const SUPERSAMPLE: i32 = 4;
pub const STYLE_ENV: &str = "BATTERY_VIEWER_ICON_STYLE";

type Rgb = (u8, u8, u8);

#[link(name = "user32")]
unsafe extern "system" {
    fn GetSystemMetrics(index: i32) -> i32;
}

pub fn system_icon_size() -> i32 {
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) };
    if size <= 0 {
        16
    } else {
        size.clamp(MIN_ICON_SIZE, MAX_ICON_SIZE)
    }
}

pub fn tray_icon_size() -> i32 {
    system_icon_size()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Badge,
    Ring,
    Capsule,
    Device,
}

impl Style {
    pub fn from_env() -> Style {
        let raw = std::env::var(STYLE_ENV).unwrap_or_default();
        match raw.trim().to_ascii_lowercase().as_str() {
            "badge" => Style::Badge,
            "ring" => Style::Ring,
            "capsule" => Style::Capsule,
            // Unset (or unrecognised) selects the uploaded device-outline
            // artwork, so a plain launch already shows the requested design in
            // the notification area instead of an unrelated fallback.
            _ => Style::Device,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Style::Badge => "badge",
            Style::Ring => "ring",
            Style::Capsule => "capsule",
            Style::Device => "device",
        }
    }

    pub fn index(self) -> u32 {
        match self {
            Style::Badge => 0,
            Style::Ring => 1,
            Style::Capsule => 2,
            Style::Device => 3,
        }
    }

    pub fn all() -> [Style; 4] {
        [Style::Badge, Style::Ring, Style::Capsule, Style::Device]
    }
}

/// Device family: each device has a distinct silhouette in the tray.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Glyph {
    Mouse,
    Headset,
    Gamepad,
}

pub struct PixelImage {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
}

#[derive(Clone, Copy)]
struct Paint {
    r: f32,
    g: f32,
    b: f32,
    a: f32,
}

impl Paint {
    const CLEAR: Paint = Paint {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    };

    fn solid(rgb: Rgb, alpha: f32) -> Paint {
        Paint {
            r: rgb.0 as f32,
            g: rgb.1 as f32,
            b: rgb.2 as f32,
            a: alpha.clamp(0.0, 1.0),
        }
    }

    fn white() -> Paint {
        Paint {
            r: 255.0,
            g: 255.0,
            b: 255.0,
            a: 1.0,
        }
    }
}

/// Supersampled canvas; every primitive paints straight-alpha samples, then
/// `to_image` box-filters them into the final 32 bpp icon.
struct Raster {
    w: i32,
    h: i32,
    ss: i32,
    buf: Vec<Paint>,
}

impl Raster {
    fn new(w: i32, h: i32) -> Raster {
        let ss = SUPERSAMPLE;
        Raster {
            w,
            h,
            ss,
            buf: vec![Paint::CLEAR; (w * ss * h * ss) as usize],
        }
    }

    fn paint<F>(&mut self, paint: Paint, inside: F)
    where
        F: Fn(f32, f32) -> bool,
    {
        let sw = self.w * self.ss;
        let sh = self.h * self.ss;
        for y in 0..sh {
            for x in 0..sw {
                let px = (x as f32 + 0.5) / self.ss as f32;
                let py = (y as f32 + 0.5) / self.ss as f32;
                if inside(px, py) {
                    self.buf[(y * sw + x) as usize] = paint;
                }
            }
        }
    }

    fn to_image(&self) -> PixelImage {
        let sw = self.w * self.ss;
        let samples = (self.ss * self.ss) as f32;
        let mut pixels = vec![0u32; (self.w * self.h) as usize];
        for y in 0..self.h {
            for x in 0..self.w {
                let mut pr = 0.0f32;
                let mut pg = 0.0f32;
                let mut pb = 0.0f32;
                let mut pa = 0.0f32;
                for sy in 0..self.ss {
                    for sx in 0..self.ss {
                        let index = ((y * self.ss + sy) * sw + (x * self.ss + sx)) as usize;
                        let paint = self.buf[index];
                        pr += paint.r * paint.a;
                        pg += paint.g * paint.a;
                        pb += paint.b * paint.a;
                        pa += paint.a;
                    }
                }
                let (r, g, b) = if pa > 0.0 {
                    (pr / pa, pg / pa, pb / pa)
                } else {
                    (0.0, 0.0, 0.0)
                };
                let alpha = (pa / samples * 255.0).round().clamp(0.0, 255.0) as u32;
                let red = r.round().clamp(0.0, 255.0) as u32;
                let green = g.round().clamp(0.0, 255.0) as u32;
                let blue = b.round().clamp(0.0, 255.0) as u32;
                pixels[(y * self.w + x) as usize] =
                    (alpha << 24) | (red << 16) | (green << 8) | blue;
            }
        }
        PixelImage {
            width: self.w,
            height: self.h,
            pixels,
        }
    }
}

fn disc(cx: f32, cy: f32, radius: f32) -> impl Fn(f32, f32) -> bool {
    move |x, y| {
        let dx = x - cx;
        let dy = y - cy;
        dx * dx + dy * dy <= radius * radius
    }
}

fn annulus(cx: f32, cy: f32, outer: f32, inner: f32) -> impl Fn(f32, f32) -> bool {
    move |x, y| {
        let dx = x - cx;
        let dy = y - cy;
        let d2 = dx * dx + dy * dy;
        d2 <= outer * outer && d2 >= inner * inner
    }
}

fn round_rect(x0: f32, y0: f32, x1: f32, y1: f32, radius: f32) -> impl Fn(f32, f32) -> bool {
    let r = radius
        .min((x1 - x0).abs() * 0.5)
        .min((y1 - y0).abs() * 0.5)
        .max(0.0);
    move |x, y| {
        if x < x0 || x > x1 || y < y0 || y > y1 {
            return false;
        }
        let nx = x.clamp(x0 + r, x1 - r);
        let ny = y.clamp(y0 + r, y1 - r);
        let dx = x - nx;
        let dy = y - ny;
        dx * dx + dy * dy <= r * r
    }
}

/// Signed distance to a rounded rectangle centred at (cx, cy); negative inside.
fn rounded_box_sdf(x: f32, y: f32, cx: f32, cy: f32, hx: f32, hy: f32, radius: f32) -> f32 {
    let qx = (x - cx).abs() - hx + radius;
    let qy = (y - cy).abs() - hy + radius;
    let ax = qx.max(0.0);
    let ay = qy.max(0.0);
    (ax * ax + ay * ay).sqrt() + qx.max(qy).min(0.0) - radius
}

/// Stroke centred on a rounded rectangle's boundary — exactly what an SVG
/// `rect` with `fill="none"` plus a stroke paints. The uploaded device artwork
/// is built from such rects, so the raster needs the same outline primitive.
fn round_rect_outline(
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    radius: f32,
    thickness: f32,
) -> impl Fn(f32, f32) -> bool {
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let hx = ((x1 - x0) * 0.5).abs();
    let hy = ((y1 - y0) * 0.5).abs();
    let r = radius.min(hx).min(hy).max(0.0);
    let half = (thickness * 0.5).max(0.05);
    move |x, y| {
        if (x - cx).abs() > hx + half || (y - cy).abs() > hy + half {
            return false;
        }
        rounded_box_sdf(x, y, cx, cy, hx, hy, r).abs() <= half
    }
}

fn stroke_segment(ax: f32, ay: f32, bx: f32, by: f32, thickness: f32) -> impl Fn(f32, f32) -> bool {
    let half = thickness * 0.5;
    move |x, y| {
        let vx = bx - ax;
        let vy = by - ay;
        let len2 = vx * vx + vy * vy;
        let t = if len2 <= 1e-6 {
            0.0
        } else {
            (((x - ax) * vx + (y - ay) * vy) / len2).clamp(0.0, 1.0)
        };
        let px = ax + vx * t;
        let py = ay + vy * t;
        let dx = x - px;
        let dy = y - py;
        dx * dx + dy * dy <= half * half
    }
}

fn stroke_arc(
    cx: f32,
    cy: f32,
    radius: f32,
    thickness: f32,
    start_deg: f32,
    sweep_deg: f32,
) -> impl Fn(f32, f32) -> bool {
    let half = thickness * 0.5;
    let full = sweep_deg.abs() >= 359.9;
    let (start_deg, sweep_deg) = if sweep_deg < 0.0 {
        (start_deg + sweep_deg, -sweep_deg)
    } else {
        (start_deg, sweep_deg)
    };
    let start = start_deg.to_radians();
    let sweep = sweep_deg.to_radians();
    let tau = std::f32::consts::TAU;
    let cap_a = (cx + radius * start.cos(), cy + radius * start.sin());
    let cap_b = (
        cx + radius * (start + sweep).cos(),
        cy + radius * (start + sweep).sin(),
    );
    move |x, y| {
        let dx = x - cx;
        let dy = y - cy;
        let distance = (dx * dx + dy * dy).sqrt();
        if (distance - radius).abs() <= half {
            if full {
                return true;
            }
            let mut angle = dy.atan2(dx) - start;
            while angle < 0.0 {
                angle += tau;
            }
            if angle <= sweep {
                return true;
            }
        }
        for (px, py) in [cap_a, cap_b] {
            let ex = x - px;
            let ey = y - py;
            if ex * ex + ey * ey <= half * half {
                return true;
            }
        }
        false
    }
}

fn rounded_rect_sdf(x: f32, y: f32, cx: f32, cy: f32, half_extent: f32, radius: f32) -> f32 {
    let qx = (x - cx).abs() - half_extent + radius;
    let qy = (y - cy).abs() - half_extent + radius;
    let ax = qx.max(0.0);
    let ay = qy.max(0.0);
    (ax * ax + ay * ay).sqrt() + qx.max(qy).min(0.0) - radius
}

/// Round-capped stroke that follows a rounded-square boundary, clipped to an
/// angular range so it can act as a perimeter gauge.
fn stroke_round_boundary(
    cx: f32,
    cy: f32,
    half_extent: f32,
    corner: f32,
    thickness: f32,
    start_deg: f32,
    sweep_deg: f32,
) -> impl Fn(f32, f32) -> bool {
    let half_stroke = thickness * 0.5;
    let full = sweep_deg >= 359.9;
    let start = start_deg.to_radians();
    let sweep = sweep_deg.to_radians();
    let tau = std::f32::consts::TAU;
    move |x, y| {
        let sdf = rounded_rect_sdf(x, y, cx, cy, half_extent, corner);
        if sdf.abs() > half_stroke {
            return false;
        }
        if full {
            return true;
        }
        let mut angle = (y - cy).atan2(x - cx) - start;
        while angle < 0.0 {
            angle += tau;
        }
        angle <= sweep
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tone {
    Good,
    Fair,
    Low,
    Unknown,
}

fn tone_of(percent: Option<u8>) -> Tone {
    match percent {
        Some(value) if value >= 50 => Tone::Good,
        Some(value) if value >= 20 => Tone::Fair,
        Some(_) => Tone::Low,
        None => Tone::Unknown,
    }
}

fn tone_color(tone: Tone) -> Rgb {
    match tone {
        Tone::Good => (0x35, 0xC7, 0x59),
        Tone::Fair => (0xFF, 0xB4, 0x2E),
        Tone::Low => (0xFF, 0x5D, 0x5D),
        Tone::Unknown => (0x9E, 0x9E, 0x9E),
    }
}

/// Seven-segment masks in the order a b c d e f g.
const SEGMENTS: [[bool; 7]; 10] = [
    [true, true, true, true, true, true, false],
    [false, true, true, false, false, false, false],
    [true, true, false, true, true, false, true],
    [true, true, true, true, false, false, true],
    [false, true, true, false, false, true, true],
    [true, false, true, true, false, true, true],
    [true, false, true, true, true, true, true],
    [true, true, true, false, false, false, false],
    [true, true, true, true, true, true, true],
    [true, true, true, true, false, true, true],
];

fn thickness_for(height: f32) -> f32 {
    (height * 0.19).clamp(1.0, height * 0.32)
}

fn paint_segment(
    raster: &mut Raster,
    paint: Paint,
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    thickness: f32,
) {
    raster.paint(paint, stroke_segment(ax, ay, bx, by, thickness));
}

fn draw_digit(raster: &mut Raster, digit: u8, x: f32, y: f32, w: f32, h: f32, paint: Paint) {
    let thickness = thickness_for(h);
    if digit == 1 {
        let cx = x + w * 0.55;
        paint_segment(
            raster,
            paint,
            cx,
            y + thickness * 0.5,
            cx,
            y + h - thickness * 0.5,
            thickness,
        );
        return;
    }
    let map = SEGMENTS[(digit as usize).min(9)];
    let half = thickness * 0.5;
    let left = x + half;
    let right = x + w - half;
    let top = y + half;
    let bottom = y + h - half;
    let mid = y + h * 0.5;
    if map[0] {
        paint_segment(raster, paint, left, top, right, top, thickness);
    }
    if map[1] {
        paint_segment(raster, paint, right, top, right, mid, thickness);
    }
    if map[2] {
        paint_segment(raster, paint, right, mid, right, bottom, thickness);
    }
    if map[3] {
        paint_segment(raster, paint, left, bottom, right, bottom, thickness);
    }
    if map[4] {
        paint_segment(raster, paint, left, mid, left, bottom, thickness);
    }
    if map[5] {
        paint_segment(raster, paint, left, top, left, mid, thickness);
    }
    if map[6] {
        paint_segment(raster, paint, left, mid, right, mid, thickness);
    }
}

fn draw_question(
    raster: &mut Raster,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    thickness: f32,
    paint: Paint,
) {
    let cx = x + w * 0.5;
    let hook_cy = y + h * 0.34;
    let radius = (h * 0.17).max(thickness * 0.9);
    raster.paint(
        paint,
        stroke_arc(cx, hook_cy, radius, thickness, 180.0, 200.0),
    );
    let end_angle = 380.0f32.to_radians();
    let hook_end_x = cx + radius * end_angle.cos();
    let hook_end_y = hook_cy + radius * end_angle.sin();
    paint_segment(
        raster,
        paint,
        hook_end_x,
        hook_end_y,
        cx,
        y + h * 0.66,
        thickness,
    );
    raster.paint(paint, disc(cx, y + h - thickness * 0.55, thickness * 0.62));
}

fn draw_label(
    raster: &mut Raster,
    percent: Option<u8>,
    cx: f32,
    cy: f32,
    avail_w: f32,
    avail_h: f32,
    paint: Paint,
) {
    match percent {
        Some(value) => {
            let text = format!("{}", value.min(100));
            let count = text.len() as f32;
            let width_ratio = 0.62;
            let gap_ratio = 0.18;
            let per_digit = width_ratio * count + gap_ratio * width_ratio * (count - 1.0).max(0.0);
            let height = (avail_w / per_digit).min(avail_h).max(3.0);
            let width = height * width_ratio;
            let gap = (width * gap_ratio).max(0.5);
            let total = count * width + (count - 1.0).max(0.0) * gap;
            let mut x = cx - total * 0.5;
            let y = cy - height * 0.5;
            for ch in text.chars() {
                if let Some(digit) = ch.to_digit(10) {
                    draw_digit(raster, digit as u8, x, y, width, height, paint);
                }
                x += width + gap;
            }
        }
        None => {
            let side = avail_h.min(avail_w);
            let height = (side * 0.95).max(4.0);
            let width = height * 0.72;
            let thickness = thickness_for(height);
            draw_question(
                raster,
                cx - width * 0.5,
                cy - height * 0.5,
                width,
                height,
                thickness,
                paint,
            );
        }
    }
}

fn draw_bolt(raster: &mut Raster, cx: f32, cy: f32, w: f32, h: f32, paint: Paint) {
    let points = [
        (0.15, -0.5),
        (-0.5, 0.08),
        (0.05, 0.08),
        (-0.15, 0.5),
        (0.5, -0.08),
        (-0.05, -0.08),
    ];
    raster.paint(paint, |x, y| {
        let x = (x - cx) / w;
        let y = (y - cy) / h;
        let mut inside = false;
        let mut previous = points[points.len() - 1];
        for &(px, py) in &points {
            if (py > y) != (previous.1 > y) {
                let crossing = px + (y - py) * (previous.0 - px) / (previous.1 - py);
                if x < crossing {
                    inside = !inside;
                }
            }
            previous = (px, py);
        }
        inside
    });
}

fn render_badge(
    raster: &mut Raster,
    glyph: Glyph,
    s: f32,
    accent: Rgb,
    percent: Option<u8>,
    charging: bool,
) {
    let margin = s * 0.02;
    let fill = Paint::solid(accent, 1.0);
    match glyph {
        Glyph::Mouse => raster.paint(
            fill,
            round_rect(margin, margin, s - margin, s - margin, s * 0.30),
        ),
        Glyph::Headset => raster.paint(fill, disc(s * 0.5, s * 0.5, s * 0.5 - margin)),
        Glyph::Gamepad => raster.paint(
            fill,
            round_rect(margin, s * 0.10, s - margin, s * 0.90, s * 0.20),
        ),
    }
    if charging {
        draw_bolt(raster, s * 0.5, s * 0.5, s * 0.40, s * 0.66, Paint::white());
        return;
    }
    draw_label(
        raster,
        percent,
        s * 0.5,
        s * 0.5,
        s * 0.68,
        s * 0.60,
        Paint::white(),
    );
}

fn render_ring(
    raster: &mut Raster,
    glyph: Glyph,
    s: f32,
    accent: Rgb,
    percent: Option<u8>,
    charging: bool,
) {
    let stroke = (s * 0.11).clamp(1.6, 4.0);
    let c = s * 0.5;
    let track = Paint::solid(accent, 0.22);
    let solid = Paint::solid(accent, 1.0);
    let level = percent.unwrap_or(0).min(100) as f32;
    let inner = match glyph {
        Glyph::Headset => {
            let radius = c - stroke * 0.5 - s * 0.01;
            raster.paint(
                track,
                annulus(
                    c,
                    c,
                    radius + stroke * 0.5,
                    (radius - stroke * 0.5).max(0.0),
                ),
            );
            if level > 0.0 {
                raster.paint(
                    solid,
                    stroke_arc(c, c, radius, stroke, -90.0, 360.0 * level / 100.0),
                );
            }
            (radius - stroke * 0.5) * 1.45
        }
        Glyph::Mouse | Glyph::Gamepad => {
            let half_extent = c - stroke * 0.5 - s * 0.01;
            let corner = s * 0.30;
            raster.paint(
                track,
                stroke_round_boundary(c, c, half_extent, corner, stroke, 0.0, 360.0),
            );
            if level > 0.0 {
                raster.paint(
                    solid,
                    stroke_round_boundary(
                        c,
                        c,
                        half_extent,
                        corner,
                        stroke,
                        -90.0,
                        360.0 * level / 100.0,
                    ),
                );
            }
            (half_extent - stroke * 0.5) * 1.62
        }
    };
    if charging {
        draw_bolt(raster, c, c, inner * 0.55, inner * 0.90, solid);
        return;
    }
    draw_label(
        raster,
        percent,
        c,
        c,
        inner * 0.90,
        inner * 0.80,
        Paint::solid(accent, 1.0),
    );
}

fn render_capsule(raster: &mut Raster, glyph: Glyph, s: f32, accent: Rgb, percent: Option<u8>) {
    let track = Paint::solid(accent, 0.20);
    let solid = Paint::solid(accent, 1.0);
    let level = percent.map(|value| value.min(100) as f32 / 100.0);
    let inset = (s * 0.055).max(0.7);
    match glyph {
        Glyph::Mouse | Glyph::Gamepad => {
            let height = s * 0.44;
            let x0 = s * 0.06;
            let x1 = s * 0.88;
            let y0 = (s - height) * 0.5;
            let y1 = y0 + height;
            let radius = height * 0.5;
            raster.paint(track, round_rect(x0, y0, x1, y1, radius));
            let nub = s * 0.07;
            raster.paint(
                track,
                round_rect(
                    x1 - 0.2,
                    y0 + height * 0.30,
                    x1 + nub,
                    y1 - height * 0.30,
                    nub * 0.45,
                ),
            );
            match level {
                Some(pct) if pct > 0.0 => {
                    let right = x0 + inset + (x1 - x0 - 2.0 * inset) * pct;
                    raster.paint(
                        solid,
                        round_rect(
                            x0 + inset,
                            y0 + inset,
                            right,
                            y1 - inset,
                            (radius - inset).max(0.4),
                        ),
                    );
                }
                Some(_) => {}
                None => {
                    let dash = (x1 - x0) * 0.20;
                    let middle = (x0 + x1) * 0.5;
                    raster.paint(
                        solid,
                        round_rect(
                            middle - dash * 0.5,
                            (y0 + y1) * 0.5 - height * 0.06,
                            middle + dash * 0.5,
                            (y0 + y1) * 0.5 + height * 0.06,
                            height * 0.06,
                        ),
                    );
                }
            }
        }
        Glyph::Headset => {
            let width = s * 0.44;
            let x0 = (s - width) * 0.5;
            let x1 = x0 + width;
            let y0 = s * 0.06;
            let y1 = s * 0.88;
            let radius = width * 0.5;
            raster.paint(track, round_rect(x0, y0, x1, y1, radius));
            let nub = s * 0.07;
            raster.paint(
                track,
                round_rect(
                    x0 + width * 0.30,
                    y1 - 0.2,
                    x1 - width * 0.30,
                    y1 + nub,
                    nub * 0.45,
                ),
            );
            match level {
                Some(pct) if pct > 0.0 => {
                    let top = y1 - inset - (y1 - y0 - 2.0 * inset) * pct;
                    raster.paint(
                        solid,
                        round_rect(
                            x0 + inset,
                            top,
                            x1 - inset,
                            y1 - inset,
                            (radius - inset).max(0.4),
                        ),
                    );
                }
                Some(_) => {}
                None => {
                    let dash = (y1 - y0) * 0.20;
                    let middle = (y0 + y1) * 0.5;
                    raster.paint(
                        solid,
                        round_rect(
                            (x0 + x1) * 0.5 - width * 0.06,
                            middle - dash * 0.5,
                            (x0 + x1) * 0.5 + width * 0.06,
                            middle + dash * 0.5,
                            width * 0.06,
                        ),
                    );
                }
            }
        }
    }
}

/// The uploaded artwork ships two ink sets: light ink meant for the dark
/// taskbar and dark ink meant for the light taskbar. The tray asks Windows
/// which one is current, so one geometry works under either colour mode.
const DEVICE_INK_DARK: Rgb = (0xED, 0xF2, 0xFA);
const DEVICE_INK_LIGHT: Rgb = (0x29, 0x35, 0x48);
const DEVICE_TRACK_DARK: Rgb = (0x53, 0x5C, 0x6A);
const DEVICE_TRACK_LIGHT: Rgb = (0xC1, 0xC9, 0xD3);

/// Accent colours copied verbatim from the uploaded artwork, which ships a
/// deeper set for the light taskbar and a brighter one for the dark taskbar.
/// Nothing here is re-designed: these are the SVG's own colour values.
fn device_accent(tone: Tone, dark_taskbar: bool) -> Rgb {
    match (tone, dark_taskbar) {
        (Tone::Good, true) => (0x74, 0xDF, 0xA8),
        (Tone::Fair, true) => (0xF1, 0xC7, 0x7B),
        (Tone::Low, true) => (0xFF, 0x92, 0x97),
        (Tone::Unknown, true) => (0x98, 0xA5, 0xB8),
        (Tone::Good, false) => (0x19, 0x84, 0x56),
        (Tone::Fair, false) => (0xA2, 0x69, 0x0E),
        (Tone::Low, false) => (0xC4, 0x48, 0x53),
        (Tone::Unknown, false) => (0x74, 0x81, 0x96),
    }
}

// A rounded body with two tapered grips leaves the lower centre open, so the
// controller remains distinct from the mouse even at the smallest tray size.
fn gamepad_sdf(x: f32, y: f32) -> f32 {
    let body = rounded_box_sdf(x, y, 8.0, 6.6, 4.8, 2.8, 2.5);
    let grip = |cx: f32, angle: f32| {
        let dx = x - cx;
        let dy = y - 8.1;
        let (sin, cos) = angle.sin_cos();
        rounded_box_sdf(
            dx * cos + dy * sin,
            -dx * sin + dy * cos,
            0.0,
            0.0,
            2.25,
            4.35,
            2.0,
        )
    };
    body.min(grip(3.8, 0.23)).min(grip(12.2, -0.23))
}

fn render_gamepad(
    raster: &mut Raster,
    s: f32,
    percent: Option<u8>,
    track: Paint,
    solid: Paint,
    outline: Paint,
    line: Paint,
) {
    let k = s / 16.0;
    let inside = |x: f32, y: f32| gamepad_sdf(x / k, y / k) <= -0.65;
    raster.paint(track, inside);
    match percent {
        Some(value) => {
            let fill_top = (12.6 - 9.5 * value as f32 / 100.0) * k;
            raster.paint(solid, |x, y| inside(x, y) && y >= fill_top);
        }
        None => raster.paint(
            solid,
            stroke_segment(6.8 * k, 7.9 * k, 9.2 * k, 7.9 * k, 1.0 * k),
        ),
    }
    raster.paint(outline, |x, y| gamepad_sdf(x / k, y / k).abs() <= 0.55);
    raster.paint(
        line,
        stroke_segment(3.1 * k, 6.5 * k, 5.5 * k, 6.5 * k, 0.9 * k),
    );
    raster.paint(
        line,
        stroke_segment(4.3 * k, 5.3 * k, 4.3 * k, 7.7 * k, 0.9 * k),
    );
    for (x, y) in [(11.1, 5.7), (12.7, 7.1)] {
        raster.paint(line, disc(x * k, y * k, 0.65 * k));
    }
}

/// The approved artwork uses the device interiors as level indicators, leaving
/// the silhouette intact so devices remain recognisable in a 16 px tray slot.
fn render_device(
    raster: &mut Raster,
    glyph: Glyph,
    s: f32,
    percent: Option<u8>,
    light_taskbar: bool,
    charging: bool,
) {
    let k = s / 16.0;
    let percent = percent.map(|value| value.min(100));
    let tone = if charging {
        Tone::Fair
    } else {
        tone_of(percent)
    };
    let (ink, track_rgb) = if light_taskbar {
        (DEVICE_INK_LIGHT, DEVICE_TRACK_LIGHT)
    } else {
        (DEVICE_INK_DARK, DEVICE_TRACK_DARK)
    };
    let accent = device_accent(tone, !light_taskbar);
    let line = Paint::solid(ink, 1.0);
    let track = Paint::solid(track_rgb, 0.25);
    let solid = Paint::solid(accent, 1.0);
    // At 0% the fill disappears; the red outline still signals low battery.
    let outline = if tone == Tone::Low { solid } else { line };

    match glyph {
        Glyph::Gamepad => render_gamepad(raster, s, percent, track, solid, outline, line),
        Glyph::Mouse => {
            let inside = round_rect(4.35 * k, 1.4 * k, 11.65 * k, 14.6 * k, 3.65 * k);
            raster.paint(track, &inside);
            match percent {
                Some(value) => {
                    let fill_top = (14.6 - 13.2 * value as f32 / 100.0) * k;
                    raster.paint(solid, |x, y| inside(x, y) && y >= fill_top);
                }
                None => raster.paint(
                    solid,
                    stroke_segment(6.5 * k, 9.5 * k, 9.5 * k, 9.5 * k, 1.1 * k),
                ),
            }
            raster.paint(
                outline,
                round_rect_outline(3.6 * k, 0.65 * k, 12.4 * k, 15.35 * k, 4.4 * k, 1.2 * k),
            );
            raster.paint(
                line,
                round_rect(
                    8.0 * k - 0.525 * k,
                    1.5 * k,
                    8.0 * k + 0.525 * k,
                    3.6 * k,
                    0.0,
                ),
            );
            raster.paint(
                line,
                round_rect(7.35 * k, 3.3 * k, 8.65 * k, 5.8 * k, 0.65 * k),
            );
        }
        Glyph::Headset => {
            // Both cups show the headset's single battery, not separate levels.
            for left in [1.5, 10.7] {
                let inside = round_rect(
                    (left + 0.75) * k,
                    8.05 * k,
                    (left + 3.05) * k,
                    14.05 * k,
                    0.7 * k,
                );
                raster.paint(track, &inside);
                match percent {
                    Some(value) => {
                        let fill_top = (14.05 - 6.0 * value as f32 / 100.0) * k;
                        raster.paint(solid, |x, y| inside(x, y) && y >= fill_top);
                    }
                    None => raster.paint(
                        solid,
                        stroke_segment(
                            (left + 1.25) * k,
                            11.05 * k,
                            (left + 2.55) * k,
                            11.05 * k,
                            0.9 * k,
                        ),
                    ),
                }
            }
            raster.paint(
                outline,
                stroke_arc(8.0 * k, 6.6 * k, 4.6 * k, 1.3 * k, 180.0, 180.0),
            );
            raster.paint(
                outline,
                stroke_segment(3.4 * k, 6.6 * k, 3.4 * k, 8.2 * k, 1.3 * k),
            );
            raster.paint(
                outline,
                stroke_segment(12.6 * k, 6.6 * k, 12.6 * k, 8.2 * k, 1.3 * k),
            );
            for left in [1.5, 10.7] {
                raster.paint(
                    outline,
                    round_rect_outline(
                        left * k,
                        7.3 * k,
                        (left + 3.8) * k,
                        14.8 * k,
                        1.4 * k,
                        1.1 * k,
                    ),
                );
            }
        }
    }
    if charging {
        let (cy, width, height) = match glyph {
            Glyph::Mouse => (10.0, 4.2, 6.8),
            Glyph::Headset => (10.5, 4.0, 6.5),
            Glyph::Gamepad => (7.5, 3.6, 5.5),
        };
        draw_bolt(raster, 8.0 * k, cy * k, width * k, height * k, solid);
    }
}

pub fn render_styled(
    style: Style,
    glyph: Glyph,
    percent: Option<u8>,
    charging: bool,
    size: i32,
) -> PixelImage {
    let size = size.clamp(MIN_ICON_SIZE, MAX_ICON_SIZE);
    let s = size as f32;
    let mut raster = Raster::new(size, size);
    // A charging device shows a bolt instead of a level: voltage-derived
    // percentages near the top must not look like a completed charge.
    let percent = if charging { Some(0) } else { percent };
    let tone = if charging {
        Tone::Fair
    } else {
        tone_of(percent)
    };
    let accent = tone_color(tone);
    match style {
        Style::Badge => render_badge(&mut raster, glyph, s, accent, percent, charging),
        Style::Ring => render_ring(&mut raster, glyph, s, accent, percent, charging),
        Style::Capsule => {
            render_capsule(&mut raster, glyph, s, accent, percent);
            if charging {
                draw_bolt(
                    &mut raster,
                    s * 0.47,
                    s * 0.47,
                    s * 0.21,
                    s * 0.34,
                    Paint::solid(accent, 1.0),
                );
            }
        }
        Style::Device => render_device(
            &mut raster,
            glyph,
            s,
            percent,
            win::light_taskbar().unwrap_or(true),
            charging,
        ),
    }
    raster.to_image()
}

/// Render at the taskbar slot size using the style from the environment.
pub fn render(glyph: Glyph, percent: Option<u8>) -> PixelImage {
    render_styled(Style::from_env(), glyph, percent, false, tray_icon_size())
}

pub fn build_styled(
    style: Style,
    glyph: Glyph,
    percent: Option<u8>,
    charging: bool,
) -> win::Handle {
    to_hicon(&render_styled(
        style,
        glyph,
        percent,
        charging,
        tray_icon_size(),
    ))
}

/// Build a notification-area icon for one device.
pub fn build(glyph: Glyph, percent: Option<u8>, charging: bool) -> win::Handle {
    build_styled(Style::from_env(), glyph, percent, charging)
}

fn to_hicon(image: &PixelImage) -> win::Handle {
    unsafe {
        let mut header: win::BitmapInfo = std::mem::zeroed();
        header.bmiHeader.biSize = size_of::<win::BitmapInfoHeader>() as u32;
        header.bmiHeader.biWidth = image.width;
        header.bmiHeader.biHeight = -image.height;
        header.bmiHeader.biPlanes = 1;
        header.bmiHeader.biBitCount = 32;
        header.bmiHeader.biCompression = win::BI_RGB;

        let dc = win::CreateCompatibleDC(ptr::null_mut());
        if win::bad_handle(dc) {
            return ptr::null_mut();
        }
        let mut bits: *mut c_void = ptr::null_mut();
        let color_bitmap = win::CreateDIBSection(
            dc,
            &header,
            win::DIB_RGB_COLORS,
            &mut bits,
            ptr::null_mut(),
            0,
        );
        if win::bad_handle(color_bitmap) || bits.is_null() {
            win::DeleteDC(dc);
            return ptr::null_mut();
        }
        let count = (image.width * image.height) as usize;
        let pixels = std::slice::from_raw_parts_mut(bits as *mut u8, count * 4);
        for index in 0..count {
            let value = image.pixels[index];
            pixels[index * 4] = (value & 0xFF) as u8;
            pixels[index * 4 + 1] = ((value >> 8) & 0xFF) as u8;
            pixels[index * 4 + 2] = ((value >> 16) & 0xFF) as u8;
            pixels[index * 4 + 3] = ((value >> 24) & 0xFF) as u8;
        }
        let stride = ((image.width + 7) / 8) as usize;
        let mask_bits = vec![0u8; stride * image.height as usize];
        let mask_bitmap = win::CreateBitmap(
            image.width,
            image.height,
            1,
            1,
            mask_bits.as_ptr() as *const c_void,
        );
        let mut info: win::IconInfo = std::mem::zeroed();
        info.fIcon = 1;
        info.hbmMask = mask_bitmap;
        info.hbmColor = color_bitmap;
        let icon = win::CreateIconIndirect(&info);
        win::DeleteObject(mask_bitmap);
        win::DeleteObject(color_bitmap);
        win::DeleteDC(dc);
        icon
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device_image(glyph: Glyph, percent: Option<u8>, size: i32, light: bool) -> PixelImage {
        let mut raster = Raster::new(size, size);
        render_device(&mut raster, glyph, size as f32, percent, light, false);
        raster.to_image()
    }

    fn pixel_at(image: &PixelImage, x: f32, y: f32) -> u32 {
        let scale = image.width as f32 / 16.0;
        let px = (x * scale) as i32;
        let py = (y * scale) as i32;
        image.pixels[(py * image.width + px) as usize]
    }

    #[test]
    fn charging_icons_stay_distinct_from_full_and_unknown_at_all_tray_sizes() {
        for style in Style::all() {
            for glyph in [Glyph::Mouse, Glyph::Headset, Glyph::Gamepad] {
                for size in [16, 20, 24, 32, 40, 48] {
                    let charging = render_styled(style, glyph, Some(99), true, size);
                    let full = render_styled(style, glyph, Some(100), false, size);
                    let unknown = render_styled(style, glyph, None, false, size);
                    assert_ne!(charging.pixels, full.pixels);
                    assert_ne!(charging.pixels, unknown.pixels);
                    for percent in [Some(0), Some(100), None] {
                        assert_eq!(
                            charging.pixels,
                            render_styled(style, glyph, percent, true, size).pixels
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn charging_mouse_has_an_amber_bolt_in_both_taskbar_themes() {
        for light in [false, true] {
            for size in [16, 20, 24, 32, 40, 48] {
                let mut raster = Raster::new(size, size);
                render_device(&mut raster, Glyph::Mouse, size as f32, Some(0), light, true);
                let image = raster.to_image();
                // At 16 px the bolt's edges blend with the neutral track;
                // its warm colour must remain visible after supersampling.
                let amber_pixels = image
                    .pixels
                    .iter()
                    .filter(|p| {
                        let r = (*p >> 16) & 0xFF;
                        let g = (*p >> 8) & 0xFF;
                        let b = *p & 0xFF;
                        *p >> 24 > 0 && r > g && g > b
                    })
                    .count();
                assert!(amber_pixels >= 3, "bolt lost at {size}px, light={light}");
            }
        }
    }

    #[test]
    fn device_fill_stays_inside_the_silhouette_at_all_tray_sizes() {
        for size in [16, 20, 24, 32, 40, 48] {
            for light in [false, true] {
                for glyph in [Glyph::Mouse, Glyph::Headset, Glyph::Gamepad] {
                    let unknown = device_image(glyph, None, size, light);
                    for level in [0, 12, 35, 57, 100] {
                        let image = device_image(glyph, Some(level), size, light);
                        for (background, pixel) in unknown.pixels.iter().zip(&image.pixels) {
                            if background >> 24 == 0 {
                                assert_eq!(
                                    pixel >> 24,
                                    0,
                                    "fill escaped {glyph:?}, {size}px, {level}%"
                                );
                            }
                        }
                        let empty_space = match glyph {
                            Glyph::Mouse => (2.0, 14.5),
                            Glyph::Headset => (8.0, 14.5),
                            Glyph::Gamepad => (8.0, 14.5),
                        };
                        assert_eq!(pixel_at(&image, empty_space.0, empty_space.1), 0);
                    }
                }
            }
        }
    }

    #[test]
    fn increasing_charge_increases_the_filled_area_for_all_devices() {
        for light in [false, true] {
            let (r, g, b) = device_accent(Tone::Good, !light);
            let fill_rgb = ((r as u32) << 16) | ((g as u32) << 8) | b as u32;
            for glyph in [Glyph::Mouse, Glyph::Headset, Glyph::Gamepad] {
                let mut previous = 0;
                for level in [50, 57, 75, 100] {
                    let image = device_image(glyph, Some(level), 48, light);
                    let filled = image
                        .pixels
                        .iter()
                        .filter(|pixel| **pixel >> 24 > 0 && **pixel & 0x00FF_FFFF == fill_rgb)
                        .count();
                    assert!(
                        filled > previous,
                        "fill did not grow for {glyph:?}, {level}%"
                    );
                    previous = filled;
                }
            }
        }
    }

    #[test]
    fn unknown_battery_has_an_internal_marker_instead_of_an_empty_level() {
        for light in [false, true] {
            for glyph in [Glyph::Mouse, Glyph::Headset, Glyph::Gamepad] {
                let unknown = device_image(glyph, None, 48, light);
                let empty = device_image(glyph, Some(0), 48, light);
                let marker = match glyph {
                    Glyph::Mouse => (8.0, 9.5),
                    Glyph::Headset => (3.4, 11.05),
                    Glyph::Gamepad => (8.0, 7.9),
                };
                assert!(
                    pixel_at(&unknown, marker.0, marker.1) >> 24
                        > pixel_at(&empty, marker.0, marker.1) >> 24
                );
            }
        }
    }
}
