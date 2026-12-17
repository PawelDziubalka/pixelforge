//! Compositing, previews (nearest-neighbor zoom on dungeon/checker backgrounds), variant sheets and PNG encoding.
use crate::color;
use crate::palette::Pal;
use crate::sprite::Sprite;
use anyhow::Result;
use image::{ImageEncoder, Rgba, RgbaImage};

pub fn blend(dst: &mut Rgba<u8>, c: [u8; 4], a: u8) {
    if a == 0 {
        return;
    }
    if a == 255 {
        *dst = Rgba([c[0], c[1], c[2], 255]);
        return;
    }
    let sa = a as f32 / 255.0;
    let da = dst[3] as f32 / 255.0;
    let oa = sa + da * (1.0 - sa);
    let mix = |s: u8, d: u8| ((s as f32 * sa + d as f32 * da * (1.0 - sa)) / oa).round() as u8;
    *dst = Rgba([
        mix(c[0], dst[0]),
        mix(c[1], dst[1]),
        mix(c[2], dst[2]),
        (oa * 255.0).round() as u8,
    ]);
}

pub fn composite(sp: &Sprite, pal: &Pal, frame: usize) -> RgbaImage {
    let mut img = RgbaImage::new(sp.w, sp.h);
    for l in &sp.frames[frame].layers {
        if !l.visible {
            continue;
        }
        for (i, &v) in l.px.iter().enumerate() {
            if v == 0 {
                continue;
            }
            let c = pal.rgba[v as usize];
            let a = (c[3] as u32 * l.opacity as u32 / 255) as u8;
            let p = img.get_pixel_mut(i as u32 % sp.w, i as u32 / sp.w);
            blend(p, c, a);
        }
    }
    img
}

/// Paste src over dst at (x,y) with alpha blending.
pub fn over(dst: &mut RgbaImage, src: &RgbaImage, x: i64, y: i64) {
    for (sx, sy, p) in src.enumerate_pixels() {
        let (dx, dy) = (x + sx as i64, y + sy as i64);
        if dx < 0 || dy < 0 || dx >= dst.width() as i64 || dy >= dst.height() as i64 {
            continue;
        }
        blend(dst.get_pixel_mut(dx as u32, dy as u32), [p[0], p[1], p[2], 255], p[3]);
    }
}

pub fn scale_nn(img: &RgbaImage, s: u32) -> RgbaImage {
    if s <= 1 {
        return img.clone();
    }
    RgbaImage::from_fn(img.width() * s, img.height() * s, |x, y| *img.get_pixel(x / s, y / s))
}

fn hash(x: i32, y: i32) -> u32 {
    let mut h = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^ (h >> 16)
}

/// Background at sprite resolution: "dungeon" (dark bricks), "checker", "game" (#141720), "#hex" or "transparent".
pub fn background(w: u32, h: u32, kind: &str) -> RgbaImage {
    match kind {
        "transparent" | "none" => RgbaImage::new(w, h),
        "checker" => RgbaImage::from_fn(w, h, |x, y| {
            if ((x / 2) + (y / 2)) % 2 == 0 {
                Rgba([0x2b, 0x2b, 0x33, 255])
            } else {
                Rgba([0x3a, 0x3a, 0x44, 255])
            }
        }),
        "game" => RgbaImage::from_pixel(w, h, Rgba([0x14, 0x17, 0x20, 255])),
        k if k.starts_with('#') => {
            let c = color::parse_hex(k).unwrap_or([0x14, 0x17, 0x20, 255]);
            RgbaImage::from_pixel(w, h, Rgba(c))
        }
        _ => RgbaImage::from_fn(w, h, |x, y| {
            let (x, y) = (x as i32, y as i32);
            let row = y.div_euclid(4);
            let off = if row % 2 == 0 { 0 } else { 4 };
            let bx = (x + off).div_euclid(8);
            if y.rem_euclid(4) == 3 || (x + off).rem_euclid(8) == 7 {
                Rgba([0x0f, 0x10, 0x16, 255])
            } else {
                let v = (hash(bx, row) % 7) as u8;
                Rgba([0x19 + v, 0x1b + v, 0x25 + v, 255])
            }
        }),
    }
}

#[derive(Clone, Debug)]
pub struct PreviewOpts {
    pub scale: Option<u32>,
    pub bg: String,
    pub tile: bool,
    pub grid: bool,
    pub margin: u32,
}

impl Default for PreviewOpts {
    fn default() -> Self {
        PreviewOpts {
            scale: None,
            bg: "dungeon".into(),
            tile: false,
            grid: false,
            margin: 2,
        }
    }
}

fn auto_scale(w: u32, h: u32, want: Option<u32>) -> u32 {
    let s = want.unwrap_or(6).max(1);
    let cap = (1600 / w.max(1)).min(1200 / h.max(1)).max(1);
    s.min(cap)
}

/// Frames side by side; tile = 3x3 repetition (wall/floor tiles).
pub fn preview(sp: &Sprite, pal: &Pal, frames: &[usize], o: &PreviewOpts) -> RgbaImage {
    let imgs: Vec<RgbaImage> = frames.iter().map(|&f| composite(sp, pal, f)).collect();
    preview_images(&imgs, o)
}

pub fn preview_images(imgs: &[RgbaImage], o: &PreviewOpts) -> RgbaImage {
    let (w, h) = (imgs[0].width(), imgs[0].height());
    let m = if o.tile { 0 } else { o.margin };
    let (cw, ch) = if o.tile { (w * 3, h * 3) } else { (w + 2 * m, h + 2 * m) };
    let gap = 1;
    let n = imgs.len() as u32;
    let tw = n * cw + (n - 1) * gap;
    let mut base = RgbaImage::from_pixel(tw, ch, Rgba([0x05, 0x05, 0x08, 255]));
    for (i, img) in imgs.iter().enumerate() {
        let mut cell = background(cw, ch, &o.bg);
        if o.tile {
            for ty in 0..3 {
                for tx in 0..3 {
                    over(&mut cell, img, (tx * w) as i64, (ty * h) as i64);
                }
            }
        } else {
            over(&mut cell, img, m as i64, m as i64);
        }
        let x0 = i as u32 * (cw + gap);
        for (x, y, p) in cell.enumerate_pixels() {
            base.put_pixel(x0 + x, y, *p);
        }
    }
    let s = auto_scale(tw, ch, o.scale);
    let mut out = scale_nn(&base, s);
    if o.grid && s >= 4 {
        for (x, y, p) in out.enumerate_pixels_mut() {
            if x % s == 0 || y % s == 0 {
                p[0] = (p[0] as u16 * 3 / 4) as u8 + 8;
                p[1] = (p[1] as u16 * 3 / 4) as u8 + 8;
                p[2] = (p[2] as u16 * 3 / 4) as u8 + 10;
            }
        }
    }
    out
}

const GLYPHS: &[(char, [u8; 5])] = &[
    ('0', [7, 5, 5, 5, 7]),
    ('1', [2, 6, 2, 2, 7]),
    ('2', [7, 1, 7, 4, 7]),
    ('3', [7, 1, 7, 1, 7]),
    ('4', [5, 5, 7, 1, 1]),
    ('5', [7, 4, 7, 1, 7]),
    ('6', [7, 4, 7, 5, 7]),
    ('7', [7, 1, 2, 2, 2]),
    ('8', [7, 5, 7, 5, 7]),
    ('9', [7, 5, 7, 1, 7]),
    ('#', [10, 31, 10, 31, 10]),
    ('x', [0, 5, 2, 5, 0]),
];

pub fn draw_text(img: &mut RgbaImage, x: u32, y: u32, text: &str, s: u32, c: [u8; 4]) {
    let mut cx = x;
    for ch in text.chars() {
        let gw: u32 = if ch == '#' { 5 } else { 3 };
        if let Some((_, g)) = GLYPHS.iter().find(|(k, _)| *k == ch) {
            for (gy, bits) in g.iter().enumerate() {
                for gx in 0..gw {
                    if bits & ((1 << (gw - 1)) >> gx) != 0 {
                        for yy in 0..s {
                            for xx in 0..s {
                                let (px, py) = (cx + gx * s + xx, y + gy as u32 * s + yy);
                                if px < img.width() && py < img.height() {
                                    img.put_pixel(px, py, Rgba(c));
                                }
                            }
                        }
                    }
                }
            }
        }
        cx += (gw + 1) * s;
    }
}

pub struct SheetItem {
    pub img: RgbaImage,
    /// true = native pixel art (zoom with nearest neighbor, show 1x/2x too); false = big raw image (downscale)
    pub pixel: bool,
}

/// Numbered variant sheet (#1..#n), up to 4 per row, with real-size 1x/2x strips under pixel art.
pub fn sheet(items: &[SheetItem], bg: &str, tile: bool, real_size: bool) -> RgbaImage {
    const TARGET: u32 = 240;
    const PAD: u32 = 16;
    const LABEL_H: u32 = 36;
    let mut cells: Vec<(RgbaImage, Option<RgbaImage>)> = Vec::new();
    for it in items {
        if it.pixel {
            let (w, h) = (it.img.width(), it.img.height());
            let big = if tile { (w * 3, h * 3) } else { (w + 4, h + 4) };
            let s = (TARGET / big.0.max(big.1)).clamp(1, 12);
            let zoom = preview_images(
                std::slice::from_ref(&it.img),
                &PreviewOpts {
                    scale: Some(s),
                    bg: bg.into(),
                    tile,
                    grid: false,
                    margin: 2,
                },
            );
            let small = if real_size {
                let mut strip = background(w * 3 + 6, h * 2 + 2, bg);
                over(&mut strip, &it.img, 1, (h / 2 + 1) as i64);
                let two = scale_nn(&it.img, 2);
                over(&mut strip, &two, (w + 4) as i64, 1);
                Some(strip)
            } else {
                None
            };
            cells.push((zoom, small));
        } else {
            let (w, h) = (it.img.width() as f32, it.img.height() as f32);
            let k = (TARGET as f32 / w.max(h)).min(1.0);
            let r = image::imageops::resize(
                &it.img,
                (w * k).round().max(1.0) as u32,
                (h * k).round().max(1.0) as u32,
                image::imageops::FilterType::Triangle,
            );
            let mut cell = background(r.width(), r.height(), "checker");
            over(&mut cell, &r, 0, 0);
            cells.push((cell, None));
        }
    }
    let cols = cells.len().clamp(1, 4) as u32;
    let rows = (cells.len() as u32).div_ceil(cols);
    let cw = cells
        .iter()
        .map(|c| c.0.width().max(c.1.as_ref().map_or(0, |s| s.width())))
        .max()
        .unwrap_or(1);
    let small_h = cells
        .iter()
        .map(|c| c.1.as_ref().map_or(0, |s| s.height() + 8))
        .max()
        .unwrap_or(0);
    let chh = cells.iter().map(|c| c.0.height()).max().unwrap_or(1) + small_h + LABEL_H;
    let mut out = RgbaImage::from_pixel(
        cols * (cw + PAD) + PAD,
        rows * (chh + PAD) + PAD,
        Rgba([0x0c, 0x0d, 0x12, 255]),
    );
    for (i, (zoom, small)) in cells.iter().enumerate() {
        let (cx, cy) = (
            PAD + (i as u32 % cols) * (cw + PAD),
            PAD + (i as u32 / cols) * (chh + PAD),
        );
        draw_text(&mut out, cx, cy + 4, &format!("#{}", i + 1), 5, [0xff, 0xd2, 0x5a, 255]);
        over(&mut out, zoom, cx as i64, (cy + LABEL_H) as i64);
        if let Some(s) = small {
            let y = cy + LABEL_H + zoom.height() + 8;
            over(&mut out, s, cx as i64, y as i64);
        }
    }
    out
}

/// PNG bytes. `optimize`: write an indexed (palette) PNG when the image has <= 256 distinct colors
/// (pixel art almost always does) - several times smaller and still lossless.
pub fn png(img: &RgbaImage, optimize: bool) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    if optimize {
        let mut colors: Vec<[u8; 4]> = Vec::new();
        let mut map = std::collections::HashMap::new();
        let mut ok = true;
        for p in img.pixels() {
            let c = if p[3] == 0 { [0, 0, 0, 0] } else { p.0 };
            if let std::collections::hash_map::Entry::Vacant(e) = map.entry(c) {
                if colors.len() == 256 {
                    ok = false;
                    break;
                }
                e.insert(0u8);
                colors.push(c);
            }
        }
        if ok {
            // translucent colors first so the tRNS chunk stays short
            colors.sort_by_key(|c| (c[3] == 255, *c));
            for (i, c) in colors.iter().enumerate() {
                map.insert(*c, i as u8);
            }
            let data: Vec<u8> = img
                .pixels()
                .map(|p| map[&(if p[3] == 0 { [0, 0, 0, 0] } else { p.0 })])
                .collect();
            let mut enc = png::Encoder::new(&mut buf, img.width(), img.height());
            enc.set_color(png::ColorType::Indexed);
            enc.set_depth(png::BitDepth::Eight);
            enc.set_palette(colors.iter().flat_map(|c| [c[0], c[1], c[2]]).collect::<Vec<u8>>());
            let trns: Vec<u8> = colors.iter().take_while(|c| c[3] < 255).map(|c| c[3]).collect();
            if !trns.is_empty() {
                enc.set_trns(trns);
            }
            enc.set_compression(png::Compression::Balanced);
            let mut w = enc.write_header()?;
            w.write_image_data(&data)?;
            w.finish()?;
            return Ok(buf);
        }
    }
    image::codecs::png::PngEncoder::new(&mut buf).write_image(
        img.as_raw(),
        img.width(),
        img.height(),
        image::ExtendedColorType::Rgba8,
    )?;
    Ok(buf)
}

/// Palette swatch: one row per ramp-ish group of 10, each swatch labelled by index order.
pub fn swatch(pal: &Pal) -> RgbaImage {
    let n = pal.n() as u32 - 1;
    let cols = 10;
    let rows = n.div_ceil(cols);
    let cell = 24;
    let mut img = RgbaImage::from_pixel(cols * cell, rows * cell, Rgba([0x0c, 0x0d, 0x12, 255]));
    for i in 0..n {
        let c = pal.rgba[(i + 1) as usize];
        let (x0, y0) = ((i % cols) * cell, (i / cols) * cell);
        for y in 2..cell - 2 {
            for x in 2..cell - 2 {
                img.put_pixel(x0 + x, y0 + y, Rgba(c));
            }
        }
    }
    img
}
