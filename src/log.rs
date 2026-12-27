//! Persistent practice log (runs, submits, AI code reviews) with Markdown/CSV/JSON export.

use crate::config;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// A single recorded coding attempt, judge run/submit, or AI code review.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub id: u64,
    pub timestamp: String,
    pub event_type: String, // "ai_check" | "run" | "submit"
    pub question_id: String,
    pub title: String,
    pub slug: String,
    pub difficulty: String,
    pub lang: String,
    pub code: String,
    pub status: String,
    #[serde(default)]
    pub error_detail: String,
    #[serde(default)]
    pub ai_explanation: String,
    #[serde(default)]
    pub topic_understanding: String,
    #[serde(default)]
    pub suggested_fix: String,
    #[serde(default)]
    pub runtime: String,
    #[serde(default)]
    pub memory: String,
}

const MAX_LOG_ENTRIES: usize = 500;

pub fn log_path() -> PathBuf {
    config::data_dir().join("practice_log.json")
}

pub fn export_dir() -> PathBuf {
    if let Some(dl) = dirs::download_dir() {
        if dl.exists() {
            return dl;
        }
    }
    config::data_dir().join("exports")
}

/// Returns current UTC timestamp formatted as `YYYY-MM-DD HH:MM:SS UTC`.
pub fn now_timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    format_unix_utc(secs)
}

pub fn now_id() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(1)
}

fn now_file_stamp() -> String {
    now_timestamp()
        .replace(':', "")
        .replace(' ', "_")
        .replace("_UTC", "")
}

/// Howard Hinnant's civil-from-days algorithm (zero external deps).
pub fn format_unix_utc(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let day_secs = secs.rem_euclid(86_400);
    let hour = day_secs / 3600;
    let min = (day_secs % 3600) / 60;
    let sec = day_secs % 60;

    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };

    format!("{year:04}-{m:02}-{d:02} {hour:02}:{min:02}:{sec:02} UTC")
}

pub fn load_log() -> Vec<LogEntry> {
    let Ok(raw) = fs::read_to_string(log_path()) else {
        return Vec::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_log(entries: &[LogEntry]) -> Result<(), String> {
    let path = log_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create log dir: {e}"))?;
    }
    let json = serde_json::to_string_pretty(entries)
        .map_err(|e| format!("Failed to serialize practice log: {e}"))?;
    fs::write(&path, json).map_err(|e| format!("Failed to write practice log: {e}"))
}

pub fn append_entry(entries: &mut Vec<LogEntry>, entry: LogEntry) {
    entries.insert(0, entry);
    if entries.len() > MAX_LOG_ENTRIES {
        entries.truncate(MAX_LOG_ENTRIES);
    }
    let _ = save_log(entries);
}

pub fn clear_log(entries: &mut Vec<LogEntry>) -> Result<(), String> {
    entries.clear();
    save_log(entries)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Markdown,
    Csv,
    Json,
}

impl ExportFormat {
    pub fn ext(self) -> &'static str {
        match self {
            ExportFormat::Markdown => "md",
            ExportFormat::Csv => "csv",
            ExportFormat::Json => "json",
        }
    }
}

pub fn export_entries(
    entries: &[LogEntry],
    format: ExportFormat,
    scope_label: &str,
) -> Result<PathBuf, String> {
    let dir = export_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create export dir: {e}"))?;
    let safe_scope: String = scope_label
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    let filename = format!(
        "adi-code-log_{}_{}.{}",
        if safe_scope.is_empty() {
            "all"
        } else {
            &safe_scope
        },
        now_file_stamp(),
        format.ext()
    );
    let path = dir.join(filename);
    let content = match format {
        ExportFormat::Markdown => render_markdown(entries),
        ExportFormat::Csv => render_csv(entries),
        ExportFormat::Json => serde_json::to_string_pretty(entries)
            .map_err(|e| format!("Failed to encode JSON export: {e}"))?,
    };
    fs::write(&path, content).map_err(|e| format!("Failed to write export file: {e}"))?;
    Ok(path)
}

pub fn render_markdown(entries: &[LogEntry]) -> String {
    let mut out = String::new();
    out.push_str("# ADI Code Practice Log\n\n");
    out.push_str(&format!(
        "_Exported: {} • {} entries_\n\n",
        now_timestamp(),
        entries.len()
    ));

    if entries.is_empty() {
        out.push_str("_No entries recorded._\n");
        return out;
    }

    for (i, e) in entries.iter().enumerate() {
        out.push_str(&format!(
            "---\n\n## {}. #{}. {} ({})\n\n",
            i + 1,
            e.question_id,
            e.title,
            e.difficulty
        ));
        out.push_str(&format!(
            "- **Time:** {}\n- **Event:** `{}`\n- **Language:** `{}`\n- **Status / Verdict:** **{}**\n",
            e.timestamp, e.event_type, e.lang, e.status
        ));
        if !e.runtime.is_empty() || !e.memory.is_empty() {
            out.push_str(&format!(
                "- **Performance:** Runtime `{}` | Memory `{}`\n",
                if e.runtime.is_empty() { "-" } else { &e.runtime },
                if e.memory.is_empty() { "-" } else { &e.memory }
            ));
        }
        out.push('\n');

        if !e.error_detail.trim().is_empty() {
            out.push_str("### Error / Mistakes\n\n");
            out.push_str(&format!("{}\n\n", e.error_detail.trim()));
        }
        if !e.ai_explanation.trim().is_empty() {
            out.push_str("### Explanation\n\n");
            out.push_str(&format!("{}\n\n", e.ai_explanation.trim()));
        }
        if !e.topic_understanding.trim().is_empty() {
            out.push_str("### Topic Understanding\n\n");
            out.push_str(&format!("{}\n\n", e.topic_understanding.trim()));
        }
        out.push_str("### Code Written\n\n");
        out.push_str(&format!("```{}\n{}\n```\n\n", e.lang, e.code.trim_end()));
        if !e.suggested_fix.trim().is_empty() {
            out.push_str("### Suggested Fix\n\n");
            out.push_str(&format!(
                "```{}\n{}\n```\n\n",
                e.lang,
                e.suggested_fix.trim_end()
            ));
        }
    }
    out
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn render_csv(entries: &[LogEntry]) -> String {
    let mut out = String::from(
        "timestamp,event_type,question_id,title,slug,difficulty,lang,status,runtime,memory,error_detail,ai_explanation,topic_understanding,code,suggested_fix\n",
    );
    for e in entries {
        let fields = [
            csv_escape(&e.timestamp),
            csv_escape(&e.event_type),
            csv_escape(&e.question_id),
            csv_escape(&e.title),
            csv_escape(&e.slug),
            csv_escape(&e.difficulty),
            csv_escape(&e.lang),
            csv_escape(&e.status),
            csv_escape(&e.runtime),
            csv_escape(&e.memory),
            csv_escape(&e.error_detail),
            csv_escape(&e.ai_explanation),
            csv_escape(&e.topic_understanding),
            csv_escape(&e.code),
            csv_escape(&e.suggested_fix),
        ];
        out.push_str(&fields.join(","));
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_unix_epoch_correctly() {
        assert_eq!(format_unix_utc(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(format_unix_utc(1_735_689_600), "2025-01-01 00:00:00 UTC");
    }

    #[test]
    fn renders_markdown_and_csv_with_escaping() {
        let entries = vec![LogEntry {
            id: 1,
            timestamp: "2026-12-28 00:00:00 UTC".into(),
            event_type: "ai_check".into(),
            question_id: "1".into(),
            title: "Two Sum".into(),
            slug: "two-sum".into(),
            difficulty: "Easy".into(),
            lang: "python3".into(),
            code: "def f(x):\n    return x".into(),
            status: "Bug / Wrong Answer".into(),
            error_detail: "Missed \"complement\", off-by-one".into(),
            ai_explanation: "Store seen values in a dict.".into(),
            topic_understanding: "Hash maps give O(1) average lookup.".into(),
            suggested_fix: "seen = {}".into(),
            runtime: "".into(),
            memory: "".into(),
        }];

        let md = render_markdown(&entries);
        assert!(md.contains("#1. Two Sum"));
        assert!(md.contains("Hash maps give O(1) average lookup."));

        let csv = render_csv(&entries);
        assert!(csv.contains("\"Missed \"\"complement\"\", off-by-one\""));
        assert!(csv.contains("\"def f(x):\n    return x\""));
    }
}
