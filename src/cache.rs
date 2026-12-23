//! Local disk cache for the LeetCode question bank and problem details.

use crate::config::cache_dir;
use crate::models::{ProblemDetail, ProblemSummary};
use std::fs;
use std::path::PathBuf;

fn problems_cache_path() -> PathBuf {
    cache_dir().join("problems.json")
}

fn detail_cache_path(slug: &str) -> PathBuf {
    let safe_slug: String = slug
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    cache_dir().join("details").join(format!("{safe_slug}.json"))
}

pub fn load_problems_cache() -> Option<Vec<ProblemSummary>> {
    let raw = fs::read_to_string(problems_cache_path()).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn save_problems_cache(problems: &[ProblemSummary]) -> Result<(), String> {
    let dir = cache_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create cache dir: {e}"))?;
    let json = serde_json::to_string(problems)
        .map_err(|e| format!("Failed to serialize problems cache: {e}"))?;
    fs::write(problems_cache_path(), json).map_err(|e| format!("Failed to write cache: {e}"))
}

pub fn load_detail_cache(slug: &str) -> Option<ProblemDetail> {
    let raw = fs::read_to_string(detail_cache_path(slug)).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn save_detail_cache(detail: &ProblemDetail) -> Result<(), String> {
    let path = detail_cache_path(&detail.title_slug);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create cache dir: {e}"))?;
    }
    let json = serde_json::to_string(detail)
        .map_err(|e| format!("Failed to serialize detail cache: {e}"))?;
    fs::write(path, json).map_err(|e| format!("Failed to write detail cache: {e}"))
}
