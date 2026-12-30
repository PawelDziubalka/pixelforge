//! Tool implementations shared by the MCP server and the CLI.
use crate::atlas;
use crate::config::{self, Config, Roots};
use crate::import::{self, ImportOpts};
use crate::lock::{self, FileLock};
use crate::palette::{self, PColor, Pal, Palette};
use crate::render::{self, PreviewOpts, SheetItem};
use crate::sprite::{self, Op, Sprite};
use anyhow::{Context, Result, bail};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;
use std::path::{Path, PathBuf};

pub struct Out {
    pub text: String,
    pub images: Vec<Vec<u8>>,
}

impl Out {
    fn text(t: impl Into<String>) -> Out {
        Out {
            text: t.into(),
            images: vec![],
        }
    }
    fn img(mut self, png: Vec<u8>) -> Out {
        self.images.push(png);
        self
    }
}

fn yes() -> bool {
    true
}
fn one() -> u32 {
    1
}
fn dungeon() -> String {
    "dungeon".into()
}
fn auto() -> String {
    "auto".into()
}
fn mode() -> String {
    "mode".into()
}
fn center() -> String {
    "center".into()
}
fn tol() -> f32 {
    0.08
}
fn half() -> f32 {
    0.5
}
fn max_size() -> u32 {
    2048
}

#[derive(Deserialize, JsonSchema)]
pub struct PaletteShow {
    /// Palette name, e.g. "dungeon"
    pub name: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct PaletteDefine {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Start from an existing palette and append/override colors (by char)
    pub base: Option<String>,
    pub colors: Vec<PColor>,
}

#[derive(Deserialize, JsonSchema)]
pub struct SpriteNew {
    /// Asset id (e.g. "poison_dagger") or a path ending in .pf.json
    pub name: String,
    /// Width in pixels (typical: 16, 24, 32, 48, 64)
    pub w: u32,
    pub h: u32,
    #[serde(default = "dungeon")]
    pub palette: String,
    /// Live mirroring of drawing ops: "none" (default), "x" (left-right symmetry), "y", "xy"
    pub mirror: Option<String>,
    /// Pivot [x,y]; default bottom-center
    pub anchor: Option<[i32; 2]>,
    /// Layer names bottom->top (default ["base"])
    #[serde(default)]
    pub layers: Vec<String>,
    #[serde(default)]
    pub overwrite: bool,
    #[serde(default)]
    pub notes: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct SpriteDraw {
    /// Sprite name (in the work dir) or path to a .pf.json
    pub sprite: String,
    #[serde(default)]
    pub frame: usize,
    /// Layer name (default: top-most drawing layer)
    pub layer: Option<String>,
    /// Operations applied in order
    pub ops: Vec<Op>,
    /// Return a zoomed preview image (default true)
    #[serde(default = "yes")]
    pub preview: bool,
    pub scale: Option<u32>,
    /// Preview background: dungeon (default), checker, game, #hex
    pub bg: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct SpriteLayers {
    pub sprite: String,
    /// list | add | remove | rename | show | hide | opacity | up | down | merge_down
    pub action: String,
    pub name: Option<String>,
    pub new_name: Option<String>,
    pub opacity: Option<u8>,
    /// For add: insert at the bottom instead of the top
    #[serde(default)]
    pub bottom: bool,
}

#[derive(Deserialize, JsonSchema)]
pub struct SpriteFrames {
    pub sprite: String,
    /// list | add (copy of `from`, default last) | remove | flash (copy of `from` with every opaque pixel set to `color`, default white) | duration | anim (define animation `anim` = `frames`) | anim_remove
    pub action: String,
    pub index: Option<usize>,
    pub from: Option<usize>,
    pub name: Option<String>,
    pub duration_ms: Option<u32>,
    pub color: Option<String>,
    pub anim: Option<String>,
    pub frames: Option<Vec<usize>>,
    #[serde(default = "yes")]
    pub preview: bool,
}

#[derive(Deserialize, JsonSchema)]
pub struct SpriteMeta {
    pub sprite: String,
    pub mirror: Option<String>,
    pub anchor: Option<[i32; 2]>,
    pub notes: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct SpritePreview {
    pub sprite: String,
    /// Frame index (default 0); ignored with all_frames
    pub frame: Option<usize>,
    /// Show every frame side by side (animation strip)
    #[serde(default)]
    pub all_frames: bool,
    /// 3x3 tiling preview (walls/floors)
    #[serde(default)]
    pub tile: bool,
    /// Zoom (default 6, reduced automatically for big images)
    pub scale: Option<u32>,
    pub bg: Option<String>,
    /// Pixel grid lines (helps counting pixels)
    #[serde(default)]
    pub grid: bool,
    /// Also save the preview PNG here (relative = work/out)
    pub save: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct SpriteShow {
    pub sprite: String,
    #[serde(default)]
    pub frame: usize,
    /// Layer name; default = flattened view of visible layers
    pub layer: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct SpriteCopy {
    pub from: String,
    /// New name or path (.pf.json); the asset name becomes the file stem
    pub to: String,
    #[serde(default)]
    pub overwrite: bool,
    /// Recolor pairs applied to every layer and frame, e.g. [["v","d"],["V","D"]] (poison -> blood)
    #[serde(default)]
    pub recolor: Vec<[String; 2]>,
}

#[derive(Deserialize, JsonSchema)]
pub struct SpriteName {
    pub sprite: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct ImageImport {
    /// Source image (PNG/JPEG/WebP), e.g. output of the local AI generator
    pub path: String,
    /// New sprite name (or path .pf.json)
    pub name: String,
    pub w: u32,
    pub h: u32,
    #[serde(default = "dungeon")]
    pub palette: String,
    /// "auto" = remove the flat background touching the borders, "none", or "#hex" key color
    #[serde(default = "auto")]
    pub bg: String,
    /// Background tolerance (OKLab distance): 0.04 strict .. 0.15 loose
    #[serde(default = "tol")]
    pub tol: f32,
    /// Remove enclosed background pockets too
    #[serde(default = "yes")]
    pub holes: bool,
    #[serde(default = "yes")]
    pub trim: bool,
    /// "mode" (default, majority palette color per block - best for AI images), "average", "nearest"
    #[serde(default = "mode")]
    pub method: String,
    /// 0 = off, up to 1: ordered dithering (method average/nearest)
    #[serde(default)]
    pub dither: f32,
    /// Restrict to these palette colors (chars, names or a string of chars like "3456")
    #[serde(default)]
    pub colors: Vec<String>,
    /// "center" (default) or "bottom" (characters standing on the ground)
    #[serde(default = "center")]
    pub align: String,
    /// Empty margin kept around the art (default 1, room for the outline)
    #[serde(default = "one")]
    pub pad: u32,
    /// Minimal opaque share of a block (0..1) to become a pixel
    #[serde(default = "half")]
    pub coverage: f32,
    /// Add a 1px outline with this color (e.g. "0"); omit for none. The outline color is then kept out of the fill.
    pub outline: Option<String>,
    /// Lighter outline color on the lit (top/left) side, e.g. "3" or "5" - keeps dark sprites readable on the dark game background
    pub rim: Option<String>,
    /// Strip the source's own thick dark outline before reducing (default true; set false for dark, outline-less art)
    #[serde(default = "yes")]
    pub strip_outline: bool,
    /// Split the source into [cols, rows] cells = animation frames (common scale)
    pub cells: Option<[u32; 2]>,
    /// Append the result as new frame(s) to this existing sprite instead of creating one
    pub into: Option<String>,
    #[serde(default)]
    pub overwrite: bool,
}

#[derive(Deserialize, JsonSchema)]
pub struct SheetVariants {
    /// Sprite names/paths (optionally "name@frame") or image paths (.png/.jpg/.webp); numbered #1.. in order
    pub items: Vec<String>,
    /// Output PNG (relative = work/out); default work/out/variants.png
    pub out: Option<String>,
    pub bg: Option<String>,
    /// Show each sprite tiled 3x3 (for tiles)
    #[serde(default)]
    pub tile: bool,
    /// Add 1x and 2x real-size strips under pixel art (default true)
    #[serde(default = "yes")]
    pub real_size: bool,
}

#[derive(Deserialize, JsonSchema)]
pub struct ExportPng {
    pub sprite: String,
    /// Output PNG path (relative = work/out)
    pub out: String,
    /// Frame (default 0)
    pub frame: Option<usize>,
    /// Export all frames as a horizontal strip
    #[serde(default)]
    pub strip: bool,
    /// Integer upscale (default 1; the game should scale with imageSmoothingEnabled=false instead)
    #[serde(default = "one")]
    pub scale: u32,
}

#[derive(Deserialize, JsonSchema)]
pub struct AtlasPack {
    /// Atlas name, e.g. "icons", "monsters", "tiles"
    pub atlas: String,
    /// Directory for <atlas>.png and <atlas>.json
    pub out_dir: String,
    /// Sprite names/paths, directories (all *.pf.json and *.png inside) or PNG files
    pub sources: Vec<String>,
    #[serde(default = "one")]
    pub padding: u32,
    #[serde(default = "max_size")]
    pub max_size: u32,
    /// Game manifest JSON to create/update (atlas entry + assets)
    pub manifest: Option<String>,
}

pub struct Core {
    pub home: PathBuf,
    roots: Roots,
}

fn name_from_path(p: &Path) -> String {
    let f = p
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    f.trim_end_matches(".json").trim_end_matches(".pf").to_string()
}

fn valid_mirror(m: &str) -> Result<()> {
    if !["none", "x", "y", "xy"].contains(&m) {
        bail!("mirror must be none, x, y or xy")
    }
    Ok(())
}

impl Core {
    pub fn new(cfg: &Config) -> Result<Core> {
        let home = cfg.home();
        for d in ["sprites", "palettes", "out"] {
            std::fs::create_dir_all(home.join(d)).with_context(|| format!("creating {}", home.display()))?;
        }
        let roots = Roots::new(&home, &cfg.extra_roots())?;
        Ok(Core { home, roots })
    }

    /// Sprite name (in the work dir) or a `.pf.json` path inside the allowed folders.
    pub fn sprite_path(&self, s: &str) -> Result<PathBuf> {
        if s.ends_with(".pf.json") || s.contains('/') || s.contains('\\') {
            self.roots.check(Path::new(s))
        } else if s.is_empty() || s.contains(':') {
            bail!("bad sprite name '{s}'")
        } else {
            Ok(self.home.join("sprites").join(format!("{s}.pf.json")))
        }
    }

    /// Output file or folder: relative to `<work dir>/out`, or absolute inside the allowed folders.
    fn out_path(&self, s: &str) -> Result<PathBuf> {
        let p = PathBuf::from(s);
        self.roots.check(&if p.is_absolute() {
            p
        } else {
            self.home.join("out").join(p)
        })
    }

    /// Input file or folder (images, atlas sources) inside the allowed folders.
    fn in_path(&self, s: &str) -> Result<PathBuf> {
        self.roots.check(Path::new(s))
    }

    fn pal(&self, name: &str) -> Result<Pal> {
        palette::load(&self.home, name)
    }

    fn load(&self, s: &str) -> Result<(Sprite, Pal, PathBuf)> {
        let path = self.sprite_path(s)?;
        let pal = self.pal(&sprite::read_palette_name(&path).with_context(|| format!("sprite '{s}' not found"))?)?;
        let sp = Sprite::read(&path, &pal)?;
        Ok((sp, pal, path))
    }

    /// `load` for a tool that writes the sprite back. Keep the lock until after `write`, drop it before rendering.
    fn load_locked(&self, s: &str) -> Result<(Sprite, Pal, PathBuf, FileLock)> {
        let path = self.sprite_path(s)?;
        if !path.is_file() {
            bail!("sprite '{s}' not found") // before locking: no lock files for mistyped names
        }
        let lock = lock::acquire(&path)?;
        let (sp, pal, path) = self.load(s)?;
        Ok((sp, pal, path, lock))
    }

    fn preview_png(&self, sp: &Sprite, pal: &Pal, frames: &[usize], o: &PreviewOpts) -> Result<Vec<u8>> {
        render::png(&render::preview(sp, pal, frames, o), false)
    }

    fn summary(sp: &Sprite) -> String {
        let anims = if sp.anims.is_empty() {
            String::new()
        } else {
            format!(
                " anims={{{}}}",
                sp.anims
                    .iter()
                    .map(|(k, v)| format!("{k}:{v:?}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        format!(
            "{} {}x{} palette={} mirror={} anchor={:?} frames={} layers=[{}]{}",
            sp.name,
            sp.w,
            sp.h,
            sp.palette,
            sp.mirror,
            sp.anchor,
            sp.frames.len(),
            sp.layer_names().join(", "),
            anims
        )
    }

    // ---------- palettes ----------

    pub fn palette_list(&self) -> Result<Out> {
        let l = palette::list(&self.home);
        Ok(Out::text(
            l.iter()
                .map(|(n, c, b)| format!("{n} ({c} colors{})", if *b { ", builtin" } else { "" }))
                .collect::<Vec<_>>()
                .join("\n"),
        ))
    }

    pub fn palette_show(&self, p: PaletteShow) -> Result<Out> {
        let pal = self.pal(&p.name)?;
        let mut t = format!(
            "palette {} - {}\n'.' = transparent, '_' = keep (grid op)\n",
            pal.def.name, pal.def.description
        );
        for (i, c) in pal.def.colors.iter().enumerate() {
            t.push_str(&format!(
                "{}  {:<14} {}{}",
                c.ch,
                c.name,
                c.hex,
                if i % 2 == 1 { "\n" } else { "    " }
            ));
        }
        Ok(Out::text(t).img(render::png(&render::swatch(&pal), false)?))
    }

    pub fn palette_define(&self, p: PaletteDefine) -> Result<Out> {
        palette::check_name(&p.name)?;
        if palette::builtin().iter().any(|b| b.name == p.name) {
            bail!(
                "'{}' is a builtin palette; pick another name (use base: \"{}\" to extend it)",
                p.name,
                p.name
            )
        }
        let path = self.home.join("palettes").join(format!("{}.json", p.name));
        let _lock = lock::acquire(&path)?; // a palette can extend itself, so reading the base is part of the change
        let mut colors: Vec<PColor> = match &p.base {
            Some(b) => self.pal(b)?.def.colors,
            None => vec![],
        };
        for c in p.colors {
            if let Some(e) = colors.iter_mut().find(|e| e.ch == c.ch) {
                *e = c;
            } else {
                colors.push(c);
            }
        }
        let def = Palette {
            name: p.name.clone(),
            description: p.description,
            colors,
        };
        let pal = Pal::new(def.clone())?;
        std::fs::write(&path, serde_json::to_string_pretty(&def)?)?;
        Ok(Out::text(format!(
            "saved palette {} ({} colors) to {}",
            p.name,
            pal.n() - 1,
            path.display()
        ))
        .img(render::png(&render::swatch(&pal), false)?))
    }

    // ---------- sprites ----------

    pub fn sprite_new(&self, p: SpriteNew) -> Result<Out> {
        if p.w == 0 || p.h == 0 || p.w > 512 || p.h > 512 {
            bail!("size must be 1..512")
        }
        let path = self.sprite_path(&p.name)?;
        let _lock = lock::acquire(&path)?;
        if path.exists() && !p.overwrite {
            bail!(
                "sprite '{}' exists (overwrite: true to replace, or sprite_copy)",
                p.name
            )
        }
        let pal = self.pal(&p.palette)?;
        let mut sp = Sprite::new(&name_from_path(&path), p.w, p.h, &p.palette, &p.layers);
        if let Some(m) = p.mirror {
            valid_mirror(&m)?;
            sp.mirror = m;
        }
        if let Some(a) = p.anchor {
            sp.anchor = a;
        }
        sp.notes = p.notes;
        sp.write(&path, &pal)?;
        Ok(Out::text(format!(
            "created {} at {}",
            Self::summary(&sp),
            path.display()
        )))
    }

    pub fn sprite_list(&self) -> Result<Out> {
        let mut lines = vec![];
        let mut entries: Vec<_> = std::fs::read_dir(self.home.join("sprites"))?.flatten().collect();
        entries.sort_by_key(|e| std::cmp::Reverse(e.metadata().and_then(|m| m.modified()).ok()));
        for e in entries {
            let path = e.path();
            if !path.to_string_lossy().ends_with(".pf.json") {
                continue;
            }
            match sprite::read_palette_name(&path)
                .and_then(|pn| self.pal(&pn))
                .and_then(|pal| Sprite::read(&path, &pal))
            {
                Ok(sp) => lines.push(Self::summary(&sp)),
                Err(err) => lines.push(format!("{} (unreadable: {err})", path.display())),
            }
        }
        Ok(Out::text(if lines.is_empty() {
            format!("no sprites in {}", self.home.join("sprites").display())
        } else {
            lines.join("\n")
        }))
    }

    pub fn sprite_draw(&self, p: SpriteDraw) -> Result<Out> {
        let (mut sp, pal, path, lock) = self.load_locked(&p.sprite)?;
        if p.frame >= sp.frames.len() {
            bail!("frame {} out of range (0..{})", p.frame, sp.frames.len() - 1)
        }
        let layer = match &p.layer {
            Some(n) => match sp.layer_index(n) {
                Ok(i) => i,
                Err(_) => sp.ensure_layer(n, false),
            },
            None => sp.default_layer(),
        };
        // outline/shadow ops insert layers, so re-resolve the drawing layer by name before every op
        let layer_name = sp.frames[0].layers[layer].name.clone();
        let mut log = vec![];
        for (i, op) in p.ops.iter().enumerate() {
            let li = sp.layer_index(&layer_name)?;
            log.push(sprite::apply(&mut sp, &pal, p.frame, li, op).with_context(|| format!("op #{i}"))?);
        }
        sp.write(&path, &pal)?;
        drop(lock);
        let mut out = Out::text(format!(
            "{} | frame {} layer '{}' | {}",
            Self::summary(&sp),
            p.frame,
            layer_name,
            log.join("; ")
        ));
        if p.preview {
            let o = PreviewOpts {
                scale: p.scale,
                bg: p.bg.unwrap_or_else(|| "dungeon".into()),
                ..Default::default()
            };
            out = out.img(self.preview_png(&sp, &pal, &[p.frame], &o)?);
        }
        Ok(out)
    }

    pub fn sprite_layers(&self, p: SpriteLayers) -> Result<Out> {
        let (mut sp, pal, path, lock) = self.load_locked(&p.sprite)?;
        let need = |n: &Option<String>| n.clone().context("this action needs 'name'");
        match p.action.as_str() {
            "list" => {}
            "add" => {
                let n = need(&p.name)?;
                if sp.layer_index(&n).is_ok() {
                    bail!("layer '{n}' exists")
                }
                sp.ensure_layer(&n, p.bottom);
            }
            a => {
                let i = sp.layer_index(&need(&p.name)?)?;
                let nl = sp.frames[0].layers.len();
                for fr in &mut sp.frames {
                    match a {
                        "remove" => {
                            if nl == 1 {
                                bail!("cannot remove the last layer")
                            }
                            fr.layers.remove(i);
                        }
                        "rename" => fr.layers[i].name = p.new_name.clone().context("rename needs new_name")?,
                        "show" => fr.layers[i].visible = true,
                        "hide" => fr.layers[i].visible = false,
                        "opacity" => fr.layers[i].opacity = p.opacity.context("opacity needs 'opacity' 0..255")?,
                        "up" if i + 1 < nl => fr.layers.swap(i, i + 1),
                        "down" if i > 0 => fr.layers.swap(i, i - 1),
                        "merge_down" if i > 0 => {
                            let top = fr.layers.remove(i);
                            for (k, &v) in top.px.iter().enumerate() {
                                if v != 0 {
                                    fr.layers[i - 1].px[k] = v;
                                }
                            }
                        }
                        "up" | "down" | "merge_down" => {}
                        _ => bail!("unknown action '{a}'"),
                    }
                }
            }
        }
        sp.write(&path, &pal)?;
        drop(lock);
        let detail: Vec<String> = sp.frames[0]
            .layers
            .iter()
            .map(|l| {
                format!(
                    "{}{}{}",
                    l.name,
                    if l.visible { "" } else { " (hidden)" },
                    if l.opacity < 255 {
                        format!(" opacity {}", l.opacity)
                    } else {
                        String::new()
                    }
                )
            })
            .collect();
        Ok(Out::text(format!("layers bottom->top: {}", detail.join(" | "))))
    }

    pub fn sprite_frames(&self, p: SpriteFrames) -> Result<Out> {
        let (mut sp, pal, path, lock) = self.load_locked(&p.sprite)?;
        let n = sp.frames.len();
        let mut show = vec![];
        match p.action.as_str() {
            "list" => {}
            "add" | "flash" => {
                let from = p.from.unwrap_or(n - 1);
                if from >= n {
                    bail!("from {from} out of range")
                }
                let mut fr = sp.frames[from].clone();
                fr.name = p.name.clone().unwrap_or_else(|| {
                    if p.action == "flash" {
                        "hit".into()
                    } else {
                        n.to_string()
                    }
                });
                if let Some(d) = p.duration_ms {
                    fr.duration_ms = d;
                }
                if p.action == "flash" {
                    let c = match &p.color {
                        Some(c) => pal.resolve(c)?,
                        None => pal.lightest(),
                    };
                    for l in &mut fr.layers {
                        if l.name == sprite::SHADOW {
                            continue;
                        }
                        l.px.iter_mut().filter(|v| **v != 0).for_each(|v| *v = c);
                    }
                }
                let at = p.index.unwrap_or(n).min(n);
                sp.frames.insert(at, fr);
                for v in sp.anims.values_mut() {
                    v.iter_mut().filter(|i| **i >= at).for_each(|i| *i += 1);
                }
                show.push(at);
            }
            "remove" => {
                let i = p.index.context("remove needs index")?;
                if n == 1 || i >= n {
                    bail!("cannot remove frame {i}")
                }
                sp.frames.remove(i);
                for v in sp.anims.values_mut() {
                    v.retain(|&k| k != i);
                    v.iter_mut().filter(|k| **k > i).for_each(|k| *k -= 1);
                }
            }
            "duration" => {
                let d = p.duration_ms.context("duration needs duration_ms")?;
                match p.index {
                    Some(i) => sp.frames.get_mut(i).context("bad index")?.duration_ms = d,
                    None => sp.frames.iter_mut().for_each(|f| f.duration_ms = d),
                }
            }
            "anim" => {
                let a = p
                    .anim
                    .clone()
                    .context("anim needs 'anim' name (idle, walk, attack, hit, open...)")?;
                let fs = p.frames.clone().context("anim needs 'frames'")?;
                if let Some(bad) = fs.iter().find(|&&i| i >= n) {
                    bail!("frame {bad} out of range")
                }
                show = fs.clone();
                sp.anims.insert(a, fs);
            }
            "anim_remove" => {
                sp.anims.remove(&p.anim.clone().context("needs 'anim'")?);
            }
            a => bail!("unknown action '{a}'"),
        }
        sp.write(&path, &pal)?;
        drop(lock);
        let list: Vec<String> = sp
            .frames
            .iter()
            .enumerate()
            .map(|(i, f)| format!("{i}:{}({}ms)", f.name, f.duration_ms))
            .collect();
        let mut out = Out::text(format!("{} | frames {}", Self::summary(&sp), list.join(" ")));
        if p.preview {
            if show.is_empty() {
                show = (0..sp.frames.len()).collect();
            }
            out = out.img(self.preview_png(&sp, &pal, &show, &PreviewOpts::default())?);
        }
        Ok(out)
    }

    pub fn sprite_meta(&self, p: SpriteMeta) -> Result<Out> {
        let (mut sp, pal, path, lock) = self.load_locked(&p.sprite)?;
        if let Some(m) = p.mirror {
            valid_mirror(&m)?;
            sp.mirror = m;
        }
        if let Some(a) = p.anchor {
            sp.anchor = a;
        }
        if let Some(n) = p.notes {
            sp.notes = n;
        }
        sp.write(&path, &pal)?;
        drop(lock);
        Ok(Out::text(Self::summary(&sp)))
    }

    pub fn sprite_preview(&self, p: SpritePreview) -> Result<Out> {
        let (sp, pal, _) = self.load(&p.sprite)?;
        let frames: Vec<usize> = if p.all_frames {
            (0..sp.frames.len()).collect()
        } else {
            vec![p.frame.unwrap_or(0).min(sp.frames.len() - 1)]
        };
        let o = PreviewOpts {
            scale: p.scale,
            bg: p.bg.unwrap_or_else(|| "dungeon".into()),
            tile: p.tile,
            grid: p.grid,
            margin: 2,
        };
        let png = self.preview_png(&sp, &pal, &frames, &o)?;
        let mut text = Self::summary(&sp);
        if let Some(s) = p.save {
            let path = self.out_path(&s)?;
            if let Some(d) = path.parent() {
                std::fs::create_dir_all(d)?;
            }
            std::fs::write(&path, &png)?;
            text.push_str(&format!(" | saved {}", path.display()));
        }
        Ok(Out::text(text).img(png))
    }

    pub fn sprite_show(&self, p: SpriteShow) -> Result<Out> {
        let (sp, pal, path) = self.load(&p.sprite)?;
        let fr = sp.frames.get(p.frame).context("bad frame")?;
        let (label, px) = match &p.layer {
            Some(n) => (format!("layer '{n}'"), fr.layers[sp.layer_index(n)?].px.clone()),
            None => ("flattened".to_string(), sp.flat(p.frame)),
        };
        let w = sp.w as usize;
        let tens: String = (0..w)
            .map(|x| {
                if x % 10 == 0 {
                    char::from_digit((x / 10 % 10) as u32, 10).unwrap()
                } else {
                    ' '
                }
            })
            .collect();
        let ones: String = (0..w).map(|x| char::from_digit((x % 10) as u32, 10).unwrap()).collect();
        let mut t = format!(
            "{}\nfile {}\nframe {} {}:\n   {tens}\n   {ones}\n",
            Self::summary(&sp),
            path.display(),
            p.frame,
            label
        );
        for (y, row) in px.chunks(w).enumerate() {
            t.push_str(&format!(
                "{y:02} {}\n",
                row.iter().map(|&i| pal.char_of(i)).collect::<String>()
            ));
        }
        if !sp.notes.is_empty() {
            t.push_str(&format!("notes: {}\n", sp.notes));
        }
        Ok(Out::text(t))
    }

    pub fn sprite_copy(&self, p: SpriteCopy) -> Result<Out> {
        let (from, to) = (self.sprite_path(&p.from)?, self.sprite_path(&p.to)?);
        if !from.is_file() {
            bail!("sprite '{}' not found", p.from)
        }
        // only the target is locked; the source is read whole because saving is a rename
        let lock = lock::acquire(&to)?;
        let (mut sp, pal, _) = self.load(&p.from)?;
        if to.exists() && !p.overwrite {
            bail!("'{}' exists (overwrite: true)", to.display())
        }
        sp.name = name_from_path(&to);
        let mut n = 0;
        for [a, b] in &p.recolor {
            let (f, t) = (pal.resolve(a)?, pal.resolve(b)?);
            for fr in &mut sp.frames {
                for l in &mut fr.layers {
                    for v in l.px.iter_mut().filter(|v| **v == f) {
                        *v = t;
                        n += 1;
                    }
                }
            }
        }
        sp.write(&to, &pal)?;
        drop(lock);
        let o = PreviewOpts::default();
        Ok(
            Out::text(format!("copied to {} ({n} px recolored)", to.display())).img(self.preview_png(
                &sp,
                &pal,
                &[0],
                &o,
            )?),
        )
    }

    pub fn sprite_delete(&self, p: SpriteName) -> Result<Out> {
        let path = self.sprite_path(&p.sprite)?;
        // compare real locations: a lexical check would let `sprites/../../x` through
        let real = std::fs::canonicalize(&path).with_context(|| format!("sprite {} not found", path.display()))?;
        let sprites = std::fs::canonicalize(self.home.join("sprites"))?;
        if !real.starts_with(&sprites)
            || !real.is_file()
            || !real.to_string_lossy().to_lowercase().ends_with(".pf.json")
        {
            bail!(
                "sprite_delete only removes .pf.json files in {}",
                config::simplify(&sprites).display()
            )
        }
        let path = config::simplify(&real);
        let _lock = lock::acquire(&path)?;
        std::fs::remove_file(&path).with_context(|| format!("deleting {}", path.display()))?;
        Ok(Out::text(format!("deleted {}", path.display())))
    }

    // ---------- import / sheets / export ----------

    pub fn image_import(&self, p: ImageImport) -> Result<Out> {
        let pal_name = match &p.into {
            Some(s) => sprite::read_palette_name(&self.sprite_path(s)?)?,
            None => p.palette.clone(),
        };
        let pal = self.pal(&pal_name)?;
        let o = ImportOpts {
            w: p.w,
            h: p.h,
            bg: p.bg.clone(),
            tol: p.tol,
            holes: p.holes,
            trim: p.trim,
            method: p.method.clone(),
            dither: p.dither,
            allowed: {
                let mut a = pal.resolve_many(&p.colors)?;
                if a.is_empty()
                    && let Some(oc) = &p.outline
                {
                    let oc = pal.resolve(oc)?;
                    a = (1..pal.n() as u8).filter(|&i| i != oc).collect();
                }
                a
            },
            align: p.align.clone(),
            pad: p.pad,
            coverage: p.coverage,
            alpha_threshold: 128,
            strip_outline: p.strip_outline,
        };
        let img = import::load(&self.in_path(&p.path)?.to_string_lossy())?;
        let results = match p.cells {
            Some([c, r]) if c * r > 1 => import::import_cells(img, c, r, &pal, &o)?,
            _ => vec![import::import_image(img, &pal, &o)?],
        };
        // the slow part is done, so the lock is held only while the sprite changes
        let (mut sp, path, lock) = match &p.into {
            Some(s) => {
                let (sp, _, path, lock) = self.load_locked(s)?;
                if sp.w != p.w || sp.h != p.h {
                    bail!("into: sprite is {}x{}, import asked for {}x{}", sp.w, sp.h, p.w, p.h)
                }
                (sp, path, lock)
            }
            None => {
                let path = self.sprite_path(&p.name)?;
                let lock = lock::acquire(&path)?;
                if path.exists() && !p.overwrite {
                    bail!("sprite '{}' exists (overwrite: true or use 'into')", p.name)
                }
                let mut sp = Sprite::new(&name_from_path(&path), p.w, p.h, &pal_name, &[]);
                sp.frames.clear();
                (sp, path, lock)
            }
        };
        let base_layer = if sp.frames.is_empty() { 0 } else { sp.default_layer() };
        let first_new = sp.frames.len();
        for (i, r) in results.iter().enumerate() {
            let mut fr = match sp.frames.last() {
                Some(f) => f.clone(),
                None => sprite::Frame {
                    name: String::new(),
                    duration_ms: 120,
                    layers: vec![sprite::Layer {
                        name: "base".into(),
                        visible: true,
                        opacity: 255,
                        px: vec![],
                    }],
                },
            };
            fr.name = (first_new + i).to_string();
            for (li, l) in fr.layers.iter_mut().enumerate() {
                l.px = if li == base_layer {
                    r.px.clone()
                } else {
                    vec![0; (p.w * p.h) as usize]
                };
            }
            sp.frames.push(fr);
        }
        let mut log = vec![];
        if let Some(c) = &p.outline {
            log.push(sprite::apply(
                &mut sp,
                &pal,
                0,
                0,
                &Op::Outline {
                    c: Some(c.clone()),
                    rim: p.rim.clone(),
                    diagonal: false,
                    all_frames: true,
                },
            )?);
        }
        sp.write(&path, &pal)?;
        drop(lock);
        let frames: Vec<usize> = (first_new..sp.frames.len()).collect();
        let text = format!(
            "{} | {} | {}",
            Self::summary(&sp),
            results
                .iter()
                .map(|r| r.report.clone())
                .collect::<Vec<_>>()
                .join(" || "),
            log.join("; ")
        );
        Ok(Out::text(text).img(self.preview_png(&sp, &pal, &frames, &PreviewOpts::default())?))
    }

    pub fn sheet_variants(&self, p: SheetVariants) -> Result<Out> {
        if p.items.is_empty() {
            bail!("items is empty")
        }
        let mut items = vec![];
        let mut desc = vec![];
        for (i, s) in p.items.iter().enumerate() {
            let lower = s.to_lowercase();
            if [".png", ".jpg", ".jpeg", ".webp"].iter().any(|e| lower.ends_with(e)) {
                items.push(SheetItem {
                    img: import::load(&self.in_path(s)?.to_string_lossy())?,
                    pixel: false,
                });
                desc.push(format!("#{} {s}", i + 1));
            } else {
                let (name, frame) = match s.rsplit_once('@') {
                    Some((n, f)) if f.parse::<usize>().is_ok() => (n, f.parse().unwrap()),
                    _ => (s.as_str(), 0usize),
                };
                let (sp, pal, path) = self.load(name)?;
                let img = render::composite(&sp, &pal, frame.min(sp.frames.len() - 1));
                // small raw images (<=128px) still count as pixel art
                items.push(SheetItem { img, pixel: true });
                desc.push(format!(
                    "#{} {} ({}x{}, {})",
                    i + 1,
                    sp.name,
                    sp.w,
                    sp.h,
                    path.display()
                ));
            }
        }
        let img = render::sheet(&items, p.bg.as_deref().unwrap_or("dungeon"), p.tile, p.real_size);
        let png = render::png(&img, false)?;
        let out = self.out_path(p.out.as_deref().unwrap_or("variants.png"))?;
        if let Some(d) = out.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(&out, &png)?;
        Ok(Out::text(format!("sheet saved to {}\n{}", out.display(), desc.join("\n"))).img(png))
    }

    pub fn export_png(&self, p: ExportPng) -> Result<Out> {
        let (sp, pal, _) = self.load(&p.sprite)?;
        let frames: Vec<usize> = if p.strip {
            (0..sp.frames.len()).collect()
        } else {
            vec![p.frame.unwrap_or(0).min(sp.frames.len() - 1)]
        };
        let mut img = image::RgbaImage::new(sp.w * frames.len() as u32, sp.h);
        for (k, &f) in frames.iter().enumerate() {
            image::imageops::replace(&mut img, &render::composite(&sp, &pal, f), (k as u32 * sp.w) as i64, 0);
        }
        let img = render::scale_nn(&img, p.scale.max(1));
        let png = render::png(&img, true)?;
        let out = self.out_path(&p.out)?;
        if let Some(d) = out.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(&out, &png)?;
        Ok(Out::text(format!(
            "exported {}x{} PNG ({} bytes) to {}",
            img.width(),
            img.height(),
            png.len(),
            out.display()
        )))
    }

    pub fn atlas_pack(&self, p: AtlasPack) -> Result<Out> {
        let mut files: Vec<PathBuf> = vec![];
        for s in &p.sources {
            let lower = s.to_lowercase();
            if lower.ends_with(".png") {
                files.push(self.in_path(s)?);
                continue;
            }
            let pb = if lower.ends_with(".pf.json") || s.contains(['/', '\\']) {
                self.in_path(s)?
            } else {
                self.sprite_path(s)?
            };
            if pb.is_dir() {
                let mut v: Vec<PathBuf> = std::fs::read_dir(&pb)?
                    .flatten()
                    .map(|e| e.path())
                    .filter(|f| {
                        let n = f.to_string_lossy().to_lowercase();
                        n.ends_with(".pf.json") || n.ends_with(".png")
                    })
                    .collect();
                v.sort();
                files.extend(v);
            } else {
                files.push(pb);
            }
        }
        if files.is_empty() {
            bail!("no sources found")
        }
        let mut items = vec![];
        let mut assets = vec![];
        for f in &files {
            let lower = f.to_string_lossy().to_lowercase();
            if lower.ends_with(".png") {
                let img = import::load(&f.to_string_lossy())?;
                let asset = name_from_path(f).trim_end_matches(".png").to_string();
                assets.push(atlas::AssetInfo {
                    asset: asset.clone(),
                    size: [img.width(), img.height()],
                    anchor: [img.width() as i32 / 2, img.height() as i32 - 1],
                    frames: vec![asset.clone()],
                    anims: vec![],
                    tags: vec![p.atlas.clone()],
                });
                items.push(atlas::Item {
                    asset: asset.clone(),
                    frame: asset,
                    anchor: [img.width() as i32 / 2, img.height() as i32 - 1],
                    img,
                    duration_ms: 100,
                });
                continue;
            }
            let pal = self.pal(&sprite::read_palette_name(f)?)?;
            let sp = Sprite::read(f, &pal)?;
            let single = sp.frames.len() == 1;
            let names: Vec<String> = (0..sp.frames.len())
                .map(|i| {
                    if single {
                        sp.name.clone()
                    } else {
                        format!("{}/{}", sp.name, i)
                    }
                })
                .collect();
            for (i, fr) in sp.frames.iter().enumerate() {
                items.push(atlas::Item {
                    asset: sp.name.clone(),
                    frame: names[i].clone(),
                    img: render::composite(&sp, &pal, i),
                    duration_ms: fr.duration_ms,
                    anchor: sp.anchor,
                });
            }
            let mut anims: Vec<(String, Vec<String>)> = sp
                .anims
                .iter()
                .map(|(k, v)| (k.clone(), v.iter().map(|&i| names[i].clone()).collect()))
                .collect();
            if anims.is_empty() && !single {
                anims.push(("default".into(), names.clone()));
            }
            assets.push(atlas::AssetInfo {
                asset: sp.name.clone(),
                size: [sp.w, sp.h],
                anchor: sp.anchor,
                frames: names,
                anims,
                tags: vec![p.atlas.clone()],
            });
        }
        let mut seen = std::collections::HashSet::new();
        for a in &assets {
            if !seen.insert(a.asset.clone()) {
                bail!("duplicate asset name '{}' in atlas sources", a.asset)
            }
        }
        let (sheet, data) = atlas::build(&p.atlas, &items, &assets, p.padding, p.max_size)?;
        let out_dir = self.out_path(&p.out_dir)?;
        std::fs::create_dir_all(&out_dir)?;
        let png = render::png(&sheet, true)?;
        let png_path = out_dir.join(format!("{}.png", p.atlas));
        let json_path = out_dir.join(format!("{}.json", p.atlas));
        std::fs::write(&png_path, &png)?;
        std::fs::write(&json_path, serde_json::to_string_pretty(&data)?)?;
        let mut text = format!(
            "atlas {} {}x{} ({} frames, {} assets, {} bytes)\n{}\n{}",
            p.atlas,
            sheet.width(),
            sheet.height(),
            items.len(),
            assets.len(),
            png.len(),
            png_path.display(),
            json_path.display()
        );
        if let Some(m) = &p.manifest {
            let mp = self.out_path(m)?;
            let rel = relative_dir(mp.parent().unwrap_or(Path::new(".")), &out_dir);
            let v: Value = atlas::update_manifest(&mp, &p.atlas, &rel, &assets, &items)?;
            text.push_str(&format!(
                "\nmanifest {} updated ({} assets total)",
                mp.display(),
                v["assets"].as_object().map_or(0, |o| o.len())
            ));
        }
        let preview = render::preview_images(
            &[sheet],
            &PreviewOpts {
                scale: None,
                bg: "checker".into(),
                tile: false,
                grid: false,
                margin: 0,
            },
        );
        Ok(Out::text(text).img(render::png(&preview, false)?))
    }

    /// CLI entry: tool name + JSON args.
    pub fn dispatch(&self, tool: &str, args: Value) -> Result<Out> {
        fn a<T: serde::de::DeserializeOwned>(v: Value) -> Result<T> {
            Ok(serde_json::from_value(v)?)
        }
        match tool {
            "palette_list" => self.palette_list(),
            "palette_show" => self.palette_show(a(args)?),
            "palette_define" => self.palette_define(a(args)?),
            "sprite_new" => self.sprite_new(a(args)?),
            "sprite_list" => self.sprite_list(),
            "sprite_draw" => self.sprite_draw(a(args)?),
            "sprite_layers" => self.sprite_layers(a(args)?),
            "sprite_frames" => self.sprite_frames(a(args)?),
            "sprite_meta" => self.sprite_meta(a(args)?),
            "sprite_preview" => self.sprite_preview(a(args)?),
            "sprite_show" => self.sprite_show(a(args)?),
            "sprite_copy" => self.sprite_copy(a(args)?),
            "sprite_delete" => self.sprite_delete(a(args)?),
            "image_import" => self.image_import(a(args)?),
            "sheet_variants" => self.sheet_variants(a(args)?),
            "export_png" => self.export_png(a(args)?),
            "atlas_pack" => self.atlas_pack(a(args)?),
            _ => bail!("unknown tool '{tool}'"),
        }
    }
}

/// Path of `to` relative to `from` (both directories), with forward slashes; falls back to absolute.
fn relative_dir(from: &Path, to: &Path) -> String {
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let (f, t) = (canon(from), canon(to));
    let fc: Vec<_> = f.components().collect();
    let tc: Vec<_> = t.components().collect();
    let common = fc.iter().zip(&tc).take_while(|(a, b)| a == b).count();
    if common == 0 {
        return t.to_string_lossy().replace('\\', "/");
    }
    let mut parts: Vec<String> = std::iter::repeat_n("..".to_string(), fc.len() - common).collect();
    parts.extend(tc[common..].iter().map(|c| c.as_os_str().to_string_lossy().to_string()));
    parts.join("/")
}
