//! Core data models shared across the ADI Code API client, cache, config, and UI.

use serde::{Deserialize, Serialize};

/// Metadata for LeetCode's daily coding challenge.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyChallenge {
    pub date: String,
    pub frontend_id: String,
    pub title: String,
    pub title_slug: String,
    pub difficulty: Difficulty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Difficulty {
    Easy,
    Medium,
    Hard,
}

impl Difficulty {
    pub fn from_str(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "easy" => Difficulty::Easy,
            "hard" => Difficulty::Hard,
            _ => Difficulty::Medium,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Difficulty::Easy => "Easy",
            Difficulty::Medium => "Medium",
            Difficulty::Hard => "Hard",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProblemStatus {
    Todo,
    Solved,
    Attempted,
}

impl ProblemStatus {
    pub fn from_api(s: Option<&str>) -> Self {
        match s.map(|v| v.to_ascii_lowercase()).as_deref() {
            Some("ac") => ProblemStatus::Solved,
            Some("notac") => ProblemStatus::Attempted,
            _ => ProblemStatus::Todo,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProblemSummary {
    pub frontend_id: String,
    pub title: String,
    pub title_slug: String,
    pub difficulty: Difficulty,
    pub ac_rate: f64,
    pub paid_only: bool,
    pub status: ProblemStatus,
    pub topic_tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeSnippet {
    pub lang: String,
    pub lang_slug: String,
    pub code: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProblemDetail {
    pub question_id: String,
    pub frontend_id: String,
    pub title: String,
    pub title_slug: String,
    pub difficulty: Difficulty,
    pub content_html: String,
    pub content_text: String,
    pub likes: i64,
    pub dislikes: i64,
    pub ac_rate: f64,
    pub sample_test_case: String,
    pub example_testcases: String,
    pub topic_tags: Vec<String>,
    pub hints: Vec<String>,
    pub code_snippets: Vec<CodeSnippet>,
    pub is_paid_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserProfile {
    pub username: String,
    pub is_signed_in: bool,
    pub is_premium: bool,
    pub solved_total: Option<i64>,
    pub solved_easy: Option<i64>,
    pub solved_medium: Option<i64>,
    pub solved_hard: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JudgeResult {
    pub is_submit: bool,
    pub state: String,
    pub status_msg: String,
    pub status_code: Option<i64>,
    pub run_success: Option<bool>,
    pub status_runtime: Option<String>,
    pub runtime_percentile: Option<f64>,
    pub status_memory: Option<String>,
    pub memory_percentile: Option<f64>,
    pub total_correct: Option<i64>,
    pub total_testcases: Option<i64>,
    pub compile_error: Option<String>,
    pub full_compile_error: Option<String>,
    pub runtime_error: Option<String>,
    pub full_runtime_error: Option<String>,
    pub code_answer: Vec<String>,
    pub expected_code_answer: Vec<String>,
    pub std_output_list: Vec<String>,
    pub last_testcase: Option<String>,
    pub expected_output: Option<String>,
    pub code_output: Option<String>,
    pub compare_result: Option<String>,
    pub elapsed_ms: u128,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubmissionItem {
    pub id: String,
    pub status_display: String,
    pub lang: String,
    pub runtime: String,
    pub memory: String,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub leetcode_session: String,
    pub csrf_token: String,
    pub default_lang: String,
    pub site: String,
    pub font_size: f32,
    pub last_slug: Option<String>,
    #[serde(default = "default_statement_font_size")]
    pub statement_font_size: f32,
    #[serde(default = "default_bank_font_size")]
    pub bank_font_size: f32,
    #[serde(default = "default_console_font_size")]
    pub console_font_size: f32,
    #[serde(default = "default_terminal_font_size")]
    pub terminal_font_size: f32,
    #[serde(default = "default_bank_width")]
    pub bank_width: f32,
    #[serde(default = "default_problem_width")]
    pub problem_width: f32,
    #[serde(default = "default_bottom_height")]
    pub bottom_height: f32,
    #[serde(default = "default_true")]
    pub show_bank: bool,
    #[serde(default = "default_true")]
    pub show_problem: bool,
    #[serde(default = "default_true")]
    pub show_bottom: bool,
    #[serde(default = "default_theme_id")]
    pub theme_id: String,
    #[serde(default = "default_opacity")]
    pub opacity: f32,
    #[serde(default)]
    pub bookmarks: Vec<String>,
    #[serde(default = "default_scratchpad")]
    pub scratchpad_code: String,
    #[serde(default)]
    pub gemini_api_key: String,
    #[serde(default = "default_gemini_model")]
    pub gemini_model: String,
    #[serde(default = "default_true")]
    pub auto_generate_ai: bool,
    #[serde(default = "default_true")]
    pub var_colors: bool,
    #[serde(default = "default_true")]
    pub show_indent_guides: bool,
}

fn default_statement_font_size() -> f32 {
    14.0
}
fn default_bank_font_size() -> f32 {
    12.5
}
fn default_console_font_size() -> f32 {
    13.0
}
fn default_terminal_font_size() -> f32 {
    13.0
}
fn default_bank_width() -> f32 {
    290.0
}
fn default_problem_width() -> f32 {
    460.0
}
fn default_bottom_height() -> f32 {
    250.0
}
fn default_true() -> bool {
    true
}
fn default_theme_id() -> String {
    "omarchy-midnight".to_string()
}
fn default_opacity() -> f32 {
    0.94
}
fn default_gemini_model() -> String {
    "gemini-2.5-flash".to_string()
}
fn default_scratchpad() -> String {
    "# Quick Python 3 Practice Scratchpad\n# Press 'Run Scratchpad' to execute locally!\n\nnums = [2, 7, 11, 15]\nprint(\"Squares:\", [x * x for x in nums])\n".to_string()
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            leetcode_session: String::new(),
            csrf_token: String::new(),
            default_lang: "python3".to_string(),
            site: "https://leetcode.com".to_string(),
            font_size: 14.0,
            last_slug: None,
            statement_font_size: default_statement_font_size(),
            bank_font_size: default_bank_font_size(),
            console_font_size: default_console_font_size(),
            terminal_font_size: default_terminal_font_size(),
            bank_width: default_bank_width(),
            problem_width: default_problem_width(),
            bottom_height: default_bottom_height(),
            show_bank: true,
            show_problem: true,
            show_bottom: true,
            theme_id: default_theme_id(),
            opacity: default_opacity(),
            bookmarks: Vec::new(),
            scratchpad_code: default_scratchpad(),
            gemini_api_key: String::new(),
            gemini_model: default_gemini_model(),
            auto_generate_ai: true,
            var_colors: true,
            show_indent_guides: true,
        }
    }
}

impl AppConfig {
    pub fn has_auth(&self) -> bool {
        !self.leetcode_session.trim().is_empty() && !self.csrf_token.trim().is_empty()
    }
}
