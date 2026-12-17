//! Sprite document: frames x layers of palette indices, stored as readable JSON rows of palette chars.
use crate::palette::Pal;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

pub const OUTLINE: &str = "outline";
pub const SHADOW: &str = "shadow";

#[derive(Clone, Debug)]
pub struct Layer {
    pub name: String,
    pub visible: bool,
    pub opacity: u8,
    pub px: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Frame {
    pub name: String,
    pub duration_ms: u32,
    pub layers: Vec<Layer>,
}

#[derive(Clone, Debug)]
pub struct Sprite {
    pub name: String,
    pub w: u32,
    pub h: u32,
    pub palette: String,
    /// "none" | "x" | "y" | "xy": drawing ops are mirrored live
    pub mirror: String,
    /// Pivot in pixels (default bottom-center), exported to the atlas JSON
    pub anchor: [i32; 2],
    pub frames: Vec<Frame>,
    pub anims: BTreeMap<String, Vec<usize>>,
    pub notes: String,
}

fn yes() -> bool {
    true
}
fn full() -> u8 {
    255
}

#[derive(Serialize, Deserialize)]
struct LayerFile {
    name: String,
    #[serde(default = "yes")]
    visible: bool,
    #[serde(default = "full")]
    opacity: u8,
    rows: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct FrameFile {
    name: String,
    duration_ms: u32,
    layers: Vec<LayerFile>,
}

#[derive(Serialize, Deserialize)]
struct SpriteFile {
    format: String,
    name: String,
    w: u32,
    h: u32,
    palette: String,
    #[serde(default)]
    mirror: String,
    anchor: [i32; 2],
    #[serde(default)]
    anims: BTreeMap<String, Vec<usize>>,
    #[serde(default)]
    notes: String,
    frames: Vec<FrameFile>,
}

pub fn read_palette_name(path: &Path) -> Result<String> {
    #[derive(Deserialize)]
    struct Head {
        palette: String,
    }
    let s = std::fs::read_to_string(path).with_context(|| format!("sprite file {} not found", path.display()))?;
    Ok(serde_json::from_str::<Head>(&s)?.palette)
}

impl Sprite {
    pub fn new(name: &str, w: u32, h: u32, palette: &str, layers: &[String]) -> Sprite {
        let names: Vec<String> = if layers.is_empty() {
            vec!["base".into()]
        } else {
            layers.to_vec()
        };
        let layers = names
            .into_iter()
            .map(|n| Layer {
                name: n,
                visible: true,
                opacity: 255,
                px: vec![0; (w * h) as usize],
            })
            .collect();
        Sprite {
            name: name.into(),
            w,
            h,
            palette: palette.into(),
            mirror: "none".into(),
            anchor: [w as i32 / 2, h as i32 - 1],
            frames: vec![Frame {
                name: "0".into(),
                duration_ms: 120,
                layers,
            }],
            anims: BTreeMap::new(),
            notes: String::new(),
        }
    }

    pub fn read(path: &Path, pal: &Pal) -> Result<Sprite> {
        let s = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let f: SpriteFile = serde_json::from_str(&s).with_context(|| format!("parsing {}", path.display()))?;
        let (w, h) = (f.w, f.h);
        let mut frames = Vec::new();
        for fr in f.frames {
            let mut layers = Vec::new();
            for l in fr.layers {
                let mut px = vec![0u8; (w * h) as usize];
                for (y, row) in l.rows.iter().enumerate().take(h as usize) {
                    for (x, ch) in row.chars().enumerate() {
                        if x >= w as usize {
                            break;
                        }
                        px[y * w as usize + x] = pal.idx_of_char(ch).with_context(|| {
                            format!("char '{ch}' not in palette '{}' (layer {})", pal.def.name, l.name)
                        })?;
                    }
                }
                layers.push(Layer {
                    name: l.name,
                    visible: l.visible,
                    opacity: l.opacity,
                    px,
                });
            }
            frames.push(Frame {
                name: fr.name,
                duration_ms: fr.duration_ms,
                layers,
            });
        }
        if frames.is_empty() {
            bail!("sprite has no frames")
        }
        Ok(Sprite {
            name: f.name,
            w,
            h,
            palette: f.palette,
            mirror: if f.mirror.is_empty() { "none".into() } else { f.mirror },
            anchor: f.anchor,
            frames,
            anims: f.anims,
            notes: f.notes,
        })
    }

    pub fn write(&self, path: &Path, pal: &Pal) -> Result<()> {
        let rows = |px: &[u8]| -> Vec<String> {
            px.chunks(self.w as usize)
                .map(|r| r.iter().map(|&i| pal.char_of(i)).collect())
                .collect()
        };
        let f = SpriteFile {
            format: "pixelforge/1".into(),
            name: self.name.clone(),
            w: self.w,
            h: self.h,
            palette: self.palette.clone(),
            mirror: self.mirror.clone(),
            anchor: self.anchor,
            anims: self.anims.clone(),
            notes: self.notes.clone(),
            frames: self
                .frames
                .iter()
                .map(|fr| FrameFile {
                    name: fr.name.clone(),
                    duration_ms: fr.duration_ms,
                    layers: fr
                        .layers
                        .iter()
                        .map(|l| LayerFile {
                            name: l.name.clone(),
                            visible: l.visible,
                            opacity: l.opacity,
                            rows: rows(&l.px),
                        })
                        .collect(),
                })
                .collect(),
        };
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(&f)?)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn layer_names(&self) -> Vec<String> {
        self.frames[0].layers.iter().map(|l| l.name.clone()).collect()
    }

    pub fn layer_index(&self, name: &str) -> Result<usize> {
        self.frames[0]
            .layers
            .iter()
            .position(|l| l.name == name)
            .with_context(|| format!("no layer '{name}' (layers: {})", self.layer_names().join(", ")))
    }

    /// Default drawing layer: the top-most layer that is not outline/shadow.
    pub fn default_layer(&self) -> usize {
        let ls = &self.frames[0].layers;
        (0..ls.len())
            .rev()
            .find(|&i| ls[i].name != OUTLINE && ls[i].name != SHADOW)
            .unwrap_or(0)
    }

    /// Find or create a layer in every frame (keeps layer structure identical across frames).
    pub fn ensure_layer(&mut self, name: &str, at_bottom: bool) -> usize {
        if let Ok(i) = self.layer_index(name) {
            return i;
        }
        let n = (self.w * self.h) as usize;
        for fr in &mut self.frames {
            let l = Layer {
                name: name.into(),
                visible: true,
                opacity: 255,
                px: vec![0; n],
            };
            if at_bottom {
                fr.layers.insert(0, l)
            } else {
                fr.layers.push(l)
            }
        }
        if at_bottom { 0 } else { self.frames[0].layers.len() - 1 }
    }

    /// Opaque union of visible layers (skipping the named ones).
    pub fn mask(&self, frame: usize, skip: &[&str]) -> Vec<bool> {
        let mut m = vec![false; (self.w * self.h) as usize];
        for l in &self.frames[frame].layers {
            if !l.visible || skip.contains(&l.name.as_str()) {
                continue;
            }
            for (i, &v) in l.px.iter().enumerate() {
                if v != 0 {
                    m[i] = true;
                }
            }
        }
        m
    }

    /// Top-most visible palette index per pixel.
    pub fn flat(&self, frame: usize) -> Vec<u8> {
        let mut out = vec![0u8; (self.w * self.h) as usize];
        for l in &self.frames[frame].layers {
            if !l.visible {
                continue;
            }
            for (i, &v) in l.px.iter().enumerate() {
                if v != 0 {
                    out[i] = v;
                }
            }
        }
        out
    }

    pub fn bbox(&self, mask: &[bool]) -> Option<(i32, i32, i32, i32)> {
        let w = self.w as i32;
        let mut b: Option<(i32, i32, i32, i32)> = None;
        for (i, &m) in mask.iter().enumerate() {
            if m {
                let (x, y) = (i as i32 % w, i as i32 / w);
                b = Some(match b {
                    None => (x, y, x, y),
                    Some((a, c, d, e)) => (a.min(x), c.min(y), d.max(x), e.max(y)),
                });
            }
        }
        b
    }
}

fn keep() -> String {
    "_".into()
}
fn half() -> f32 {
    0.5
}
fn bayer4() -> String {
    "bayer4".into()
}
fn shadow_op() -> u8 {
    150
}
fn tru() -> bool {
    true
}

/// One drawing operation. Colors: palette char ("4"), color name ("stone"), "#hex" (nearest) or "." (transparent).
#[derive(Deserialize, Serialize, schemars::JsonSchema, Clone, Debug)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    /// Paint rows of palette chars with the top-left at (x,y). '.' = transparent (erases), '_' = keep the existing pixel.
    Grid {
        #[serde(default)]
        x: i32,
        #[serde(default)]
        y: i32,
        rows: Vec<String>,
    },
    /// Set single pixels: points = [[x,y],...]
    Px { c: String, points: Vec<[i32; 2]> },
    Line {
        c: String,
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
    },
    Rect {
        c: String,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        #[serde(default = "tru")]
        fill: bool,
    },
    /// Ellipse with float center/radii in pixel units (cx=8,rx=4 on a 16px canvas covers x=4..11).
    Ellipse {
        c: String,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        #[serde(default = "tru")]
        fill: bool,
    },
    /// Flood fill (4-connected) of the same-color region containing (x,y) on this layer.
    Fill { c: String, x: i32, y: i32 },
    /// Ordered dither: pixels get c2 where level > pattern threshold, else c1 ("_" = keep). Area defaults to the whole canvas.
    /// level 0..1 = share of c2; with level_to + direction (down/up/left/right) it becomes a gradient.
    /// pattern: bayer4 | bayer2 | checker | hlines | vlines. only_opaque: touch only non-transparent pixels (shading).
    Dither {
        #[serde(default = "keep")]
        c1: String,
        c2: String,
        x: Option<i32>,
        y: Option<i32>,
        w: Option<i32>,
        h: Option<i32>,
        #[serde(default = "half")]
        level: f32,
        level_to: Option<f32>,
        direction: Option<String>,
        #[serde(default = "bayer4")]
        pattern: String,
        #[serde(default)]
        only_opaque: bool,
    },
    /// Clear this layer.
    Clear {},
    /// Replace one color by another on this layer (recolor variants, e.g. poison -> blood).
    Replace { from: String, to: String },
    /// Move the layer content (wrap = wrap around edges).
    Shift {
        dx: i32,
        dy: i32,
        #[serde(default)]
        wrap: bool,
    },
    /// Flip the layer: axis "x" (left-right) or "y" (up-down).
    Flip { axis: String },
    /// Make the layer symmetric by copying one half mirrored: axis "x" (from "left" default or "right"), axis "y" (from "top" or "bottom").
    Symmetrize { axis: String, from: Option<String> },
    /// 1px outline around everything visible, written to layer "outline". c defaults to the darkest color. diagonal = 8-neighbourhood.
    /// rim = lighter color for the outline on the lit side (top/left): separates dark sprites from the dark dungeon background.
    Outline {
        c: Option<String>,
        rim: Option<String>,
        #[serde(default)]
        diagonal: bool,
        #[serde(default = "tru")]
        all_frames: bool,
    },
    /// Drop shadow ellipse under the sprite on layer "shadow" (bottom, semi-transparent). rx/ry default from the sprite width.
    Shadow {
        c: Option<String>,
        rx: Option<f32>,
        ry: Option<f32>,
        #[serde(default)]
        dy: f32,
        #[serde(default = "shadow_op")]
        opacity: u8,
        #[serde(default = "tru")]
        all_frames: bool,
    },
}

struct Buf<'a> {
    w: i32,
    h: i32,
    px: &'a mut [u8],
}

impl Buf<'_> {
    fn get(&self, x: i32, y: i32) -> Option<u8> {
        (x >= 0 && y >= 0 && x < self.w && y < self.h).then(|| self.px[(y * self.w + x) as usize])
    }
    fn set(&mut self, x: i32, y: i32, v: u8) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            self.px[(y * self.w + x) as usize] = v;
        }
    }
}

pub fn ellipse_inside(x: i32, y: i32, cx: f32, cy: f32, rx: f32, ry: f32) -> bool {
    let (dx, dy) = (
        (x as f32 + 0.5 - cx) / rx.max(0.01),
        (y as f32 + 0.5 - cy) / ry.max(0.01),
    );
    dx * dx + dy * dy <= 1.0 + 1e-4
}

fn line_points(x0: i32, y0: i32, x1: i32, y1: i32) -> Vec<(i32, i32)> {
    let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
    let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
    let (mut x, mut y, mut err) = (x0, y0, dx + dy);
    let mut out = Vec::new();
    loop {
        out.push((x, y));
        if x == x1 && y == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
    out
}

pub fn threshold(pattern: &str, x: i32, y: i32) -> f32 {
    const B4: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    const B2: [[u8; 2]; 2] = [[0, 2], [3, 1]];
    let (ux, uy) = (x.rem_euclid(4) as usize, y.rem_euclid(4) as usize);
    match pattern {
        "bayer2" => (B2[uy % 2][ux % 2] as f32 + 0.5) / 4.0,
        "checker" => {
            if (x + y).rem_euclid(2) == 0 {
                0.25
            } else {
                0.75
            }
        }
        "hlines" => {
            if y.rem_euclid(2) == 0 {
                0.25
            } else {
                0.75
            }
        }
        "vlines" => {
            if x.rem_euclid(2) == 0 {
                0.25
            } else {
                0.75
            }
        }
        _ => (B4[uy][ux] as f32 + 0.5) / 16.0,
    }
}

fn mirror_points(x: i32, y: i32, w: i32, h: i32, mode: &str) -> Vec<(i32, i32)> {
    match mode {
        "x" => vec![(w - 1 - x, y)],
        "y" => vec![(x, h - 1 - y)],
        "xy" => vec![(w - 1 - x, y), (x, h - 1 - y), (w - 1 - x, h - 1 - y)],
        _ => vec![],
    }
}

/// Apply one op to (frame, layer). Returns a short log line.
pub fn apply(sp: &mut Sprite, pal: &Pal, frame: usize, layer: usize, op: &Op) -> Result<String> {
    let (w, h) = (sp.w as i32, sp.h as i32);
    match op {
        Op::Outline {
            c,
            rim,
            diagonal,
            all_frames,
        } => {
            let col = match c {
                Some(c) => pal.resolve(c)?,
                None => pal.darkest(),
            };
            let rim = rim.as_deref().map(|r| pal.resolve(r)).transpose()?;
            let li = sp.ensure_layer(OUTLINE, false);
            let frames: Vec<usize> = if *all_frames {
                (0..sp.frames.len()).collect()
            } else {
                vec![frame]
            };
            let mut count = 0;
            for f in frames {
                let m = sp.mask(f, &[OUTLINE, SHADOW]);
                let px = &mut sp.frames[f].layers[li].px;
                px.iter_mut().for_each(|v| *v = 0);
                for y in 0..h {
                    for x in 0..w {
                        if m[(y * w + x) as usize] {
                            continue;
                        }
                        let mut nb = vec![(0, -1), (0, 1), (-1, 0), (1, 0)];
                        if *diagonal {
                            nb.extend([(-1, -1), (1, -1), (-1, 1), (1, 1)]);
                        }
                        let hit = nb.iter().any(|(dx, dy)| {
                            let (nx, ny) = (x + dx, y + dy);
                            nx >= 0 && ny >= 0 && nx < w && ny < h && m[(ny * w + nx) as usize]
                        });
                        if hit {
                            let at = |dx: i32, dy: i32| {
                                let (nx, ny) = (x + dx, y + dy);
                                nx >= 0 && ny >= 0 && nx < w && ny < h && m[(ny * w + nx) as usize]
                            };
                            // shape to the right/below => this pixel sits on the lit top/left side
                            let lit = at(1, 0) || at(0, 1);
                            px[(y * w + x) as usize] = match rim {
                                Some(r) if lit => r,
                                _ => col,
                            };
                            count += 1;
                        }
                    }
                }
            }
            return Ok(format!("outline: {count} px in '{OUTLINE}' layer"));
        }
        Op::Shadow {
            c,
            rx,
            ry,
            dy,
            opacity,
            all_frames,
        } => {
            let col = match c {
                Some(c) => pal.resolve(c)?,
                None => pal.darkest(),
            };
            let li = sp.ensure_layer(SHADOW, true);
            let frames: Vec<usize> = if *all_frames {
                (0..sp.frames.len()).collect()
            } else {
                vec![frame]
            };
            // shadow geometry from the first frame so it does not jitter in animations
            let m0 = sp.mask(frames[0], &[SHADOW, OUTLINE]);
            let Some((x0, _y0, x1, y1)) = sp.bbox(&m0) else {
                bail!("shadow: sprite is empty")
            };
            let cx = (x0 + x1 + 1) as f32 / 2.0;
            let rxv = rx.unwrap_or(((x1 - x0 + 1) as f32 * 0.42).max(2.0));
            let ryv = ry.unwrap_or((rxv * 0.32).max(1.0));
            let cy = (y1 as f32 + 0.5 + dy).min(h as f32 - ryv);
            for f in frames {
                let l = &mut sp.frames[f].layers[li];
                l.opacity = *opacity;
                for y in 0..h {
                    for x in 0..w {
                        l.px[(y * w + x) as usize] = if ellipse_inside(x, y, cx, cy, rxv, ryv) { col } else { 0 };
                    }
                }
            }
            return Ok(format!(
                "shadow: ellipse c=({cx:.1},{cy:.1}) r=({rxv:.1},{ryv:.1}) opacity {opacity}"
            ));
        }
        _ => {}
    }

    let mirrorable = matches!(
        op,
        Op::Grid { .. }
            | Op::Px { .. }
            | Op::Line { .. }
            | Op::Rect { .. }
            | Op::Ellipse { .. }
            | Op::Fill { .. }
            | Op::Dither { .. }
    );
    let mode = sp.mirror.clone();
    let px = &mut sp.frames[frame].layers[layer].px;
    let before = (mirrorable && mode != "none").then(|| px.clone());
    let mut b = Buf { w, h, px };
    let msg = match op {
        Op::Grid { x, y, rows } => {
            let mut n = 0;
            for (dy, row) in rows.iter().enumerate() {
                for (dx, ch) in row.chars().enumerate() {
                    if ch == '_' {
                        continue;
                    }
                    let v = if ch == ' ' {
                        0
                    } else {
                        pal.idx_of_char(ch)
                            .with_context(|| format!("grid row {dy}: char '{ch}' not in palette"))?
                    };
                    b.set(x + dx as i32, y + dy as i32, v);
                    n += 1;
                }
            }
            format!("grid: {} rows, {n} px", rows.len())
        }
        Op::Px { c, points } => {
            let v = pal.resolve(c)?;
            for p in points {
                b.set(p[0], p[1], v);
            }
            format!("px: {} points", points.len())
        }
        Op::Line { c, x0, y0, x1, y1 } => {
            let v = pal.resolve(c)?;
            let pts = line_points(*x0, *y0, *x1, *y1);
            for (x, y) in &pts {
                b.set(*x, *y, v);
            }
            format!("line: {} px", pts.len())
        }
        Op::Rect {
            c,
            x,
            y,
            w: rw,
            h: rh,
            fill,
        } => {
            let v = pal.resolve(c)?;
            for yy in *y..y + rh {
                for xx in *x..x + rw {
                    if *fill || yy == *y || yy == y + rh - 1 || xx == *x || xx == x + rw - 1 {
                        b.set(xx, yy, v);
                    }
                }
            }
            "rect".into()
        }
        Op::Ellipse {
            c,
            cx,
            cy,
            rx,
            ry,
            fill,
        } => {
            let v = pal.resolve(c)?;
            let ins = |x: i32, y: i32| ellipse_inside(x, y, *cx, *cy, *rx, *ry);
            for y in 0..h {
                for x in 0..w {
                    if ins(x, y) && (*fill || !(ins(x - 1, y) && ins(x + 1, y) && ins(x, y - 1) && ins(x, y + 1))) {
                        b.set(x, y, v);
                    }
                }
            }
            "ellipse".into()
        }
        Op::Fill { c, x, y } => {
            let v = pal.resolve(c)?;
            let Some(target) = b.get(*x, *y) else {
                bail!("fill: ({x},{y}) outside canvas")
            };
            let mut n = 0;
            if target != v {
                let mut stack = vec![(*x, *y)];
                while let Some((cx, cy)) = stack.pop() {
                    if b.get(cx, cy) == Some(target) {
                        b.set(cx, cy, v);
                        n += 1;
                        stack.extend([(cx + 1, cy), (cx - 1, cy), (cx, cy + 1), (cx, cy - 1)]);
                    }
                }
            }
            format!("fill: {n} px")
        }
        Op::Dither {
            c1,
            c2,
            x,
            y,
            w: dw,
            h: dh,
            level,
            level_to,
            direction,
            pattern,
            only_opaque,
        } => {
            let keep1 = c1 == "_";
            let v1 = if keep1 { 0 } else { pal.resolve(c1)? };
            let v2 = pal.resolve(c2)?;
            let (rx, ry) = (x.unwrap_or(0), y.unwrap_or(0));
            let (rw, rh) = (dw.unwrap_or(w - rx), dh.unwrap_or(h - ry));
            let to = level_to.unwrap_or(*level);
            let dir = direction.as_deref().unwrap_or("none");
            let mut n = 0;
            for yy in ry..ry + rh {
                for xx in rx..rx + rw {
                    let Some(cur) = b.get(xx, yy) else { continue };
                    if *only_opaque && cur == 0 {
                        continue;
                    }
                    let t = match dir {
                        "down" => (yy - ry) as f32 / (rh - 1).max(1) as f32,
                        "up" => 1.0 - (yy - ry) as f32 / (rh - 1).max(1) as f32,
                        "right" => (xx - rx) as f32 / (rw - 1).max(1) as f32,
                        "left" => 1.0 - (xx - rx) as f32 / (rw - 1).max(1) as f32,
                        _ => 0.0,
                    };
                    let lvl = level + (to - level) * t;
                    if lvl > threshold(pattern, xx, yy) {
                        b.set(xx, yy, v2);
                        n += 1;
                    } else if !keep1 {
                        b.set(xx, yy, v1);
                    }
                }
            }
            format!("dither: {n} px of c2")
        }
        Op::Clear {} => {
            b.px.iter_mut().for_each(|v| *v = 0);
            "clear".into()
        }
        Op::Replace { from, to } => {
            let (f, t) = (pal.resolve(from)?, pal.resolve(to)?);
            let mut n = 0;
            for v in b.px.iter_mut() {
                if *v == f {
                    *v = t;
                    n += 1;
                }
            }
            format!("replace: {n} px")
        }
        Op::Shift { dx, dy, wrap } => {
            let old = b.px.to_vec();
            for y in 0..h {
                for x in 0..w {
                    let (mut sx, mut sy) = (x - dx, y - dy);
                    if *wrap {
                        sx = sx.rem_euclid(w);
                        sy = sy.rem_euclid(h);
                    }
                    let v = if sx >= 0 && sy >= 0 && sx < w && sy < h {
                        old[(sy * w + sx) as usize]
                    } else {
                        0
                    };
                    b.px[(y * w + x) as usize] = v;
                }
            }
            format!("shift: {dx},{dy}")
        }
        Op::Flip { axis } => {
            let old = b.px.to_vec();
            for y in 0..h {
                for x in 0..w {
                    let (sx, sy) = match axis.as_str() {
                        "y" => (x, h - 1 - y),
                        _ => (w - 1 - x, y),
                    };
                    b.px[(y * w + x) as usize] = old[(sy * w + sx) as usize];
                }
            }
            format!("flip {axis}")
        }
        Op::Symmetrize { axis, from } => {
            let from = from.as_deref().unwrap_or(if axis == "y" { "top" } else { "left" });
            for y in 0..h {
                for x in 0..w {
                    let src = match (axis.as_str(), from) {
                        ("y", "bottom") => (y < h / 2).then_some((x, h - 1 - y)),
                        ("y", _) => (y >= h - h / 2).then_some((x, h - 1 - y)),
                        (_, "right") => (x < w / 2).then_some((w - 1 - x, y)),
                        _ => (x >= w - w / 2).then_some((w - 1 - x, y)),
                    };
                    if let Some((sx, sy)) = src {
                        b.px[(y * w + x) as usize] = b.px[(sy * w + sx) as usize];
                    }
                }
            }
            format!("symmetrize {axis} from {from}")
        }
        Op::Outline { .. } | Op::Shadow { .. } => unreachable!(),
    };
    if let Some(before) = before {
        for i in 0..b.px.len() {
            if b.px[i] != before[i] {
                let (x, y) = (i as i32 % w, i as i32 / w);
                let v = b.px[i];
                for (mx, my) in mirror_points(x, y, w, h, &mode) {
                    b.px[(my * w + mx) as usize] = v;
                }
            }
        }
    }
    Ok(msg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::{Pal, dungeon};

    #[test]
    fn grid_mirror_outline() {
        let pal = Pal::new(dungeon()).unwrap();
        let mut sp = Sprite::new("t", 8, 8, "dungeon", &[]);
        sp.mirror = "x".into();
        apply(
            &mut sp,
            &pal,
            0,
            0,
            &Op::Grid {
                x: 1,
                y: 2,
                rows: vec!["44".into(), "45".into()],
            },
        )
        .unwrap();
        let px = &sp.frames[0].layers[0].px;
        assert_eq!(px[2 * 8 + 1], pal.resolve("4").unwrap());
        assert_eq!(px[2 * 8 + 6], pal.resolve("4").unwrap()); // mirrored
        assert_eq!(px[3 * 8 + 5], pal.resolve("5").unwrap());
        apply(
            &mut sp,
            &pal,
            0,
            0,
            &Op::Outline {
                c: None,
                rim: None,
                diagonal: false,
                all_frames: true,
            },
        )
        .unwrap();
        let li = sp.layer_index(OUTLINE).unwrap();
        assert_eq!(sp.frames[0].layers[li].px[8 + 1], pal.darkest());
    }

    #[test]
    fn fill_and_replace() {
        let pal = Pal::new(dungeon()).unwrap();
        let mut sp = Sprite::new("t", 4, 4, "dungeon", &[]);
        apply(
            &mut sp,
            &pal,
            0,
            0,
            &Op::Fill {
                c: "v".into(),
                x: 0,
                y: 0,
            },
        )
        .unwrap();
        assert!(
            sp.frames[0].layers[0]
                .px
                .iter()
                .all(|&v| v == pal.resolve("v").unwrap())
        );
        apply(
            &mut sp,
            &pal,
            0,
            0,
            &Op::Replace {
                from: "v".into(),
                to: "d".into(),
            },
        )
        .unwrap();
        assert!(
            sp.frames[0].layers[0]
                .px
                .iter()
                .all(|&v| v == pal.resolve("d").unwrap())
        );
    }

    #[test]
    fn roundtrip_file() {
        let pal = Pal::new(dungeon()).unwrap();
        let mut sp = Sprite::new("t", 5, 3, "dungeon", &["a".into(), "b".into()]);
        apply(
            &mut sp,
            &pal,
            0,
            1,
            &Op::Line {
                c: "y".into(),
                x0: 0,
                y0: 0,
                x1: 4,
                y1: 2,
            },
        )
        .unwrap();
        let dir = std::env::temp_dir().join("pixelforge_test_rt.pf.json");
        sp.write(&dir, &pal).unwrap();
        let back = Sprite::read(&dir, &pal).unwrap();
        assert_eq!(back.frames[0].layers[1].px, sp.frames[0].layers[1].px);
    }
}
