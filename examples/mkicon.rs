//! Generates the Patchwork mark assets from `assets/brandmark/pwblacklogo.png` and
//! `assets/brandmark/pwblack.png`:
//! - `assets/logo-mark.png`  (512x512, transparent background, used in the UI)
//! - `assets/icon-256.png`   (256x256, transparent background)
//! - `assets/icon.ico`       (16-256 px multi-size Windows icon)
//! - `assets/wordmark-light.png` / `assets/wordmark-dark.png` (cropped transparent
//!   horizontal wordmark for dark / light backgrounds; used on the sign-in screen)
//!
//! Run with: `cargo run --quiet --example mkicon`

use image::imageops::FilterType;
use image::{ImageEncoder, RgbImage, Rgba, RgbaImage};
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let src = image::open(root.join("assets/brandmark/pwblacklogo.png"))?.to_rgb8();

    // The square brandmark is a patch mark centered at (626, 627); the artwork spans
    // x 302..950 and y 312..942. Crop a balanced square with ~6% margin.
    let side = 706u32;
    let x0 = 626 - side / 2;
    let y0 = 627 - side / 2;
    let crop = image::imageops::crop_imm(&src, x0, y0, side, side).to_image();

    // Sample the two flat brand colors from the interior of the mark.
    let white = *crop.get_pixel(side * 30 / 100, side * 16 / 100);
    let mint = *crop.get_pixel(side * 76 / 100, side * 16 / 100);
    println!("brand colors: white={:?} mint={:?}", white.0, mint.0);

    let matted = |size: u32| -> RgbaImage {
        let scaled: RgbImage = image::imageops::resize(&crop, size, size, FilterType::Lanczos3);
        matte(&scaled, white.0, mint.0)
    };

    let logo = matted(512);
    logo.save(root.join("assets/logo-mark.png"))?;
    let icon = matted(256);
    icon.save(root.join("assets/icon-256.png"))?;

    let sizes: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];
    let mut entries: Vec<(u32, Vec<u8>)> = Vec::new();
    for s in sizes {
        let img = matted(s);
        let mut png: Vec<u8> = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png).write_image(img.as_raw(), s, s, image::ExtendedColorType::Rgba8)?;
        entries.push((s, png));
    }
    let ico = build_ico(&entries);
    let mut f = File::create(root.join("assets/icon.ico"))?;
    f.write_all(&ico)?;

    println!("wrote assets/logo-mark.png (512), assets/icon-256.png (256), assets/icon.ico ({} bytes)", ico.len());

    // Horizontal wordmark from the website artwork, cropped to the painted pixels with a
    // small margin. Light art (soft white + mint) is for dark backgrounds; dark art is for
    // light backgrounds.
    let word_src = image::open(root.join("assets/brandmark/pwblack.png"))?.to_rgb8();
    let (sw, sh) = word_src.dimensions();
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (sw, sh, 0u32, 0u32);
    for (x, y, p) in word_src.enumerate_pixels() {
        if p.0[0].max(p.0[1]).max(p.0[2]) > 12 {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    }
    let pad = 6u32;
    let x0 = min_x.saturating_sub(pad);
    let y0 = min_y.saturating_sub(pad);
    let x1 = (max_x + pad).min(sw - 1);
    let y1 = (max_y + pad).min(sh - 1);
    let word_crop = image::imageops::crop_imm(&word_src, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image();
    let word_light = matte(&word_crop, [242, 241, 241], [156, 211, 192]);
    word_light.save(root.join("assets/wordmark-light.png"))?;
    let word_dark = matte(&word_crop, [16, 22, 21], [108, 146, 133]);
    word_dark.save(root.join("assets/wordmark-dark.png"))?;
    println!(
        "wrote assets/wordmark-light.png and assets/wordmark-dark.png ({}x{})",
        word_light.width(),
        word_light.height()
    );
    Ok(())
}

/// Converts a mark rendered on pure black into straight-alpha RGBA using the two known
/// flat brand colors, so edges stay smooth on any background.
fn matte(img: &RgbImage, white: [u8; 3], mint: [u8; 3]) -> RgbaImage {
    let (w, h) = img.dimensions();
    let mut out = RgbaImage::new(w, h);
    let w_max = white.iter().copied().max().unwrap_or(255).max(1) as f32;
    let m_max = mint.iter().copied().max().unwrap_or(255).max(1) as f32;
    for (x, y, p) in img.enumerate_pixels() {
        let [r, g, b] = p.0;
        let peak = r.max(g).max(b) as f32;
        if peak < 4.0 {
            out.put_pixel(x, y, Rgba([0, 0, 0, 0]));
            continue;
        }
        let is_mint = g as i32 > r as i32 + 10;
        if is_mint {
            let ratio = peak / m_max;
            let alpha = (ratio.clamp(0.0, 1.0) * 255.0).round() as u8;
            out.put_pixel(x, y, Rgba([mint[0], mint[1], mint[2], alpha]));
        } else {
            let ratio = peak / w_max;
            let alpha = (ratio.clamp(0.0, 1.0) * 255.0).round() as u8;
            out.put_pixel(x, y, Rgba([white[0], white[1], white[2], alpha]));
        }
    }
    out
}

fn build_ico(entries: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type: icon
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * entries.len() as u32;
    for (size, data) in entries {
        let dim = if *size >= 256 { 0u8 } else { *size as u8 };
        out.push(dim); // width
        out.push(dim); // height
        out.push(0); // palette colors
        out.push(0); // reserved
        out.extend_from_slice(&1u16.to_le_bytes()); // planes
        out.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += data.len() as u32;
    }
    for (_, data) in entries {
        out.extend_from_slice(data);
    }
    out
}
