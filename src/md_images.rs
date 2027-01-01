//! On-demand downloads and caching for Markdown images and SVG badges.
//!
//! Images are public downloads (never sent a GitHub token). Each URL is fetched once; the
//! result is cached and a broadcast event tells the UI to redraw when it arrives.

use crate::message::Message;
use iced::widget::image as iced_image;
use iced::widget::svg as iced_svg;
use iced::{ContentFit, Length};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;

const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_CACHE_ENTRIES: usize = 128;
const FAILED_RETRY_AFTER: Duration = Duration::from_secs(20);
/// Rejects raster images whose decoded RGBA texture would be too large.
const MAX_PIXELS: u64 = 16_000_000;
const MAX_SIDE: u32 = 8192;

static EVENTS: LazyLock<broadcast::Sender<String>> = LazyLock::new(|| broadcast::channel(256).0);
static CACHE: LazyLock<Mutex<HashMap<String, Entry>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static RUNTIME: LazyLock<Option<tokio::runtime::Runtime>> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .ok()
});

#[derive(Clone)]
enum Entry {
    Loading,
    Ready(MarkdownImage),
    Failed(String, Instant),
}

/// What a Markdown image lookup found in the cache.
pub enum Lookup {
    Loading,
    Ready(MarkdownImage),
    Failed(String),
}

#[derive(Clone)]
pub enum MarkdownImageKind {
    Raster(iced_image::Handle),
    Svg(iced_svg::Handle),
}

/// A downloaded image ready to be shown by the Markdown renderer.
#[derive(Clone)]
pub struct MarkdownImage {
    pub kind: MarkdownImageKind,
    pub width: f32,
    pub height: f32,
}

impl MarkdownImage {
    /// Returns the on-screen size, keeping the aspect ratio and never upscaling.
    pub fn display_size(&self, max_w: f32, max_h: f32) -> (f32, f32) {
        let w = self.width.max(1.0);
        let h = self.height.max(1.0);
        let scale = (max_w / w).min(max_h / h).min(1.0);
        ((w * scale).max(1.0).round(), (h * scale).max(1.0).round())
    }

    /// Builds the image or SVG widget for the given maximum display box.
    pub fn widget<'a>(&self, max_w: f32, max_h: f32) -> iced::Element<'a, Message> {
        let (w, h) = self.display_size(max_w, max_h);
        match &self.kind {
            MarkdownImageKind::Raster(handle) => iced_image(handle.clone())
                .width(Length::Fixed(w))
                .height(Length::Fixed(h))
                .content_fit(ContentFit::Contain)
                .into(),
            MarkdownImageKind::Svg(handle) => iced_svg(handle.clone())
                .width(Length::Fixed(w))
                .height(Length::Fixed(h))
                .content_fit(ContentFit::Contain)
                .into(),
        }
    }
}

/// Broadcast receiver that fires with the URL of each finished download.
pub fn events() -> broadcast::Receiver<String> {
    EVENTS.subscribe()
}

/// Looks up `url` and starts a download when it has not been requested yet.
pub fn request(url: &str) -> Lookup {
    let url = url.trim();
    if url.is_empty() || !(url.starts_with("https://") || url.starts_with("http://")) {
        return Lookup::Failed("Unsupported image address.".to_string());
    }
    {
        let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = cache.get(url) {
            match entry {
                Entry::Loading => return Lookup::Loading,
                Entry::Ready(image) => return Lookup::Ready(image.clone()),
                Entry::Failed(error, at) => {
                    if at.elapsed() < FAILED_RETRY_AFTER {
                        return Lookup::Failed(error.clone());
                    }
                    // Transient network failures can be retried after a short pause.
                }
            }
        }
        cache.insert(url.to_string(), Entry::Loading);
    }
    spawn_fetch(url.to_string());
    Lookup::Loading
}

fn finish(url: String, result: Result<MarkdownImage, String>) {
    {
        let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if !cache.contains_key(&url) && cache.len() >= MAX_CACHE_ENTRIES {
            if let Some(old) = cache
                .iter()
                .find(|(_, entry)| !matches!(entry, Entry::Loading))
                .map(|(key, _)| key.clone())
            {
                cache.remove(&old);
            }
        }
        let entry = match result {
            Ok(image) => Entry::Ready(image),
            Err(error) => Entry::Failed(error, Instant::now()),
        };
        cache.insert(url.clone(), entry);
    }
    let _ = EVENTS.send(url);
}

fn spawn_fetch(url: String) {
    match RUNTIME.as_ref() {
        Some(runtime) => {
            runtime.spawn(async move {
                let result = fetch_image(&url).await;
                finish(url, result);
            });
        }
        None => finish(url, Err("The image loader could not start.".to_string())),
    }
}

async fn fetch_image(url: &str) -> Result<MarkdownImage, String> {
    let client = reqwest::Client::builder()
        .user_agent(format!("Patchwork/{}", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;
    let mut response = client
        .get(url)
        .header(
            reqwest::header::ACCEPT,
            "image/svg+xml,image/webp,image/png,image/jpeg,image/gif,image/bmp,*/*;q=0.5",
        )
        .send()
        .await
        .map_err(|e| format!("download failed: {e}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("HTTP {}", status.as_u16()));
    }
    if let Some(length) = response.content_length() {
        if length > MAX_BYTES as u64 {
            return Err("image is larger than 8 MB".to_string());
        }
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| format!("download failed: {e}"))?
    {
        if bytes.len() + chunk.len() > MAX_BYTES {
            return Err("image is larger than 8 MB".to_string());
        }
        bytes.extend_from_slice(&chunk);
    }
    decode_image(url, &content_type, bytes)
}

/// Turns downloaded bytes into an image or SVG handle. Used by tests with sample bytes.
pub fn decode_image(url: &str, content_type: &str, bytes: Vec<u8>) -> Result<MarkdownImage, String> {
    if bytes.is_empty() {
        return Err("empty image".to_string());
    }
    if bytes.len() > MAX_BYTES {
        return Err("image is larger than 8 MB".to_string());
    }
    let lower_url = url
        .split(['?', '#'])
        .next()
        .unwrap_or(url)
        .to_ascii_lowercase();
    let head_bytes = &bytes[..bytes.len().min(2048)];
    let head = String::from_utf8_lossy(head_bytes);
    let head = head.trim_start_matches('\u{feff}').trim_start().to_ascii_lowercase();
    let is_svg = content_type.contains("svg")
        || lower_url.ends_with(".svg")
        || head.starts_with("<svg")
        || (head.starts_with("<?xml") && head.contains("<svg"));
    if is_svg {
        let text = String::from_utf8_lossy(&bytes);
        if !text.to_ascii_lowercase().contains("<svg") {
            return Err("not a valid SVG image".to_string());
        }
        let (width, height) = parse_svg_size(&text).unwrap_or((160.0, 40.0));
        return Ok(MarkdownImage {
            kind: MarkdownImageKind::Svg(iced_svg::Handle::from_memory(bytes)),
            width,
            height,
        });
    }
    let (width, height) = image::ImageReader::new(std::io::Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|e| format!("unsupported image: {e}"))?
        .into_dimensions()
        .map_err(|e| format!("unsupported image: {e}"))?;
    if width == 0 || height == 0 {
        return Err("image has no size".to_string());
    }
    if width > MAX_SIDE || height > MAX_SIDE || (width as u64) * (height as u64) > MAX_PIXELS {
        return Err("image dimensions are too large".to_string());
    }
    Ok(MarkdownImage {
        kind: MarkdownImageKind::Raster(iced_image::Handle::from_bytes(bytes)),
        width: width as f32,
        height: height as f32,
    })
}

/// Reads the `width`/`height` or `viewBox` of an SVG document.
pub fn parse_svg_size(svg: &str) -> Option<(f32, f32)> {
    let start = svg.find("<svg")?;
    let end_rel = svg[start..].find('>')?;
    let tag = &svg[start..start + end_rel + 1];
    let parse_px = |value: &str| -> Option<f32> {
        let trimmed = value.trim();
        let trimmed = trimmed.strip_suffix("px").unwrap_or(trimmed).trim();
        let number: f32 = trimmed.parse().ok()?;
        if number > 0.0 && number.is_finite() {
            Some(number)
        } else {
            None
        }
    };
    let width = find_svg_attr(tag, "width").as_deref().and_then(parse_px);
    let height = find_svg_attr(tag, "height").as_deref().and_then(parse_px);
    if let (Some(w), Some(h)) = (width, height) {
        return Some((w, h));
    }
    if let Some(view_box) = find_svg_attr(tag, "viewBox") {
        let numbers: Vec<f32> = view_box
            .split(|ch: char| ch.is_whitespace() || ch == ',')
            .filter_map(|part| part.parse::<f32>().ok())
            .collect();
        if numbers.len() == 4 && numbers[2] > 0.0 && numbers[3] > 0.0 {
            return Some((numbers[2], numbers[3]));
        }
    }
    match (width, height) {
        (Some(w), None) => Some((w, w / 2.0)),
        (None, Some(h)) => Some((h * 2.0, h)),
        _ => None,
    }
}

fn find_svg_attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let needle = name.to_ascii_lowercase();
    let mut from = 0usize;
    while let Some(rel) = lower[from..].find(&needle) {
        let abs = from + rel;
        let before_ok = abs == 0
            || matches!(
                lower.as_bytes()[abs - 1],
                b' ' | b'\t' | b'\n' | b'\r' | b'<' | b'/'
            );
        if before_ok {
            let mut idx = abs + needle.len();
            let bytes = tag.as_bytes();
            while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
                idx += 1;
            }
            if idx < bytes.len() && bytes[idx] == b'=' {
                idx += 1;
                while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
                    idx += 1;
                }
                if idx < bytes.len() {
                    let quote = bytes[idx];
                    if quote == b'"' || quote == b'\'' {
                        let start = idx + 1;
                        if let Some(end) = tag[start..].find(quote as char) {
                            return Some(tag[start..start + end].to_string());
                        }
                    } else {
                        let end = tag[idx..]
                            .find(|ch: char| ch.is_whitespace() || ch == '>' || ch == '/')
                            .map(|offset| idx + offset)
                            .unwrap_or(tag.len());
                        return Some(tag[idx..end].to_string());
                    }
                }
            }
        }
        from = abs + needle.len();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_sizes_come_from_attributes_or_view_box() {
        assert_eq!(
            parse_svg_size(r#"<svg xmlns="http://www.w3.org/2000/svg" width="88" height="20">"#),
            Some((88.0, 20.0))
        );
        assert_eq!(
            parse_svg_size(r#"<svg viewBox="0 0 120 30" xmlns="http://www.w3.org/2000/svg">"#),
            Some((120.0, 30.0))
        );
        assert_eq!(
            parse_svg_size(r#"<svg width="120px" height="24px">"#),
            Some((120.0, 24.0))
        );
        assert_eq!(parse_svg_size(r#"<svg width="40">"#), Some((40.0, 20.0)));
        assert_eq!(parse_svg_size("<div></div>"), None);
    }

    #[test]
    fn svg_badges_decode_as_svg() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="88" height="20"><rect width="88" height="20" fill="#4c1"/><text x="4" y="14">passing</text></svg>"##;
        let image = decode_image("https://img.shields.io/badge/build-passing.svg", "image/svg+xml", svg.to_vec()).unwrap();
        assert!(matches!(image.kind, MarkdownImageKind::Svg(_)));
        assert_eq!((image.width, image.height), (88.0, 20.0));
        assert_eq!(image.display_size(560.0, 40.0), (88.0, 20.0));
        assert_eq!(image.display_size(44.0, 40.0), (44.0, 10.0));
    }

    #[test]
    fn raster_images_decode_with_natural_size() {
        let mut png = Vec::new();
        let pixels = image::RgbaImage::from_pixel(4, 3, image::Rgba([156, 211, 192, 255]));
        image::DynamicImage::ImageRgba8(pixels)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let image = decode_image("https://example.com/pic.png", "image/png", png).unwrap();
        assert!(matches!(image.kind, MarkdownImageKind::Raster(_)));
        assert_eq!((image.width, image.height), (4.0, 3.0));
        assert_eq!(image.display_size(560.0, 400.0), (4.0, 3.0));
        assert_eq!(image.display_size(2.0, 400.0), (2.0, 2.0));
        assert!(decode_image("https://example.com/bad.png", "image/png", b"not an image".to_vec()).is_err());
    }

    #[test]
    fn unsupported_addresses_fail_without_network() {
        assert!(matches!(request("not-a-url"), Lookup::Failed(_)));
        assert!(matches!(request(""), Lookup::Failed(_)));
    }
}
