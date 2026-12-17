//! Color helpers: hex parsing and OKLab (perceptual distance for palette quantization).
use anyhow::{Result, bail};

pub type Rgba = [u8; 4];

fn lin(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// sRGB -> OKLab
pub fn oklab(c: [u8; 3]) -> [f32; 3] {
    let (r, g, b) = (lin(c[0]), lin(c[1]), lin(c[2]));
    let l = 0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b;
    let m = 0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b;
    let s = 0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b;
    let (l, m, s) = (l.cbrt(), m.cbrt(), s.cbrt());
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

pub fn d2(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}

pub fn parse_hex(s: &str) -> Result<Rgba> {
    let t = s.trim().trim_start_matches('#');
    if !t.is_ascii() {
        bail!("bad hex color '{s}'");
    }
    let h = |i: usize| u8::from_str_radix(&t[i..i + 2], 16);
    let v = match t.len() {
        6 => [h(0)?, h(2)?, h(4)?, 255],
        8 => [h(0)?, h(2)?, h(4)?, h(6)?],
        3 => {
            let d = |i: usize| u8::from_str_radix(&t[i..i + 1], 16).map(|v| v * 17);
            [d(0)?, d(1)?, d(2)?, 255]
        }
        _ => bail!("bad hex color '{s}' (use #rgb, #rrggbb or #rrggbbaa)"),
    };
    Ok(v)
}

pub fn to_hex(c: Rgba) -> String {
    if c[3] == 255 {
        format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
    } else {
        format!("#{:02x}{:02x}{:02x}{:02x}", c[0], c[1], c[2], c[3])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hex_roundtrip() {
        assert_eq!(parse_hex("#ff8000").unwrap(), [255, 128, 0, 255]);
        assert_eq!(parse_hex("f80").unwrap(), [255, 136, 0, 255]);
        assert_eq!(to_hex([1, 2, 3, 255]), "#010203");
        assert!(parse_hex("#12345").is_err());
    }
    #[test]
    fn oklab_white_black() {
        let w = oklab([255, 255, 255]);
        let k = oklab([0, 0, 0]);
        assert!((w[0] - 1.0).abs() < 1e-3 && k[0].abs() < 1e-3);
    }
}
