//! Named palettes. Index 0 is always transparent ('.'); color i of the definition is index i+1.
use crate::color::{self, Rgba};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, Debug, schemars::JsonSchema)]
pub struct PColor {
    /// Human name, e.g. "flame" or "stone_dark"
    pub name: String,
    /// "#rrggbb"
    pub hex: String,
    /// Single character used in grid rows (not '.', '_' or space)
    #[serde(rename = "char")]
    pub ch: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Palette {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub colors: Vec<PColor>,
}

pub const RESERVED: [char; 3] = ['.', '_', ' '];

/// A validated palette with lookup tables.
pub struct Pal {
    pub def: Palette,
    pub rgba: Vec<Rgba>,
    pub chars: Vec<char>,
    lab: Vec<[f32; 3]>,
}

impl Pal {
    pub fn new(def: Palette) -> Result<Pal> {
        if def.colors.is_empty() {
            bail!("palette '{}' has no colors", def.name)
        }
        if def.colors.len() > 250 {
            bail!("palette '{}' has too many colors (max 250)", def.name)
        }
        let mut rgba = vec![[0, 0, 0, 0]];
        let mut chars = vec!['.'];
        let mut lab = vec![[0.0; 3]];
        for c in &def.colors {
            let mut it = c.ch.chars();
            let ch = match (it.next(), it.next()) {
                (Some(ch), None) => ch,
                _ => bail!("color '{}': char must be exactly one character", c.name),
            };
            if RESERVED.contains(&ch) {
                bail!(
                    "color '{}': char '{ch}' is reserved ('.' transparent, '_' keep)",
                    c.name
                )
            }
            if chars.contains(&ch) {
                bail!("palette '{}': duplicate char '{ch}'", def.name)
            }
            let v = color::parse_hex(&c.hex).with_context(|| format!("color '{}'", c.name))?;
            rgba.push([v[0], v[1], v[2], 255]);
            lab.push(color::oklab([v[0], v[1], v[2]]));
            chars.push(ch);
        }
        Ok(Pal { def, rgba, chars, lab })
    }

    /// Number of indices including transparent 0.
    pub fn n(&self) -> usize {
        self.rgba.len()
    }

    pub fn idx_of_char(&self, ch: char) -> Option<u8> {
        if ch == '.' {
            return Some(0);
        }
        self.chars.iter().position(|&c| c == ch).map(|i| i as u8)
    }

    pub fn char_of(&self, i: u8) -> char {
        self.chars.get(i as usize).copied().unwrap_or('?')
    }

    pub fn name_of(&self, i: u8) -> &str {
        if i == 0 {
            "transparent"
        } else {
            &self.def.colors[i as usize - 1].name
        }
    }

    pub fn darkest(&self) -> u8 {
        (1..self.n())
            .min_by(|&a, &b| self.lab[a][0].total_cmp(&self.lab[b][0]))
            .unwrap_or(1) as u8
    }

    pub fn lightest(&self) -> u8 {
        (1..self.n())
            .max_by(|&a, &b| self.lab[a][0].total_cmp(&self.lab[b][0]))
            .unwrap_or(1) as u8
    }

    /// A color given as palette char, color name, "#hex" (nearest palette color) or "."/"transparent".
    pub fn resolve(&self, s: &str) -> Result<u8> {
        let t = s.trim();
        if t == "." || t.eq_ignore_ascii_case("transparent") || t.eq_ignore_ascii_case("none") {
            return Ok(0);
        }
        let mut it = t.chars();
        if let (Some(ch), None) = (it.next(), it.next()) {
            if let Some(i) = self.idx_of_char(ch) {
                return Ok(i);
            }
            bail!(
                "unknown color char '{ch}' in palette '{}' (see palette_show)",
                self.def.name
            )
        }
        if t.starts_with('#') {
            let c = color::parse_hex(t)?;
            return Ok(self.nearest(color::oklab([c[0], c[1], c[2]]), &[]));
        }
        if let Some(i) = self.def.colors.iter().position(|c| c.name.eq_ignore_ascii_case(t)) {
            return Ok(i as u8 + 1);
        }
        bail!(
            "unknown color '{t}' in palette '{}' (use a palette char, a color name or #hex)",
            self.def.name
        )
    }

    pub fn resolve_many(&self, list: &[String]) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        for s in list {
            // allow "3456" as a compact list of chars
            if s.chars().count() > 1
                && !s.starts_with('#')
                && self.def.colors.iter().all(|c| !c.name.eq_ignore_ascii_case(s))
            {
                for ch in s.chars() {
                    out.push(self.resolve(&ch.to_string())?);
                }
            } else {
                out.push(self.resolve(s)?);
            }
        }
        out.retain(|&i| i != 0);
        Ok(out)
    }

    pub fn lab_of(&self, i: u8) -> [f32; 3] {
        self.lab[i as usize]
    }

    /// Nearest palette index (never transparent). `allowed` empty = whole palette.
    pub fn nearest(&self, lab: [f32; 3], allowed: &[u8]) -> u8 {
        let mut best = (f32::MAX, 1u8);
        let mut check = |i: u8| {
            let d = color::d2(lab, self.lab[i as usize]);
            if d < best.0 {
                best = (d, i)
            }
        };
        if allowed.is_empty() {
            for i in 1..self.n() {
                check(i as u8)
            }
        } else {
            for &i in allowed {
                check(i)
            }
        }
        best.1
    }

    /// Nearest `a`, second nearest `b` and t = position of the color between a (0) and b (1).
    pub fn nearest2(&self, lab: [f32; 3], allowed: &[u8]) -> (u8, u8, f32) {
        let all: Vec<u8> = if allowed.is_empty() {
            (1..self.n() as u8).collect()
        } else {
            allowed.to_vec()
        };
        let mut cand: Vec<(f32, u8)> = all.iter().map(|&i| (color::d2(lab, self.lab[i as usize]), i)).collect();
        cand.sort_by(|x, y| x.0.total_cmp(&y.0));
        let a = cand[0].1;
        let b = cand.get(1).map(|c| c.1).unwrap_or(a);
        if a == b {
            return (a, a, 0.0);
        }
        let (pa, pb) = (self.lab[a as usize], self.lab[b as usize]);
        let ab = [pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]];
        let ap = [lab[0] - pa[0], lab[1] - pa[1], lab[2] - pa[2]];
        let dot = |u: [f32; 3], v: [f32; 3]| u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
        let t = dot(ap, ab) / dot(ab, ab).max(1e-9);
        (a, b, t.clamp(0.0, 1.0))
    }
}

fn c(name: &str, hex: &str, ch: char) -> PColor {
    PColor {
        name: name.into(),
        hex: hex.into(),
        ch: ch.to_string(),
    }
}

/// Default dark fantasy palette: shadows, cold stone, bone, torch fire, gold, blood, rust/wood, poison, arcane, ice, moss.
pub fn dungeon() -> Palette {
    Palette {
        name: "dungeon".into(),
        description: "Dark fantasy dungeon: ramps for shadow, cold stone, bone, torch fire, gold, blood, rust/wood, poison, arcane, ice and moss. Game background is #141720.".into(),
        colors: vec![
            c("abyss", "#0b0a10", '0'),
            c("shadow", "#17141f", '1'),
            c("dusk", "#262130", '2'),
            c("stone_dark", "#343a4a", '3'),
            c("stone", "#4d5568", '4'),
            c("stone_light", "#707a8f", '5'),
            c("stone_pale", "#a0a9bb", '6'),
            c("bone", "#c9bf9f", '7'),
            c("bone_light", "#ece3c4", '8'),
            c("white", "#ffffff", '9'),
            c("ember", "#6a1f0e", 'f'),
            c("fire", "#b8410f", 'o'),
            c("flame", "#ec7d1c", 'y'),
            c("flame_light", "#ffc24a", 'Y'),
            c("flame_core", "#fff1b3", 'W'),
            c("gold_dark", "#5c3f10", 'g'),
            c("gold", "#9c7020", 'G'),
            c("gold_light", "#d9a93a", 'h'),
            c("gold_shine", "#ffe58a", 'H'),
            c("blood_dark", "#330a12", 'b'),
            c("blood", "#651322", 'B'),
            c("blood_light", "#a3202f", 'd'),
            c("blood_bright", "#e0484f", 'D'),
            c("wood_dark", "#2a1a14", 'w'),
            c("wood", "#4a2e1f", 'n'),
            c("rust", "#7a4626", 'u'),
            c("rust_light", "#b06a35", 'U'),
            c("poison_dark", "#142a16", 'p'),
            c("poison", "#255520", 'P'),
            c("poison_light", "#4f9a2a", 'v'),
            c("poison_bright", "#a3e04a", 'V'),
            c("arcane_dark", "#24163d", 'm'),
            c("arcane", "#4f2a7d", 'M'),
            c("arcane_light", "#8f55cf", 'q'),
            c("ice_dark", "#16304f", 'i'),
            c("ice", "#2f6aa0", 'I'),
            c("ice_light", "#74b9e3", 'j'),
            c("moss_dark", "#263220", 's'),
            c("moss", "#45592f", 'S'),
        ],
    }
}

pub fn builtin() -> Vec<Palette> {
    vec![dungeon()]
}

/// Palette names become file names in `<work dir>/palettes`, so only `[A-Za-z0-9_-]`, 1-64 chars.
pub fn check_name(name: &str) -> Result<()> {
    if name.is_empty() || name.len() > 64 || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        bail!("bad palette name '{name}': use 1-64 chars from A-Z a-z 0-9 _ -")
    }
    Ok(())
}

pub fn load(home: &Path, name: &str) -> Result<Pal> {
    check_name(name)?;
    for b in builtin() {
        if b.name == name {
            return Pal::new(b);
        }
    }
    let p = home.join("palettes").join(format!("{name}.json"));
    if p.exists() {
        let def: Palette =
            serde_json::from_str(&std::fs::read_to_string(&p)?).with_context(|| format!("reading {}", p.display()))?;
        return Pal::new(def);
    }
    bail!(
        "palette '{name}' not found (builtin: dungeon; custom ones live in {})",
        home.join("palettes").display()
    )
}

pub fn list(home: &Path) -> Vec<(String, usize, bool)> {
    let mut out: Vec<(String, usize, bool)> = builtin().into_iter().map(|p| (p.name, p.colors.len(), true)).collect();
    if let Ok(rd) = std::fs::read_dir(home.join("palettes")) {
        for e in rd.flatten() {
            let path = e.path();
            if path.extension().is_some_and(|x| x == "json")
                && let Ok(def) = std::fs::read_to_string(&path)
                    .map_err(anyhow::Error::from)
                    .and_then(|s| Ok(serde_json::from_str::<Palette>(&s)?))
            {
                out.push((def.name, def.colors.len(), false));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dungeon_valid_and_lookup() {
        let p = Pal::new(dungeon()).unwrap();
        assert_eq!(p.resolve("0").unwrap(), 1);
        assert_eq!(p.resolve("flame").unwrap(), p.resolve("y").unwrap());
        assert_eq!(p.resolve(".").unwrap(), 0);
        assert_eq!(p.resolve("#ffffff").unwrap(), p.resolve("9").unwrap());
        assert_eq!(p.darkest(), 1);
        assert!(p.resolve("Q").is_err());
        assert_eq!(p.resolve_many(&["3456".into()]).unwrap().len(), 4);
    }

    #[test]
    fn palette_names() {
        for ok in ["dungeon", "my-pal_2"] {
            assert!(check_name(ok).is_ok(), "{ok}");
        }
        for bad in ["", "../x", "..", "a/b", "a\\b", "C:x", "a.b", &"x".repeat(65)] {
            assert!(check_name(bad).is_err(), "{bad}");
        }
        assert!(load(Path::new("."), "../x").is_err());
    }
}
