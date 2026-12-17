//! Turning external (e.g. AI-generated) images into palette-indexed pixel art:
//! background removal, trim, fit to the target size (block-mode / average / nearest) and palette quantization.
use crate::color;
use crate::palette::Pal;
use crate::sprite::threshold;
use anyhow::{Context, Result, bail};
use image::RgbaImage;
use std::collections::{HashMap, VecDeque};

#[derive(Clone, Debug)]
pub struct ImportOpts {
    pub w: u32,
    pub h: u32,
    /// "auto" (flood from the borders using the dominant border color), "none", or "#hex" key color
    pub bg: String,
    /// OKLab distance tolerance for background removal (0.04 strict .. 0.15 loose)
    pub tol: f32,
    /// also remove enclosed pockets of background color (gaps between arm and body)
    pub holes: bool,
    pub trim: bool,
    /// "mode" (most common palette color per block; best for AI images), "average", "nearest"
    pub method: String,
    /// 0 = off; 0..1 ordered dithering strength (average/nearest only)
    pub dither: f32,
    pub allowed: Vec<u8>,
    /// "center" | "bottom"
    pub align: String,
    /// empty pixels kept around the art (room for the outline)
    pub pad: u32,
    /// minimal share of opaque source pixels for a target pixel to be opaque
    pub coverage: f32,
    pub alpha_threshold: u8,
    /// remove the source's own dark outline before reduction (a fresh 1px outline is added afterwards)
    pub strip_outline: bool,
}

pub struct Imported {
    pub px: Vec<u8>,
    pub report: String,
}

pub fn load(path: &str) -> Result<RgbaImage> {
    Ok(image::open(path)
        .with_context(|| format!("cannot open image {path}"))?
        .to_rgba8())
}

/// Make background pixels transparent. Returns the detected background color.
pub fn remove_bg(img: &mut RgbaImage, mode: &str, tol: f32, holes: bool) -> Result<Option<[u8; 3]>> {
    if mode == "none" {
        return Ok(None);
    }
    let (w, h) = (img.width() as i64, img.height() as i64);
    // already transparent around the edges? keep the alpha as is
    let border: Vec<(u32, u32)> = (0..w)
        .flat_map(|x| [(x, 0), (x, h - 1)])
        .chain((0..h).flat_map(|y| [(0, y), (w - 1, y)]))
        .map(|(x, y)| (x as u32, y as u32))
        .collect();
    let transparent_border = border.iter().filter(|&&(x, y)| img.get_pixel(x, y)[3] < 128).count();
    if mode == "auto" && transparent_border * 2 > border.len() {
        return Ok(None);
    }
    let key: [u8; 3] = if mode == "auto" {
        let mut buckets: HashMap<(u8, u8, u8), (u32, [u64; 3])> = HashMap::new();
        for &(x, y) in &border {
            let p = img.get_pixel(x, y);
            let e = buckets.entry((p[0] >> 3, p[1] >> 3, p[2] >> 3)).or_insert((0, [0; 3]));
            e.0 += 1;
            for k in 0..3 {
                e.1[k] += p[k] as u64;
            }
        }
        let (_, (n, sum)) = buckets
            .into_iter()
            .max_by_key(|(_, (n, _))| *n)
            .context("empty image")?;
        [
            (sum[0] / n as u64) as u8,
            (sum[1] / n as u64) as u8,
            (sum[2] / n as u64) as u8,
        ]
    } else if mode.starts_with('#') {
        let c = color::parse_hex(mode)?;
        [c[0], c[1], c[2]]
    } else {
        bail!("bg must be 'auto', 'none' or '#hex'")
    };
    let kl = color::oklab(key);
    let t2 = tol * tol;
    let is_bg = |p: &image::Rgba<u8>| p[3] < 16 || color::d2(color::oklab([p[0], p[1], p[2]]), kl) <= t2;
    let mut seen = vec![false; (w * h) as usize];
    let mut q: VecDeque<(i64, i64)> = border.iter().map(|&(x, y)| (x as i64, y as i64)).collect();
    while let Some((x, y)) = q.pop_front() {
        if x < 0 || y < 0 || x >= w || y >= h {
            continue;
        }
        let i = (y * w + x) as usize;
        if seen[i] {
            continue;
        }
        seen[i] = true;
        let p = *img.get_pixel(x as u32, y as u32);
        if !is_bg(&p) {
            continue;
        }
        img.put_pixel(x as u32, y as u32, image::Rgba([p[0], p[1], p[2], 0]));
        q.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]);
    }
    if holes {
        // stricter tolerance for enclosed pockets so details of similar color survive
        let t2h = t2 * 0.35;
        for p in img.pixels_mut() {
            if p[3] > 0 && color::d2(color::oklab([p[0], p[1], p[2]]), kl) <= t2h {
                p[3] = 0;
            }
        }
    }
    Ok(Some(key))
}

pub fn trim(img: &RgbaImage, thr: u8) -> Option<RgbaImage> {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, p) in img.enumerate_pixels() {
        if p[3] >= thr {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    (x0 != u32::MAX).then(|| image::imageops::crop_imm(img, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image())
}

/// Downsample a (background-free) image into a w*h palette index buffer.
pub fn quantize_fit(src: &RgbaImage, pal: &Pal, o: &ImportOpts) -> Result<Imported> {
    let inner_w = o.w.saturating_sub(2 * o.pad).max(1) as f32;
    let inner_h = o.h.saturating_sub(2 * o.pad).max(1) as f32;
    let (sw, sh) = (src.width() as f32, src.height() as f32);
    let k = (sw / inner_w).max(sh / inner_h); // source pixels per target pixel
    let (tw, th) = (
        ((sw / k).round() as u32).clamp(1, o.w),
        ((sh / k).round() as u32).clamp(1, o.h),
    );
    let ox = (o.w - tw) / 2;
    let oy = if o.align == "bottom" {
        o.h - o.pad.min(o.h - th) - th
    } else {
        (o.h - th) / 2
    };
    let mut px = vec![0u8; (o.w * o.h) as usize];
    let mut cache: HashMap<[u8; 3], u8> = HashMap::new();
    let mut q = |rgb: [u8; 3]| {
        *cache
            .entry(rgb)
            .or_insert_with(|| pal.nearest(color::oklab(rgb), &o.allowed))
    };
    let mut used: HashMap<u8, u32> = HashMap::new();
    for ty in 0..th {
        for tx in 0..tw {
            let (x0, x1) = (
                (tx as f32 * k) as u32,
                (((tx + 1) as f32 * k).ceil() as u32)
                    .min(src.width())
                    .max((tx as f32 * k) as u32 + 1),
            );
            let (y0, y1) = (
                (ty as f32 * k) as u32,
                (((ty + 1) as f32 * k).ceil() as u32)
                    .min(src.height())
                    .max((ty as f32 * k) as u32 + 1),
            );
            let mut opaque: Vec<[u8; 3]> = Vec::new();
            let mut total = 0u32;
            for y in y0..y1.min(src.height()) {
                for x in x0..x1.min(src.width()) {
                    total += 1;
                    let p = src.get_pixel(x, y);
                    if p[3] >= o.alpha_threshold {
                        opaque.push([p[0], p[1], p[2]]);
                    }
                }
            }
            if total == 0 || (opaque.len() as f32) < o.coverage * total as f32 {
                continue;
            }
            let (gx, gy) = ((ox + tx) as i32, (oy + ty) as i32);
            let avg = {
                let n = opaque.len() as u32;
                let s = opaque.iter().fold([0u32; 3], |a, c| {
                    [a[0] + c[0] as u32, a[1] + c[1] as u32, a[2] + c[2] as u32]
                });
                [(s[0] / n) as u8, (s[1] / n) as u8, (s[2] / n) as u8]
            };
            let idx = match o.method.as_str() {
                "mode" => {
                    // votes weighted by lightness: thin bright accents (drips, gems, eyes) survive the reduction
                    let mut counts: HashMap<u8, u32> = HashMap::new();
                    for c in &opaque {
                        let i = q(*c);
                        let l = pal.lab_of(i)[0].clamp(0.0, 1.0);
                        *counts.entry(i).or_default() += (10.0 + 25.0 * l) as u32;
                    }
                    let best = counts.values().copied().max().unwrap_or(0);
                    let ties: Vec<u8> = counts.iter().filter(|e| *e.1 == best).map(|e| *e.0).collect();
                    if ties.len() == 1 {
                        ties[0]
                    } else {
                        let al = color::oklab(avg);
                        *ties
                            .iter()
                            .min_by(|&&a, &&b| color::d2(pal.lab_of(a), al).total_cmp(&color::d2(pal.lab_of(b), al)))
                            .unwrap()
                    }
                }
                m => {
                    let c = if m == "nearest" {
                        let p = src.get_pixel(
                            ((x0 + x1) / 2).min(src.width() - 1),
                            ((y0 + y1) / 2).min(src.height() - 1),
                        );
                        [p[0], p[1], p[2]]
                    } else {
                        avg
                    };
                    if o.dither > 0.0 {
                        let (a, b, t) = pal.nearest2(color::oklab(c), &o.allowed);
                        if t * o.dither * 2.0 > threshold("bayer4", gx, gy) {
                            b
                        } else {
                            a
                        }
                    } else {
                        q(c)
                    }
                }
            };
            px[(gy as u32 * o.w + gx as u32) as usize] = idx;
            *used.entry(idx).or_default() += 1;
        }
    }
    let mut top: Vec<(u8, u32)> = used.into_iter().collect();
    top.sort_by_key(|a| std::cmp::Reverse(a.1));
    let report = format!(
        "fit {}x{} source px -> {tw}x{th} art in {}x{} canvas ({:.1} src px per pixel), {} colors: {}",
        src.width(),
        src.height(),
        o.w,
        o.h,
        k,
        top.len(),
        top.iter()
            .take(12)
            .map(|(i, n)| format!("{}:{}({n})", pal.char_of(*i), pal.name_of(*i)))
            .collect::<Vec<_>>()
            .join(" ")
    );
    Ok(Imported { px, report })
}

/// Source pixels per target pixel for an image of this size.
fn src_per_px(img: &RgbaImage, o: &ImportOpts) -> f32 {
    let inner_w = o.w.saturating_sub(2 * o.pad).max(1) as f32;
    let inner_h = o.h.saturating_sub(2 * o.pad).max(1) as f32;
    (img.width() as f32 / inner_w).max(img.height() as f32 / inner_h)
}

/// Remove the dark outline band the source art already has (AI pixel art draws thick black outlines that would
/// swallow a whole target pixel after reduction). Only dark pixels (OKLab L < 0.3) within `band` px of transparency go.
pub fn strip_dark_edge(img: &mut RgbaImage, band: u32, thr: u8) -> u32 {
    if band == 0 {
        return 0;
    }
    let (w, h) = (img.width() as i64, img.height() as i64);
    let mut dist = vec![u32::MAX; (w * h) as usize];
    let mut q = VecDeque::new();
    for y in 0..h {
        for x in 0..w {
            if img.get_pixel(x as u32, y as u32)[3] < thr {
                dist[(y * w + x) as usize] = 0;
                q.push_back((x, y));
            }
        }
    }
    // image borders count as transparent too
    while let Some((x, y)) = q.pop_front() {
        let d = dist[(y * w + x) as usize];
        if d >= band {
            continue;
        }
        for (nx, ny) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
            if nx >= 0 && ny >= 0 && nx < w && ny < h && dist[(ny * w + nx) as usize] == u32::MAX {
                dist[(ny * w + nx) as usize] = d + 1;
                q.push_back((nx, ny));
            }
        }
    }
    let mut n = 0;
    for y in 0..h {
        for x in 0..w {
            let d = dist[(y * w + x) as usize];
            let edge_dist = (x.min(y).min(w - 1 - x).min(h - 1 - y) + 1) as u32;
            if d.min(edge_dist) <= band && d != 0 {
                let p = img.get_pixel_mut(x as u32, y as u32);
                if color::oklab([p[0], p[1], p[2]])[0] < 0.3 {
                    p[3] = 0;
                    n += 1;
                }
            }
        }
    }
    n
}

/// Full pipeline for one image (or one cell of a grid of frames).
pub fn import_image(img: RgbaImage, pal: &Pal, o: &ImportOpts) -> Result<Imported> {
    let mut img = img;
    let key = remove_bg(&mut img, &o.bg, o.tol, o.holes)?;
    let mut img = if o.trim {
        trim(&img, o.alpha_threshold).context("image is empty after background removal (lower tol or use bg:none)")?
    } else {
        img
    };
    let mut stripped = 0;
    if o.strip_outline {
        let band = (src_per_px(&img, o) * 0.6).round() as u32;
        stripped = strip_dark_edge(&mut img, band, o.alpha_threshold);
        if o.trim {
            img = trim(&img, o.alpha_threshold)
                .context("image is empty after stripping the outline (strip_outline: false)")?;
        }
    }
    let mut r = quantize_fit(&img, pal, o)?;
    if stripped > 0 {
        r.report = format!("source outline stripped ({stripped} px), {}", r.report);
    }
    if let Some(k) = key {
        r.report = format!(
            "bg removed (key {}), {}",
            color::to_hex([k[0], k[1], k[2], 255]),
            r.report
        );
    }
    Ok(r)
}

/// Split a sheet image into cols x rows cells (after background removal on the whole sheet),
/// then fit every cell with one common scale so animation frames stay consistent.
pub fn import_cells(img: RgbaImage, cols: u32, rows: u32, pal: &Pal, o: &ImportOpts) -> Result<Vec<Imported>> {
    let mut img = img;
    remove_bg(&mut img, &o.bg, o.tol, o.holes)?;
    let (cw, ch) = (img.width() / cols, img.height() / rows);
    if o.strip_outline {
        let k = (cw as f32 / o.w.max(1) as f32).max(ch as f32 / o.h.max(1) as f32);
        strip_dark_edge(&mut img, (k * 0.6).round() as u32, o.alpha_threshold);
    }
    let mut crops = Vec::new();
    for r in 0..rows {
        for c in 0..cols {
            let cell = image::imageops::crop_imm(&img, c * cw, r * ch, cw, ch).to_image();
            crops.push(if o.trim {
                trim(&cell, o.alpha_threshold).unwrap_or(cell)
            } else {
                cell
            });
        }
    }
    // common box = max trimmed size, each cell padded (bottom-center) into it
    let bw = crops.iter().map(|c| c.width()).max().unwrap_or(1);
    let bh = crops.iter().map(|c| c.height()).max().unwrap_or(1);
    let mut out = Vec::new();
    for c in crops {
        let mut boxed = RgbaImage::new(bw, bh);
        let x = (bw - c.width()) / 2;
        let y = if o.align == "bottom" {
            bh - c.height()
        } else {
            (bh - c.height()) / 2
        };
        image::imageops::overlay(&mut boxed, &c, x as i64, y as i64);
        let mut oo = o.clone();
        oo.bg = "none".into();
        out.push(quantize_fit(&boxed, pal, &oo)?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::{Pal, dungeon};

    fn opts(w: u32, h: u32) -> ImportOpts {
        ImportOpts {
            w,
            h,
            bg: "auto".into(),
            tol: 0.08,
            holes: true,
            trim: true,
            method: "mode".into(),
            dither: 0.0,
            allowed: vec![],
            align: "center".into(),
            pad: 1,
            coverage: 0.5,
            alpha_threshold: 128,
            strip_outline: false,
        }
    }

    #[test]
    fn removes_flat_bg_and_fits() {
        let pal = Pal::new(dungeon()).unwrap();
        // 100x100 white image with a red 40x60 block
        let mut img = RgbaImage::from_pixel(100, 100, image::Rgba([250, 250, 250, 255]));
        for y in 20..80 {
            for x in 30..70 {
                img.put_pixel(x, y, image::Rgba([160, 30, 45, 255]));
            }
        }
        let r = import_image(img, &pal, &opts(16, 16)).unwrap();
        let red = pal.resolve("d").unwrap();
        assert_eq!(r.px[0], 0, "corner transparent");
        assert_eq!(r.px[8 * 16 + 8], red);
        let opaque = r.px.iter().filter(|&&v| v != 0).count();
        // 14px tall inner area, aspect 40:60 => ~9x14
        assert!((110..=140).contains(&opaque), "opaque {opaque}");
    }
}
