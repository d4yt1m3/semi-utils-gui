//! Deterministic OKLab photo color palette extraction and adaptive theme tinting.
//!
//! Used by the `color_palette` generator, `canvas_fit` adaptive backdrop,
//! template Jinja2 context (`palette`, `palette_bg`, `palette_fg`), and the
//! frontend Inspector swatch bar (including group color locking / 整组锁色).

use serde::{Deserialize, Serialize};

use crate::engine::color::parse_color_str;
use crate::engine::image::Img;

/// Extracted (or group-locked) color palette for a photo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhotoPalette {
    /// Five `#RRGGBB` swatches ordered from darkest to lightest in OKLab.
    pub colors: Vec<String>,
    /// Gallery-grade subtle paper tint derived from the dominant swatch.
    pub adaptive_bg: String,
    /// High-contrast primary text color (`#1A1A1A` or `#F5F5F5`).
    pub suggested_fg: String,
    /// Secondary muted text color (`#666666` or `#B5B5B5`).
    pub suggested_muted: String,
}

#[derive(Debug, Clone, Copy, Default)]
struct Oklab {
    l: f64,
    a: f64,
    b: f64,
}

impl Oklab {
    fn dist_sq(self, other: Oklab) -> f64 {
        let dl = self.l - other.l;
        let da = self.a - other.a;
        let db = self.b - other.b;
        dl * dl + da * da + db * db
    }

    fn chroma(self) -> f64 {
        (self.a * self.a + self.b * self.b).sqrt()
    }
}

fn srgb_to_linear(c: u8) -> f64 {
    let x = c as f64 / 255.0;
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(x: f64) -> u8 {
    let clamped = x.clamp(0.0, 1.0);
    let s = if clamped <= 0.0031308 {
        12.92 * clamped
    } else {
        1.055 * clamped.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

fn rgb_to_oklab(r: u8, g: u8, b: u8) -> Oklab {
    let lr = srgb_to_linear(r);
    let lg = srgb_to_linear(g);
    let lb = srgb_to_linear(b);

    let l = (0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb).cbrt();
    let m = (0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb).cbrt();
    let s = (0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb).cbrt();

    Oklab {
        l: 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        a: 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        b: 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    }
}

fn oklab_to_rgb(c: Oklab) -> [u8; 3] {
    let l_ = c.l + 0.3963377774 * c.a + 0.2158037573 * c.b;
    let m_ = c.l - 0.1055613458 * c.a - 0.0638541728 * c.b;
    let s_ = c.l - 0.0894841775 * c.a - 1.2914855480 * c.b;

    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;

    let r = 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s;
    let g = -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s;
    let b = -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s;

    [linear_to_srgb(r), linear_to_srgb(g), linear_to_srgb(b)]
}

fn rgb_to_hex(rgb: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

/// Relative luminance in [0, 1] per WCAG 2.1.
pub fn relative_luminance(rgb: [u8; 3]) -> f64 {
    0.2126 * srgb_to_linear(rgb[0])
        + 0.7152 * srgb_to_linear(rgb[1])
        + 0.0722 * srgb_to_linear(rgb[2])
}

/// Suggests high-contrast foreground and muted text hex colors for a background.
pub fn contrast_pair(bg: [u8; 3]) -> (String, String) {
    if relative_luminance(bg) >= 0.42 {
        ("#1A1A1A".to_string(), "#666666".to_string())
    } else {
        ("#F5F5F5".to_string(), "#B8B8B8".to_string())
    }
}

/// Computes a subtle, gallery-grade tinted paper color from the dominant OKLab cluster.
fn adaptive_paper_rgb(dominant: Oklab) -> [u8; 3] {
    // Keep the paper very light (L around 0.955) with gentle harmonic tinting
    // so both bright and moody photos look like museum prints without muddying text.
    let tinted = Oklab {
        l: 0.955,
        a: (dominant.a * 0.16).clamp(-0.028, 0.028),
        b: (dominant.b * 0.16).clamp(-0.028, 0.028),
    };
    oklab_to_rgb(tinted)
}

/// Extracts a deterministic 5-color OKLab palette from an `Img`.
///
/// Stride-samples at most ~10,000 pixels directly from the image buffer so both
/// 1440px previews and 45MP exports produce consistent palettes in < 2 ms.
pub fn extract_palette(img: &Img) -> PhotoPalette {
    let width = img.width;
    let height = img.height;
    if width == 0 || height == 0 {
        return PhotoPalette::default_neutral();
    }

    // Target roughly a 96x96 uniform grid so preview (1440px) and full-res (45MP)
    // sample the exact same spatial locations deterministically.
    let grid = 96u32;
    let mut samples: Vec<Oklab> = Vec::with_capacity((grid * grid) as usize);
    let raw = &img.data;
    let stride = (width as usize) * 4;

    for gy in 0..grid {
        let y = (((gy as u64) * 2 + 1) * (height as u64) / ((grid as u64) * 2))
            .min((height - 1) as u64) as usize;
        let row = y * stride;
        for gx in 0..grid {
            let x = (((gx as u64) * 2 + 1) * (width as u64) / ((grid as u64) * 2))
                .min((width - 1) as u64) as usize;
            let idx = row + x * 4;
            let a = raw[idx + 3];
            if a < 16 {
                continue;
            }
            samples.push(rgb_to_oklab(raw[idx], raw[idx + 1], raw[idx + 2]));
        }
    }

    if samples.is_empty() {
        return PhotoPalette::default_neutral();
    }

    const K: usize = 5;

    // Deterministic farthest-point seeding in OKLab.
    // Seed 0: pixel with highest score (prefers mid-tone chromatic pixels, falls back to first).
    let mut best_idx = 0usize;
    let mut best_score = f64::NEG_INFINITY;
    for (i, s) in samples.iter().enumerate() {
        let mid_weight = 1.0 - (s.l - 0.55).abs();
        let score = s.chroma() * 2.0 + mid_weight * 0.25;
        if score > best_score {
            best_score = score;
            best_idx = i;
        }
    }

    let mut centers = Vec::with_capacity(K);
    centers.push(samples[best_idx]);

    let mut min_dists = vec![f64::INFINITY; samples.len()];
    for _ in 1..K {
        let last = *centers.last().unwrap();
        let mut farthest_idx = 0usize;
        let mut farthest_dist = -1.0f64;
        for (i, s) in samples.iter().enumerate() {
            let d = s.dist_sq(last);
            if d < min_dists[i] {
                min_dists[i] = d;
            }
            if min_dists[i] > farthest_dist {
                farthest_dist = min_dists[i];
                farthest_idx = i;
            }
        }
        centers.push(samples[farthest_idx]);
    }

    // 12 deterministic Lloyd's k-means iterations in OKLab.
    let mut counts = [0usize; K];
    for _ in 0..12 {
        let mut sum_l = [0.0f64; K];
        let mut sum_a = [0.0f64; K];
        let mut sum_b = [0.0f64; K];
        counts = [0usize; K];

        for s in &samples {
            let mut best_c = 0usize;
            let mut best_d = f64::INFINITY;
            for (c_idx, center) in centers.iter().enumerate() {
                let d = s.dist_sq(*center);
                if d < best_d {
                    best_d = d;
                    best_c = c_idx;
                }
            }
            sum_l[best_c] += s.l;
            sum_a[best_c] += s.a;
            sum_b[best_c] += s.b;
            counts[best_c] += 1;
        }

        for c_idx in 0..K {
            if counts[c_idx] > 0 {
                let n = counts[c_idx] as f64;
                centers[c_idx] = Oklab {
                    l: sum_l[c_idx] / n,
                    a: sum_a[c_idx] / n,
                    b: sum_b[c_idx] / n,
                };
            }
        }
    }

    // Pick the dominant (largest population) cluster for adaptive background tinting.
    let dominant_idx = counts
        .iter()
        .enumerate()
        .max_by_key(|&(_, count)| count)
        .map(|(idx, _)| idx)
        .unwrap_or(0);
    let dominant = centers[dominant_idx];

    // Sort the 5 swatches from darkest to lightest (tie-break by chroma) for clean visual order.
    let mut ordered: Vec<Oklab> = centers;
    ordered.sort_by(|a, b| {
        a.l.total_cmp(&b.l)
            .then_with(|| a.chroma().total_cmp(&b.chroma()))
    });

    let colors: Vec<String> = ordered
        .into_iter()
        .map(|c| rgb_to_hex(oklab_to_rgb(c)))
        .collect();

    let bg_rgb = adaptive_paper_rgb(dominant);
    let (suggested_fg, suggested_muted) = contrast_pair(bg_rgb);

    PhotoPalette {
        colors,
        adaptive_bg: rgb_to_hex(bg_rgb),
        suggested_fg,
        suggested_muted,
    }
}

impl PhotoPalette {
    /// Neutral fallback palette when an image is empty.
    pub fn default_neutral() -> Self {
        Self {
            colors: vec![
                "#1F1F1F".to_string(),
                "#4A4A4A".to_string(),
                "#7A7A7A".to_string(),
                "#B0B0B0".to_string(),
                "#E5E5E5".to_string(),
            ],
            adaptive_bg: "#F6F6F4".to_string(),
            suggested_fg: "#1A1A1A".to_string(),
            suggested_muted: "#666666".to_string(),
        }
    }

    /// Builds a `PhotoPalette` from a user-supplied locked hex list (整组锁色).
    pub fn from_locked_hex(hexes: &[String]) -> Option<Self> {
        let mut parsed_rgb: Vec<[u8; 3]> = Vec::new();
        for hex in hexes {
            if let Ok([r, g, b, _]) = parse_color_str(hex) {
                parsed_rgb.push([r, g, b]);
            }
        }
        if parsed_rgb.is_empty() {
            return None;
        }
        while parsed_rgb.len() < 5 {
            parsed_rgb.push(*parsed_rgb.last().unwrap());
        }
        parsed_rgb.truncate(5);

        let mid = parsed_rgb[2];
        let dominant = rgb_to_oklab(mid[0], mid[1], mid[2]);
        let bg_rgb = adaptive_paper_rgb(dominant);
        let (suggested_fg, suggested_muted) = contrast_pair(bg_rgb);

        Some(Self {
            colors: parsed_rgb.into_iter().map(rgb_to_hex).collect(),
            adaptive_bg: rgb_to_hex(bg_rgb),
            suggested_fg,
            suggested_muted,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_five_deterministic_swatches() {
        let mut img = Img::new(100, 100, [20, 40, 80, 255]);
        for y in 0..50 {
            for x in 0..50 {
                img.set_pixel(x, y, [220, 90, 40, 255]);
            }
        }
        for y in 50..100 {
            for x in 50..100 {
                img.set_pixel(x, y, [240, 235, 220, 255]);
            }
        }

        let first = extract_palette(&img);
        let second = extract_palette(&img);
        assert_eq!(first, second);
        assert_eq!(first.colors.len(), 5);
        assert!(first.adaptive_bg.starts_with('#'));
        assert_eq!(first.suggested_fg, "#1A1A1A");
    }

    #[test]
    fn builds_palette_from_locked_hexes() {
        let locked = vec![
            "#112233".to_string(),
            "#445566".to_string(),
            "#778899".to_string(),
            "#AABBCC".to_string(),
            "#DDEEFF".to_string(),
        ];
        let p = PhotoPalette::from_locked_hex(&locked).unwrap();
        assert_eq!(p.colors, locked);
        assert_eq!(p.suggested_fg, "#1A1A1A");
    }
}
