//! Background diagram downloader and disk cache for LeetCode `<img>` assets.

use crate::config::cache_dir;
use eframe::egui::ColorImage;
use reqwest::blocking::Client;
use reqwest::header::{HeaderMap, HeaderValue, REFERER, USER_AGENT};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

const DEFAULT_UA: &str =
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

fn fnv1a_64(s: &str) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn image_cache_path(url: &str) -> PathBuf {
    cache_dir()
        .join("images")
        .join(format!("{:016x}.img", fnv1a_64(url)))
}

pub fn fetch_and_decode(url: &str) -> Result<ColorImage, String> {
    let path = image_cache_path(url);

    let bytes = if let Ok(cached) = fs::read(&path) {
        if !cached.is_empty() {
            cached
        } else {
            download_image(url, &path)?
        }
    } else {
        download_image(url, &path)?
    };

    let decoded = image::load_from_memory(&bytes)
        .map_err(|e| format!("Failed to decode diagram image: {e}"))?;
    let rgba = decoded.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Ok(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

fn download_image(url: &str, cache_path: &PathBuf) -> Result<Vec<u8>, String> {
    let client = Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let mut headers = HeaderMap::new();
    headers.insert(USER_AGENT, HeaderValue::from_static(DEFAULT_UA));
    headers.insert(REFERER, HeaderValue::from_static("https://leetcode.com/"));

    let resp = client
        .get(url)
        .headers(headers)
        .send()
        .map_err(|e| format!("Failed to download diagram: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Image HTTP {}", resp.status().as_u16()));
    }

    let bytes = resp
        .bytes()
        .map_err(|e| format!("Failed reading image bytes: {e}"))?
        .to_vec();

    if let Some(parent) = cache_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(cache_path, &bytes);
    Ok(bytes)
}
