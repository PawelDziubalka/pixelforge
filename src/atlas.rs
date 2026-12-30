//! Atlas packing (shelf packer) + TexturePacker-compatible JSON ("hash" format) + game manifest merge.
use anyhow::{Context, Result, bail};
use image::RgbaImage;
use serde_json::{Map, Value, json};
use std::path::Path;

pub struct Item {
    #[allow(dead_code)]
    pub asset: String,
    pub frame: String,
    pub img: RgbaImage,
    pub duration_ms: u32,
    pub anchor: [i32; 2],
}

pub struct AssetInfo {
    pub asset: String,
    pub size: [u32; 2],
    pub anchor: [i32; 2],
    pub frames: Vec<String>,
    /// anim name -> frame names
    pub anims: Vec<(String, Vec<String>)>,
    pub tags: Vec<String>,
}

/// Atlas width, height and the top-left position of each input rectangle.
type Packing = (u32, u32, Vec<(u32, u32)>);

/// Returns (atlas width, height, positions).
pub fn pack(sizes: &[(u32, u32)], pad: u32, max: u32) -> Result<Packing> {
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    order.sort_by(|&a, &b| sizes[b].1.cmp(&sizes[a].1).then(sizes[b].0.cmp(&sizes[a].0)));
    let widest = sizes.iter().map(|s| s.0 + 2 * pad).max().unwrap_or(1);
    let mut best: Option<(u64, Packing)> = None;
    let mut w = 32u32;
    while w <= max {
        if w >= widest {
            let mut pos = vec![(0, 0); sizes.len()];
            let (mut x, mut y, mut row_h) = (pad, pad, 0u32);
            for &i in &order {
                let (iw, ih) = sizes[i];
                if x + iw + pad > w {
                    x = pad;
                    y += row_h + pad;
                    row_h = 0;
                }
                pos[i] = (x, y);
                x += iw + pad;
                row_h = row_h.max(ih);
            }
            let h = y + row_h + pad;
            if h <= max {
                let area = w as u64 * h as u64;
                // prefer smaller area, then squarer
                let better = match &best {
                    None => true,
                    Some((a, (bw, bh, _))) => area < *a || (area == *a && w.abs_diff(h) < bw.abs_diff(*bh)),
                };
                if better {
                    best = Some((area, (w, h, pos)));
                }
            }
        }
        w *= 2;
    }
    let Some((_, (w, h, pos))) = best else {
        bail!("does not fit into {max}x{max}: split into several atlases")
    };
    Ok((w, h, pos))
}

pub fn build(atlas_name: &str, items: &[Item], assets: &[AssetInfo], pad: u32, max: u32) -> Result<(RgbaImage, Value)> {
    let sizes: Vec<(u32, u32)> = items.iter().map(|i| (i.img.width(), i.img.height())).collect();
    let (w, h, pos) = pack(&sizes, pad, max)?;
    let mut sheet = RgbaImage::new(w, h);
    let mut frames = Map::new();
    for (it, &(x, y)) in items.iter().zip(&pos) {
        image::imageops::replace(&mut sheet, &it.img, x as i64, y as i64);
        let (fw, fh) = (it.img.width(), it.img.height());
        frames.insert(
            it.frame.clone(),
            json!({
                "frame": {"x": x, "y": y, "w": fw, "h": fh},
                "rotated": false,
                "trimmed": false,
                "spriteSourceSize": {"x": 0, "y": 0, "w": fw, "h": fh},
                "sourceSize": {"w": fw, "h": fh},
                "duration": it.duration_ms,
                "pivot": {"x": (it.anchor[0] as f32 + 0.5) / fw as f32, "y": (it.anchor[1] as f32 + 1.0) / fh as f32},
            }),
        );
    }
    let mut animations = Map::new();
    for a in assets {
        for (name, fr) in &a.anims {
            animations.insert(format!("{}/{}", a.asset, name), json!(fr));
        }
    }
    let data = json!({
        "frames": frames,
        "animations": animations,
        "meta": {"app": "pixelforge", "version": "1", "image": format!("{atlas_name}.png"), "format": "RGBA8888", "size": {"w": w, "h": h}, "scale": "1"}
    });
    Ok((sheet, data))
}

/// Merge this atlas into the game manifest: replaces every asset previously owned by the atlas.
pub fn update_manifest(
    path: &Path,
    atlas_name: &str,
    atlas_rel_dir: &str,
    assets: &[AssetInfo],
    items: &[Item],
) -> Result<Value> {
    let _lock = crate::lock::acquire(path)?;
    let mut m: Value = if path.exists() {
        serde_json::from_str(&std::fs::read_to_string(path)?)
            .with_context(|| format!("parsing manifest {}", path.display()))?
    } else {
        json!({"version": 1, "generator": "pixelforge", "atlases": {}, "assets": {}})
    };
    let prefix = if atlas_rel_dir.is_empty() {
        String::new()
    } else {
        format!("{}/", atlas_rel_dir.trim_end_matches('/'))
    };
    m["atlases"][atlas_name] =
        json!({"image": format!("{prefix}{atlas_name}.png"), "data": format!("{prefix}{atlas_name}.json")});
    let assets_obj = m["assets"]
        .as_object_mut()
        .context("manifest 'assets' is not an object")?;
    assets_obj.retain(|_, v| v.get("atlas").and_then(|a| a.as_str()) != Some(atlas_name));
    for a in assets {
        let mut anims = Map::new();
        for (name, frames) in &a.anims {
            let durations: Vec<u32> = frames
                .iter()
                .map(|f| items.iter().find(|i| &i.frame == f).map_or(100, |i| i.duration_ms))
                .collect();
            anims.insert(name.clone(), json!({"frames": frames, "durations": durations}));
        }
        assets_obj.insert(
            a.asset.clone(),
            json!({"atlas": atlas_name, "size": a.size, "anchor": a.anchor, "frames": a.frames, "animations": anims, "tags": a.tags}),
        );
    }
    let tmp = path.with_extension("json.tmp");
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(&tmp, serde_json::to_string_pretty(&m)?)?;
    std::fs::rename(&tmp, path)?;
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pack_no_overlap() {
        let sizes = vec![(16, 16), (32, 32), (24, 24), (16, 16), (48, 48), (8, 8)];
        let (w, h, pos) = pack(&sizes, 1, 2048).unwrap();
        for i in 0..sizes.len() {
            let (x, y) = pos[i];
            assert!(x + sizes[i].0 <= w && y + sizes[i].1 <= h);
            for j in 0..i {
                let (a, b) = (pos[j], sizes[j]);
                let overlap = x < a.0 + b.0 && a.0 < x + sizes[i].0 && y < a.1 + b.1 && a.1 < y + sizes[i].1;
                assert!(!overlap, "{i} overlaps {j}");
            }
        }
    }
    #[test]
    fn too_big() {
        assert!(pack(&[(300, 300)], 1, 256).is_err());
    }
}
