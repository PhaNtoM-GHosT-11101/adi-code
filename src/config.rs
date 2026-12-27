//! Configuration, cookie header parsing, per-problem drafts, and personal notes storage.

use crate::models::AppConfig;
use std::fs;
use std::path::PathBuf;

pub fn config_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("adi-code")
}

fn legacy_config_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("leetdesk")
        .join("config.json")
}

pub fn cache_dir() -> PathBuf {
    let adi = dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("adi-code");
    let legacy = dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("leetdesk");
    if adi.exists() || !legacy.exists() {
        adi
    } else {
        legacy
    }
}

pub fn data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("adi-code")
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.json")
}

pub fn load_config() -> AppConfig {
    let path = config_path();
    let raw = fs::read_to_string(&path).or_else(|_| fs::read_to_string(legacy_config_path()));
    let Ok(raw) = raw else {
        return AppConfig::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_config(cfg: &AppConfig) -> Result<(), String> {
    let dir = config_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create config dir: {e}"))?;
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Failed to serialize config: {e}"))?;
    let path = config_path();
    fs::write(&path, json).map_err(|e| format!("Failed to write config: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn safe_name(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect()
}

fn draft_path(slug: &str, lang_slug: &str) -> PathBuf {
    data_dir()
        .join("drafts")
        .join(format!("{}__{}.txt", safe_name(slug), safe_name(lang_slug)))
}

fn legacy_draft_path(slug: &str, lang_slug: &str) -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("leetdesk")
        .join("drafts")
        .join(format!("{}__{}.txt", safe_name(slug), safe_name(lang_slug)))
}

pub fn load_draft(slug: &str, lang_slug: &str) -> Option<String> {
    fs::read_to_string(draft_path(slug, lang_slug))
        .or_else(|_| fs::read_to_string(legacy_draft_path(slug, lang_slug)))
        .ok()
}

pub fn save_draft(slug: &str, lang_slug: &str, code: &str) -> Result<(), String> {
    let path = draft_path(slug, lang_slug);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create draft dir: {e}"))?;
    }
    fs::write(path, code).map_err(|e| format!("Failed to save draft: {e}"))
}

fn note_path(slug: &str) -> PathBuf {
    data_dir()
        .join("notes")
        .join(format!("{}.md", safe_name(slug)))
}

pub fn load_note(slug: &str) -> String {
    fs::read_to_string(note_path(slug)).unwrap_or_default()
}

pub fn save_note(slug: &str, text: &str) -> Result<(), String> {
    let path = note_path(slug);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create notes dir: {e}"))?;
    }
    fs::write(path, text).map_err(|e| format!("Failed to save note: {e}"))
}

/// Extract LEETCODE_SESSION and csrftoken from a raw browser Cookie header string.
pub fn parse_cookie_header(raw: &str) -> (Option<String>, Option<String>) {
    let mut session = None;
    let mut csrf = None;
    let cleaned = raw
        .trim()
        .strip_prefix("Cookie:")
        .or_else(|| raw.trim().strip_prefix("cookie:"))
        .unwrap_or(raw.trim());

    for part in cleaned.split(';') {
        let part = part.trim();
        if let Some((k, v)) = part.split_once('=') {
            let key = k.trim();
            let val = v.trim().trim_matches('"').to_string();
            if val.is_empty() {
                continue;
            }
            if key == "LEETCODE_SESSION" {
                session = Some(val);
            } else if key == "csrftoken" {
                csrf = Some(val);
            }
        }
    }
    (session, csrf)
}

#[cfg(test)]
mod tests {
    use super::parse_cookie_header;

    #[test]
    fn parses_full_cookie_header() {
        let raw = "Cookie: foo=bar; LEETCODE_SESSION=abc.def.ghi; csrftoken=tok123; baz=1";
        let (sess, csrf) = parse_cookie_header(raw);
        assert_eq!(sess.as_deref(), Some("abc.def.ghi"));
        assert_eq!(csrf.as_deref(), Some("tok123"));
    }

    #[test]
    fn handles_missing_values() {
        let (sess, csrf) = parse_cookie_header("foo=bar; LEETCODE_SESSION=");
        assert!(sess.is_none());
        assert!(csrf.is_none());
    }
}
