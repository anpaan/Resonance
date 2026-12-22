//! Accent colour from an album cover (FR-72), readable in both themes (FR-73).

use std::io::Cursor;

use image::{ImageError, ImageReader, RgbaImage};
use serde::Serialize;

const MAX_SIDE: u32 = 4096;
const SAMPLE_SIDE: u32 = 64;

/// Pixels outside these limits are nearly grey, black or white and have no useful hue.
const MIN_CHROMA: f64 = 0.04;
const LIGHTNESS: std::ops::RangeInclusive<f64> = 0.18..=0.96;
/// Below this share of coloured pixels the cover counts as grey.
const MIN_COLOURED: f64 = 0.04;

const HUE_BINS: usize = 36;
/// Bins on each side that count towards a hue.
const NEIGHBOURS: usize = 1;

const ACCENT_CHROMA: (f64, f64) = (0.06, 0.13);
const MIN_CONTRAST: f64 = 4.5;

type Rgb = [u8; 3];

struct Theme {
    /// `--bg` and `--raised` in `ui/src/app.css`; a test compares them.
    backgrounds: [Rgb; 2],
    lightness: f64,
    /// Moves the lightness away from the backgrounds.
    step: f64,
}

const DARK: Theme = Theme {
    backgrounds: [[0x13, 0x15, 0x18], [0x20, 0x23, 0x28]],
    lightness: 0.79,
    step: 0.01,
};
const LIGHT: Theme = Theme {
    backgrounds: [[0xf6, 0xf7, 0xf8], [0xe9, 0xeb, 0xee]],
    lightness: 0.48,
    step: -0.01,
};

/// One accent as `#rrggbb` for each theme.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Accent {
    dark: String,
    light: String,
}

/// `None` if the cover has too little colour.
pub fn from_cover(bytes: &[u8]) -> Result<Option<Accent>, ImageError> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    reader.limits(limits);
    let sample = reader
        .decode()?
        .thumbnail_exact(SAMPLE_SIDE, SAMPLE_SIDE)
        .to_rgba8();

    Ok(main_colour(&sample).map(|(hue, chroma)| Accent {
        dark: hex(readable(hue, chroma, &DARK)),
        light: hex(readable(hue, chroma, &LIGHT)),
    }))
}

/// Hue (radians) and chroma of the strongest group of similar hues.
fn main_colour(image: &RgbaImage) -> Option<(f64, f64)> {
    #[derive(Clone, Copy, Default)]
    struct Bin {
        a: f64,
        b: f64,
        chroma: f64,
        chroma_squared: f64,
    }

    let mut bins = [Bin::default(); HUE_BINS];
    let mut coloured = 0_u32;
    for pixel in image.pixels() {
        let [r, g, b, alpha] = pixel.0;
        let [lightness, a, b] = oklab([r, g, b]);
        let chroma = a.hypot(b);
        if alpha < 128 || chroma < MIN_CHROMA || !LIGHTNESS.contains(&lightness) {
            continue;
        }
        coloured += 1;
        let turn = b.atan2(a).rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU;
        let bin = &mut bins[(turn * HUE_BINS as f64) as usize % HUE_BINS];
        bin.a += a;
        bin.b += b;
        bin.chroma += chroma;
        bin.chroma_squared += chroma * chroma;
    }
    if f64::from(coloured) < MIN_COLOURED * f64::from(image.width() * image.height()) {
        return None;
    }

    // Hue is a circle, so the first and last bins are neighbours.
    let group = |centre: usize| {
        (0..=2 * NEIGHBOURS).fold(Bin::default(), |sum, offset| {
            let bin = bins[(centre + HUE_BINS - NEIGHBOURS + offset) % HUE_BINS];
            Bin {
                a: sum.a + bin.a,
                b: sum.b + bin.b,
                chroma: sum.chroma + bin.chroma,
                chroma_squared: sum.chroma_squared + bin.chroma_squared,
            }
        })
    };
    let best = (0..HUE_BINS)
        .map(group)
        .max_by(|x, y| x.chroma.total_cmp(&y.chroma))?;
    // Summing a and b averages the hue without trouble at 0°/360°.
    Some((best.b.atan2(best.a), best.chroma_squared / best.chroma))
}

/// The accent for one theme, with enough contrast against its backgrounds.
fn readable(hue: f64, chroma: f64, theme: &Theme) -> Rgb {
    let chroma = chroma.clamp(ACCENT_CHROMA.0, ACCENT_CHROMA.1);
    let mut lightness = theme.lightness;
    loop {
        let colour = fit_srgb(lightness, chroma, hue);
        let enough = theme
            .backgrounds
            .iter()
            .all(|background| contrast(colour, *background) >= MIN_CONTRAST);
        // Black and white end the search; both are readable on their theme.
        if enough || !(0.0..=1.0).contains(&lightness) {
            return colour;
        }
        lightness += theme.step;
    }
}

/// Lowers the chroma until the colour exists in sRGB.
fn fit_srgb(lightness: f64, mut chroma: f64, hue: f64) -> Rgb {
    loop {
        let linear = linear_srgb([lightness, chroma * hue.cos(), chroma * hue.sin()]);
        if chroma <= 0.0 || linear.iter().all(|c| (0.0..=1.0).contains(c)) {
            return linear.map(|c| (encode(c.clamp(0.0, 1.0)) * 255.0).round() as u8);
        }
        chroma -= 0.002;
    }
}

fn hex([r, g, b]: Rgb) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// WCAG contrast ratio.
fn contrast(x: Rgb, y: Rgb) -> f64 {
    let luminance = |colour: Rgb| {
        let [r, g, b] = colour.map(decode);
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (x, y) = (luminance(x), luminance(y));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// sRGB byte to linear light.
fn decode(channel: u8) -> f64 {
    let c = f64::from(channel) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Linear light to sRGB, both 0–1.
fn encode(c: f64) -> f64 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

// OKLab matrices: https://bottosson.github.io/posts/oklab/

fn oklab(colour: Rgb) -> [f64; 3] {
    let [r, g, b] = colour.map(decode);
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_994_5 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    [
        0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
    ]
}

fn linear_srgb([lightness, a, b]: [f64; 3]) -> [f64; 3] {
    let l = (lightness + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
    let m = (lightness - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
    let s = (lightness - 0.089_484_177_5 * a - 1.291_485_548_0 * b).powi(3);
    [
        4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s,
        -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s,
        -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701_0 * s,
    ]
}

#[cfg(test)]
mod tests {
    use image::{DynamicImage, ImageFormat, Rgb as Pixel, RgbImage};

    use super::*;

    fn png(width: u32, height: u32, colour: impl Fn(u32, u32) -> Rgb) -> Vec<u8> {
        let image = RgbImage::from_fn(width, height, |x, y| Pixel(colour(x, y)));
        let mut bytes = Cursor::new(Vec::new());
        DynamicImage::from(image)
            .write_to(&mut bytes, ImageFormat::Png)
            .unwrap();
        bytes.into_inner()
    }

    fn parse(hex: &str) -> Rgb {
        [1, 3, 5].map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
    }

    fn hue(colour: Rgb) -> f64 {
        let [_, a, b] = oklab(colour);
        b.atan2(a).to_degrees().rem_euclid(360.0)
    }

    fn assert_hue(accent: &Accent, wanted: f64) {
        for colour in [&accent.dark, &accent.light] {
            let off = (hue(parse(colour)) - wanted + 180.0).rem_euclid(360.0) - 180.0;
            assert!(off.abs() < 5.0, "{colour} is {off:.1}° from {wanted:.1}°");
        }
    }

    #[test]
    fn a_single_hue_is_kept() {
        let blue = [0x30, 0x50, 0xc0];
        let accent = from_cover(&png(200, 200, |_, _| blue)).unwrap().unwrap();
        assert_hue(&accent, hue(blue));
    }

    #[test]
    fn hues_on_both_sides_of_zero_count_as_one() {
        let colour = |degrees: f64| fit_srgb(0.6, 0.12, degrees.to_radians());
        // Each red alone is weaker than the green.
        let accent = from_cover(&png(100, 100, |_, y| match y {
            0..30 => colour(355.0),
            30..60 => colour(5.0),
            _ => colour(145.0),
        }))
        .unwrap()
        .unwrap();
        assert_hue(&accent, 0.0);
    }

    #[test]
    fn a_grey_cover_has_no_accent() {
        let bytes = png(100, 100, |x, _| [(x * 2) as u8; 3]);
        assert_eq!(from_cover(&bytes).unwrap(), None);
    }

    #[test]
    fn a_small_coloured_part_is_enough() {
        let red = [0xc0, 0x30, 0x30];
        let cover = |rows: u32| png(128, 128, move |_, y| if y < rows { red } else { [90; 3] });
        // 10 of 128 rows is 8 %, 2 rows is 1.6 %.
        let accent = from_cover(&cover(10)).unwrap().unwrap();
        assert_hue(&accent, hue(red));
        assert_eq!(from_cover(&cover(2)).unwrap(), None);
    }

    #[test]
    fn broken_and_oversized_images_are_errors() {
        let mut cut = png(64, 64, |x, y| [x as u8, y as u8, 0]);
        cut.truncate(cut.len() / 2);
        assert!(from_cover(&cut).is_err());
        assert!(from_cover(b"not an image").is_err());
        assert!(from_cover(&[]).is_err());
        assert!(from_cover(&png(MAX_SIDE + 1, 1, |_, _| [200, 0, 0])).is_err());
    }

    #[test]
    fn every_hue_is_readable_in_both_themes() {
        for theme in [&DARK, &LIGHT] {
            // From the middle, so that the lightness has to move.
            let middle = Theme {
                backgrounds: theme.backgrounds,
                lightness: 0.55,
                step: theme.step,
            };
            for theme in [theme, &middle] {
                for degrees in (0..360).step_by(10) {
                    for chroma in [0.0, 0.1, 0.4] {
                        let colour = readable(f64::from(degrees).to_radians(), chroma, theme);
                        for background in theme.backgrounds {
                            let ratio = contrast(colour, background);
                            assert!(ratio >= MIN_CONTRAST, "{degrees}°: {ratio:.2}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn backgrounds_match_the_theme_tokens() {
        let css = include_str!("../../ui/src/app.css");
        let (dark, light) = css.split_once("[data-theme='light']").unwrap();
        for (block, theme) in [(dark, DARK), (light, LIGHT)] {
            for (token, colour) in ["--bg", "--raised"].iter().zip(theme.backgrounds) {
                let line = format!("{token}: {};", hex(colour));
                assert!(block.contains(&line), "app.css has no `{line}`");
            }
        }
    }

    /// Run with `cargo test --release -p resonance -- --ignored --nocapture time_to_extract`.
    #[test]
    #[ignore = "timing only"]
    fn time_to_extract() {
        let image = RgbImage::from_fn(1200, 1200, |x, y| {
            let noise = (x.wrapping_mul(31) ^ y.wrapping_mul(17)) % 40;
            Pixel([(x / 5) as u8, (y / 5) as u8, (100 + noise) as u8])
        });
        for format in [ImageFormat::Jpeg, ImageFormat::Png] {
            let mut bytes = Cursor::new(Vec::new());
            image.write_to(&mut bytes, format).unwrap();
            let bytes = bytes.into_inner();
            let mut times: Vec<_> = (0..20)
                .map(|_| {
                    let start = std::time::Instant::now();
                    from_cover(&bytes).unwrap();
                    start.elapsed()
                })
                .collect();
            times.sort();
            println!(
                "{format:?}, {} bytes: median {:?}, max {:?}",
                bytes.len(),
                times[10],
                times[19]
            );
        }
    }
}
