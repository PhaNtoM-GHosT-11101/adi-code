//! Google Gemini AI solution generator and local per-problem cache for ADI Code.

use crate::config;
use crate::models::{AppConfig, ProblemDetail};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

/// Structured AI-generated answer stored locally per (problem slug, language slug).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiSolution {
    pub slug: String,
    pub lang_slug: String,
    pub model: String,
    pub approach: String,
    pub time_complexity: String,
    pub space_complexity: String,
    #[serde(default)]
    pub key_steps: Vec<String>,
    #[serde(default)]
    pub edge_cases: Vec<String>,
    pub code: String,
}

/// Structured AI review of a user's written code, including mistakes and topic deep-dive.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeReview {
    pub slug: String,
    pub lang_slug: String,
    pub model: String,
    pub is_correct: bool,
    pub verdict: String,
    pub summary: String,
    #[serde(default)]
    pub mistakes: Vec<String>,
    pub explanation: String,
    pub topic_understanding: String,
    pub time_complexity: String,
    pub space_complexity: String,
    #[serde(default)]
    pub suggested_fix: String,
}

/// Available Gemini model presets offered in the Settings UI.
pub const MODEL_PRESETS: &[&str] = &[
    "gemini-2.5-flash",
    "gemini-2.5-pro",
    "gemini-3.5-flash-lite",
    "gemini-3.8-flash",
];

fn safe_name(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect()
}

fn solution_path(slug: &str, lang_slug: &str) -> PathBuf {
    config::data_dir()
        .join("ai_solutions")
        .join(format!("{}__{}.json", safe_name(slug), safe_name(lang_slug)))
}

/// Returns the effective Gemini API key (config first, then `GEMINI_API_KEY` env var).
pub fn resolve_api_key(cfg: &AppConfig) -> Option<String> {
    let from_cfg = cfg.gemini_api_key.trim();
    if !from_cfg.is_empty() {
        return Some(from_cfg.to_string());
    }
    std::env::var("GEMINI_API_KEY")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn has_api_key(cfg: &AppConfig) -> bool {
    resolve_api_key(cfg).is_some()
}

pub fn api_key_source(cfg: &AppConfig) -> &'static str {
    if !cfg.gemini_api_key.trim().is_empty() {
        "config"
    } else if std::env::var("GEMINI_API_KEY")
        .ok()
        .is_some_and(|s| !s.trim().is_empty())
    {
        "env"
    } else {
        "none"
    }
}

pub fn load_cached_solution(slug: &str, lang_slug: &str) -> Option<AiSolution> {
    let raw = fs::read_to_string(solution_path(slug, lang_slug)).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn save_cached_solution(sol: &AiSolution) -> Result<(), String> {
    let path = solution_path(&sol.slug, &sol.lang_slug);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create ai_solutions dir: {e}"))?;
    }
    let json = serde_json::to_string_pretty(sol)
        .map_err(|e| format!("Failed to serialize AI solution: {e}"))?;
    fs::write(path, json).map_err(|e| format!("Failed to save AI solution: {e}"))
}

/// Calls Gemini to generate a structured approach + optimal LeetCode solution.
pub fn generate_solution(
    cfg: &AppConfig,
    detail: &ProblemDetail,
    lang_slug: &str,
    starter_code: &str,
) -> Result<AiSolution, String> {
    let api_key_check = resolve_api_key(cfg);
    if api_key_check.is_none() {
        return Err(
            "No Gemini API key configured. Open Account / AI Settings or set GEMINI_API_KEY."
                .to_string(),
        );
    }

    let lang_label = detail
        .code_snippets
        .iter()
        .find(|s| s.lang_slug == lang_slug)
        .map(|s| s.lang.as_str())
        .unwrap_or(lang_slug);

    let prompt = build_prompt(detail, lang_label, starter_code);

    let body = json!({
        "systemInstruction": {
            "parts": [{
                "text": "You are an expert competitive programmer and interview coach. Respond ONLY with valid JSON matching the requested schema. Do not wrap the JSON in markdown fences. Produce optimal, clean, bug-free LeetCode-ready code matching the exact starter signature."
            }]
        },
        "contents": [{
            "role": "user",
            "parts": [{ "text": prompt }]
        }],
        "generationConfig": {
            "temperature": 0.2,
            "responseMimeType": "application/json",
            "responseSchema": {
                "type": "OBJECT",
                "properties": {
                    "approach": { "type": "STRING" },
                    "time_complexity": { "type": "STRING" },
                    "space_complexity": { "type": "STRING" },
                    "key_steps": {
                        "type": "ARRAY",
                        "items": { "type": "STRING" }
                    },
                    "edge_cases": {
                        "type": "ARRAY",
                        "items": { "type": "STRING" }
                    },
                    "code": { "type": "STRING" }
                },
                "required": [
                    "approach",
                    "time_complexity",
                    "space_complexity",
                    "key_steps",
                    "edge_cases",
                    "code"
                ]
            }
        }
    });

    let raw_output = call_gemini_json(cfg, &body)?;
    let model = effective_model(cfg);
    let parsed = parse_solution_payload(&raw_output, &detail.title_slug, lang_slug, model)?;
    let _ = save_cached_solution(&parsed);
    Ok(parsed)
}

/// Calls Gemini to inspect the user's code, explain mistakes, and teach the underlying topic.
pub fn review_code(
    cfg: &AppConfig,
    detail: &ProblemDetail,
    lang_slug: &str,
    user_code: &str,
    judge_error_context: Option<&str>,
) -> Result<CodeReview, String> {
    if user_code.trim().is_empty() {
        return Err("Write some code in the editor first before running AI Check.".to_string());
    }

    let model = effective_model(cfg);
    let lang_label = detail
        .code_snippets
        .iter()
        .find(|s| s.lang_slug == lang_slug)
        .map(|s| s.lang.as_str())
        .unwrap_or(lang_slug);

    let prompt = build_review_prompt(detail, lang_label, user_code, judge_error_context);

    let body = json!({
        "systemInstruction": {
            "parts": [{
                "text": "You are an expert DSA mentor and code reviewer. Carefully inspect the student's code for correctness, edge cases, syntax errors, and time/space complexity. Respond ONLY with valid JSON matching the requested schema. Do not wrap the JSON in markdown fences. Be specific about exact lines/variables where they went wrong, and teach the underlying concept clearly so they genuinely master the topic."
            }]
        },
        "contents": [{
            "role": "user",
            "parts": [{ "text": prompt }]
        }],
        "generationConfig": {
            "temperature": 0.2,
            "responseMimeType": "application/json",
            "responseSchema": {
                "type": "OBJECT",
                "properties": {
                    "is_correct": { "type": "BOOLEAN" },
                    "verdict": { "type": "STRING" },
                    "summary": { "type": "STRING" },
                    "mistakes": {
                        "type": "ARRAY",
                        "items": { "type": "STRING" }
                    },
                    "explanation": { "type": "STRING" },
                    "topic_understanding": { "type": "STRING" },
                    "time_complexity": { "type": "STRING" },
                    "space_complexity": { "type": "STRING" },
                    "suggested_fix": { "type": "STRING" }
                },
                "required": [
                    "is_correct",
                    "verdict",
                    "summary",
                    "mistakes",
                    "explanation",
                    "topic_understanding",
                    "time_complexity",
                    "space_complexity",
                    "suggested_fix"
                ]
            }
        }
    });

    let raw_output = call_gemini_json(cfg, &body)?;
    parse_review_payload(&raw_output, &detail.title_slug, lang_slug, model)
}

fn effective_model(cfg: &AppConfig) -> &str {
    let m = cfg.gemini_model.trim();
    if m.is_empty() {
        "gemini-2.5-flash"
    } else {
        m
    }
}

fn call_gemini_json(cfg: &AppConfig, body: &Value) -> Result<String, String> {
    let api_key = resolve_api_key(cfg).ok_or_else(|| {
        "No Gemini API key configured. Open Account / AI Settings or set GEMINI_API_KEY.".to_string()
    })?;
    let model = effective_model(cfg);

    let client = Client::builder()
        .timeout(Duration::from_secs(60))
        .gzip(true)
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {e}"))?;

    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
    );

    let mut last_err = String::new();
    let mut response_text = None;

    for attempt in 0..2 {
        let resp = match client
            .post(&url)
            .header("x-goog-api-key", &api_key)
            .header("content-type", "application/json")
            .json(body)
            .send()
        {
            Ok(r) => r,
            Err(e) => {
                last_err = format!("Gemini network error: {e}");
                break;
            }
        };

        let status = resp.status();
        let text = resp
            .text()
            .map_err(|e| format!("Failed reading Gemini response: {e}"))?;

        if status.is_success() {
            response_text = Some(text);
            break;
        }

        let msg = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| v["error"]["message"].as_str().map(|s| s.to_string()))
            .unwrap_or_else(|| truncate(&text, 240));
        last_err = format!("Gemini HTTP {}: {msg}", status.as_u16());

        // Retry once on transient overload / rate-limit responses.
        let transient = matches!(status.as_u16(), 429 | 500 | 503 | 504);
        if transient && attempt == 0 {
            std::thread::sleep(Duration::from_millis(1500));
            continue;
        }
        break;
    }

    let text = response_text.ok_or(last_err)?;
    let val: Value = serde_json::from_str(&text)
        .map_err(|e| format!("Invalid JSON from Gemini ({e})"))?;

    extract_response_text(&val).ok_or_else(|| "Gemini returned an empty response.".to_string())
}

fn build_prompt(detail: &ProblemDetail, lang_label: &str, starter_code: &str) -> String {
    let tags = if detail.topic_tags.is_empty() {
        "None".to_string()
    } else {
        detail.topic_tags.join(", ")
    };

    let statement = truncate(&detail.content_text, 6000);
    format!(
        "Solve this LeetCode problem in {lang_label}.\n\
         \n\
         Problem: #{}. {} ({})\n\
         Topics: {tags}\n\
         \n\
         Statement:\n\
         {statement}\n\
         \n\
         Starter code (keep the exact class/method signature and include any needed imports):\n\
         {starter_code}\n\
         \n\
         Return JSON with:\n\
         - approach: concise explanation of the intuition and optimal algorithm (2-4 sentences).\n\
         - time_complexity: e.g. \"O(n)\".\n\
         - space_complexity: e.g. \"O(n)\".\n\
         - key_steps: 3-6 short bullet steps making it super easy to write out yourself.\n\
         - edge_cases: 2-4 brief edge cases to watch out for.\n\
         - code: complete, ready-to-submit {lang_label} solution matching the starter code.",
        detail.frontend_id,
        detail.title,
        detail.difficulty.label(),
    )
}

fn extract_response_text(val: &Value) -> Option<String> {
    let parts = val["candidates"].get(0)?["content"]["parts"].as_array()?;
    let mut combined = String::new();
    for part in parts {
        // Skip internal reasoning/thought chunks emitted by thinking models.
        if part.get("thought").and_then(|v| v.as_bool()).unwrap_or(false) {
            continue;
        }
        if let Some(t) = part.get("text").and_then(|v| v.as_str()) {
            combined.push_str(t);
        }
    }
    if combined.trim().is_empty() {
        None
    } else {
        Some(combined)
    }
}

fn strip_code_fences(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("```") {
        let after_lang = rest
            .split_once('\n')
            .map(|(_, body)| body)
            .unwrap_or(rest);
        after_lang
            .trim_end()
            .strip_suffix("```")
            .map(|s| s.trim())
            .unwrap_or(after_lang.trim())
    } else {
        trimmed
    }
}

#[derive(Deserialize)]
struct RawAiPayload {
    #[serde(default)]
    approach: String,
    #[serde(default)]
    time_complexity: String,
    #[serde(default)]
    space_complexity: String,
    #[serde(default)]
    key_steps: Vec<String>,
    #[serde(default)]
    edge_cases: Vec<String>,
    #[serde(default)]
    code: String,
}

fn parse_solution_payload(
    raw: &str,
    slug: &str,
    lang_slug: &str,
    model: &str,
) -> Result<AiSolution, String> {
    let cleaned = strip_code_fences(raw);
    let payload: RawAiPayload = serde_json::from_str(cleaned)
        .map_err(|e| format!("Could not parse AI JSON ({e}): {}", truncate(cleaned, 200)))?;

    Ok(AiSolution {
        slug: slug.to_string(),
        lang_slug: lang_slug.to_string(),
        model: model.to_string(),
        approach: payload.approach.trim().to_string(),
        time_complexity: if payload.time_complexity.trim().is_empty() {
            "-".to_string()
        } else {
            payload.time_complexity.trim().to_string()
        },
        space_complexity: if payload.space_complexity.trim().is_empty() {
            "-".to_string()
        } else {
            payload.space_complexity.trim().to_string()
        },
        key_steps: payload
            .key_steps
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        edge_cases: payload
            .edge_cases
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        code: payload.code.trim_end().to_string(),
    })
}

fn build_review_prompt(
    detail: &ProblemDetail,
    lang_label: &str,
    user_code: &str,
    judge_error_context: Option<&str>,
) -> String {
    let tags = if detail.topic_tags.is_empty() {
        "None".to_string()
    } else {
        detail.topic_tags.join(", ")
    };
    let statement = truncate(&detail.content_text, 5000);
    let judge_block = match judge_error_context {
        Some(ctx) if !ctx.trim().is_empty() => format!(
            "\nLatest Judge Result / Error Context:\n{}\n",
            truncate(ctx.trim(), 2000)
        ),
        _ => String::new(),
    };

    format!(
        "Review this student's {lang_label} code for the LeetCode problem below.\n\
         \n\
         Problem: #{}. {} ({})\n\
         Topics: {tags}\n\
         \n\
         Statement:\n\
         {statement}\n\
         {judge_block}\n\
         Student's Code:\n\
         ```{lang_label}\n\
         {}\n\
         ```\n\
         \n\
         Return JSON with:\n\
         - is_correct: true only if the code is completely correct for all valid inputs and constraints.\n\
         - verdict: short label like \"Correct (Optimal)\", \"Correct (Can Optimize)\", \"Wrong Answer\", \"Edge Case Missing\", \"Time Limit Risk\", or \"Syntax / Runtime Error\".\n\
         - summary: 1-2 sentence direct assessment.\n\
         - mistakes: array of specific mistakes (quote exact lines/expressions and say why each is wrong). Empty array if fully correct.\n\
         - explanation: clear step-by-step explanation of what went wrong (or why their logic works) and how to fix or improve it.\n\
         - topic_understanding: teach the underlying algorithm/data structure pattern for this problem clearly (mental model, invariant, when to recognize this pattern, and common pitfalls).\n\
         - time_complexity: complexity of the student's code (e.g. \"O(n^2)\").\n\
         - space_complexity: space complexity of the student's code (e.g. \"O(1)\").\n\
         - suggested_fix: complete corrected {lang_label} code matching the starter signature (or an optimized version if already correct).",
        detail.frontend_id,
        detail.title,
        detail.difficulty.label(),
        truncate(user_code, 8000),
    )
}

#[derive(Deserialize)]
struct RawReviewPayload {
    #[serde(default)]
    is_correct: bool,
    #[serde(default)]
    verdict: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    mistakes: Vec<String>,
    #[serde(default)]
    explanation: String,
    #[serde(default)]
    topic_understanding: String,
    #[serde(default)]
    time_complexity: String,
    #[serde(default)]
    space_complexity: String,
    #[serde(default)]
    suggested_fix: String,
}

fn parse_review_payload(
    raw: &str,
    slug: &str,
    lang_slug: &str,
    model: &str,
) -> Result<CodeReview, String> {
    let cleaned = strip_code_fences(raw);
    let payload: RawReviewPayload = serde_json::from_str(cleaned)
        .map_err(|e| format!("Could not parse AI review JSON ({e}): {}", truncate(cleaned, 200)))?;

    Ok(CodeReview {
        slug: slug.to_string(),
        lang_slug: lang_slug.to_string(),
        model: model.to_string(),
        is_correct: payload.is_correct,
        verdict: if payload.verdict.trim().is_empty() {
            if payload.is_correct {
                "Correct".to_string()
            } else {
                "Needs Fix".to_string()
            }
        } else {
            payload.verdict.trim().to_string()
        },
        summary: payload.summary.trim().to_string(),
        mistakes: payload
            .mistakes
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        explanation: payload.explanation.trim().to_string(),
        topic_understanding: payload.topic_understanding.trim().to_string(),
        time_complexity: if payload.time_complexity.trim().is_empty() {
            "-".to_string()
        } else {
            payload.time_complexity.trim().to_string()
        },
        space_complexity: if payload.space_complexity.trim().is_empty() {
            "-".to_string()
        } else {
            payload.space_complexity.trim().to_string()
        },
        suggested_fix: payload.suggested_fix.trim_end().to_string(),
    })
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        let mut end = max;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}...", &s[..end])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fenced_and_plain_json() {
        let raw = "```json\n{\"approach\":\"Use a hash map.\",\"time_complexity\":\"O(n)\",\"space_complexity\":\"O(n)\",\"key_steps\":[\"Init map\"],\"edge_cases\":[\"Empty\"],\"code\":\"class Solution:\\n    pass\"}\n```";
        let sol = parse_solution_payload(raw, "two-sum", "python3", "gemini-2.5-flash").unwrap();
        assert_eq!(sol.approach, "Use a hash map.");
        assert_eq!(sol.time_complexity, "O(n)");
        assert_eq!(sol.key_steps, vec!["Init map"]);
        assert_eq!(sol.code, "class Solution:\n    pass");
    }

    #[test]
    fn skips_thought_parts_in_response() {
        let val = json!({
            "candidates": [{
                "content": {
                    "parts": [
                        { "thought": true, "text": "thinking..." },
                        { "text": "{\"approach\":\"ok\"}" }
                    ]
                }
            }]
        });
        assert_eq!(
            extract_response_text(&val).as_deref(),
            Some("{\"approach\":\"ok\"}")
        );
    }

    #[test]
    fn parses_code_review_json() {
        let raw = r#"{"is_correct":false,"verdict":"Wrong Answer","summary":"Loop skips last element.","mistakes":["range(len(nums)-1) misses last index"],"explanation":"Change upper bound to len(nums).","topic_understanding":"Always verify loop invariants and bounds.","time_complexity":"O(n)","space_complexity":"O(1)","suggested_fix":"for i in range(len(nums)): pass"}"#;
        let rev = parse_review_payload(raw, "two-sum", "python3", "gemini-2.5-flash").unwrap();
        assert!(!rev.is_correct);
        assert_eq!(rev.verdict, "Wrong Answer");
        assert_eq!(rev.mistakes.len(), 1);
        assert!(rev.topic_understanding.contains("invariants"));
    }
}
