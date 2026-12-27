//! Main `eframe`/`egui` application state, layout panels, command palette, and event loop.

use crate::ai::{self, AiSolution, CodeReview};
use crate::api;
use crate::cache;
use crate::config;
use crate::editor;
use crate::html::{self, DocBlock, RichSpan};
use crate::images;
use crate::log::{self, ExportFormat, LogEntry};
use crate::models::{
    AppConfig, DailyChallenge, Difficulty, JudgeResult, ProblemDetail, ProblemStatus,
    ProblemSummary, SubmissionItem, UserProfile,
};
use crate::snippets;
use crate::syntax;
use crate::terminal::{self, CmdOutput};
use crate::theme::{self, Theme, THEMES};
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    self, Color32, ColorImage, CornerRadius, FontFamily, FontId, Key, Margin, Rect, RichText,
    Stroke, TextureHandle, TextureOptions, Vec2,
};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

enum WorkerMsg {
    AuthChecked(Result<UserProfile, String>),
    ProblemsLoaded(Result<Vec<ProblemSummary>, String>),
    ProblemDetailLoaded {
        slug: String,
        result: Result<ProblemDetail, String>,
    },
    SubmissionsLoaded {
        slug: String,
        result: Result<Vec<SubmissionItem>, String>,
    },
    JudgeFinished(Result<JudgeResult, String>),
    ImageLoaded {
        url: String,
        result: Result<ColorImage, String>,
    },
    TerminalFinished {
        is_scratchpad: bool,
        output: CmdOutput,
    },
    DailyLoaded(Result<DailyChallenge, String>),
    AiSolutionLoaded {
        slug: String,
        lang_slug: String,
        result: Result<AiSolution, String>,
    },
    AiReviewLoaded {
        slug: String,
        frontend_id: String,
        title: String,
        difficulty: String,
        lang_slug: String,
        code_snapshot: String,
        judge_error_snapshot: String,
        result: Result<CodeReview, String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DiffFilter {
    All,
    Easy,
    Medium,
    Hard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StatusFilter {
    All,
    Todo,
    Solved,
    Attempted,
    Starred,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CenterTab {
    Description,
    Hints,
    AiAnswer,
    AiCheck,
    Notes,
    Log,
    Submissions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BottomTab {
    Testcase,
    Result,
    Terminal,
    Scratchpad,
}

pub struct AdiCodeApp {
    config: AppConfig,
    tx: Sender<WorkerMsg>,
    rx: Receiver<WorkerMsg>,

    // Auth & profile
    profile: Option<UserProfile>,
    show_auth_modal: bool,
    cookie_paste_buf: String,
    show_secrets: bool,
    auth_error: Option<String>,
    checking_auth: bool,

    // Daily challenge
    daily: Option<DailyChallenge>,

    // Problem bank
    problems: Vec<ProblemSummary>,
    filtered_indices: Vec<usize>,
    search_query: String,
    diff_filter: DiffFilter,
    status_filter: StatusFilter,
    hide_premium: bool,
    loading_problems: bool,
    focus_search: bool,

    // Active problem & parsed rich statement
    selected_slug: Option<String>,
    active_detail: Option<ProblemDetail>,
    parsed_blocks: Vec<DocBlock>,
    loading_detail: bool,
    detail_error: Option<String>,
    center_tab: CenterTab,
    submissions: Vec<SubmissionItem>,
    loading_submissions: bool,

    // Per-problem personal notes
    note_text: String,
    note_dirty: bool,
    note_last_edit: Option<Instant>,

    // Gemini AI solution assistant
    ai_solution: Option<AiSolution>,
    ai_loading: bool,
    ai_error: Option<String>,
    ai_in_flight_key: Option<(String, String)>,

    // Gemini AI code review ("Check My Code")
    ai_review: Option<CodeReview>,
    ai_review_loading: bool,
    ai_review_error: Option<String>,

    // Persistent practice log & export
    practice_log: Vec<LogEntry>,
    log_only_current: bool,
    log_clear_armed: bool,
    last_export_path: Option<String>,
    pending_judge_snapshot: Option<(String, String, String, String, String, String)>, // (fid, title, slug, diff, lang, code)

    // Diagram image cache
    image_textures: HashMap<String, TextureHandle>,
    image_loading: HashSet<String>,
    image_errors: HashMap<String, String>,
    zoomed_image_url: Option<String>,

    // Editor
    selected_lang_slug: String,
    code: String,
    dirty_draft: bool,
    last_edit_at: Option<Instant>,
    draft_status: String,

    // Console / Testcase / Result / Terminal / Scratchpad
    bottom_tab: BottomTab,
    testcase_input: String,
    judging: bool,
    judging_label: String,
    judge_result: Option<JudgeResult>,
    judge_error: Option<String>,

    term_input: String,
    term_history: Vec<String>,
    term_history_idx: Option<usize>,
    term_outputs: Vec<CmdOutput>,
    term_running: bool,
    scratchpad_output: Option<CmdOutput>,
    scratchpad_dirty: bool,

    // Stopwatch timer
    timer_running: bool,
    timer_elapsed: Duration,
    timer_started_at: Option<Instant>,

    // Layout & theme
    reset_layout_requested: bool,
    theme_dirty: bool,

    // Global toast/status
    status_banner: Option<(String, bool, Instant)>,
    rng_seed: u64,

    // VS Code UX state
    show_palette: bool,
    palette_query: String,
    show_shortcuts: bool,
    cursor_line: usize,
    cursor_col: usize,
    cursor_char_idx: usize,
    editor_focus_requested: bool,

    // Track last pane rects for per-segment Ctrl+Scroll zoom
    rect_bank: Rect,
    rect_problem: Rect,
    rect_editor: Rect,
    rect_console: Rect,
}

impl AdiCodeApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let config = config::load_config();
        let base_theme = theme::get_theme(&config.theme_id);
        theme::apply_theme(&cc.egui_ctx, base_theme, config.opacity);

        let (tx, rx) = channel();
        let cached_problems = cache::load_problems_cache().unwrap_or_default();
        let practice_log = log::load_log();
        let show_auth_modal = !config.has_auth();
        let selected_lang_slug = config.default_lang.clone();

        let mut app = Self {
            config,
            tx,
            rx,
            profile: None,
            show_auth_modal,
            cookie_paste_buf: String::new(),
            show_secrets: false,
            auth_error: None,
            checking_auth: false,
            daily: None,
            problems: cached_problems,
            filtered_indices: Vec::new(),
            search_query: String::new(),
            diff_filter: DiffFilter::All,
            status_filter: StatusFilter::All,
            hide_premium: false,
            loading_problems: false,
            focus_search: false,
            selected_slug: None,
            active_detail: None,
            parsed_blocks: Vec::new(),
            loading_detail: false,
            detail_error: None,
            center_tab: CenterTab::Description,
            submissions: Vec::new(),
            loading_submissions: false,
            note_text: String::new(),
            note_dirty: false,
            note_last_edit: None,
            ai_solution: None,
            ai_loading: false,
            ai_error: None,
            ai_in_flight_key: None,
            ai_review: None,
            ai_review_loading: false,
            ai_review_error: None,
            practice_log,
            log_only_current: false,
            log_clear_armed: false,
            last_export_path: None,
            pending_judge_snapshot: None,
            image_textures: HashMap::new(),
            image_loading: HashSet::new(),
            image_errors: HashMap::new(),
            zoomed_image_url: None,
            selected_lang_slug,
            code: String::new(),
            dirty_draft: false,
            last_edit_at: None,
            draft_status: String::new(),
            bottom_tab: BottomTab::Testcase,
            testcase_input: String::new(),
            judging: false,
            judging_label: String::new(),
            judge_result: None,
            judge_error: None,
            term_input: String::new(),
            term_history: Vec::new(),
            term_history_idx: None,
            term_outputs: Vec::new(),
            term_running: false,
            scratchpad_output: None,
            scratchpad_dirty: false,
            timer_running: false,
            timer_elapsed: Duration::ZERO,
            timer_started_at: None,
            reset_layout_requested: false,
            theme_dirty: false,
            status_banner: None,
            rng_seed: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(42),
            show_palette: false,
            palette_query: String::new(),
            show_shortcuts: false,
            cursor_line: 1,
            cursor_col: 1,
            cursor_char_idx: 0,
            editor_focus_requested: false,
            rect_bank: Rect::NOTHING,
            rect_problem: Rect::NOTHING,
            rect_editor: Rect::NOTHING,
            rect_console: Rect::NOTHING,
        };

        app.rebuild_filter();

        if app.config.has_auth() {
            app.trigger_verify_auth();
        }
        app.trigger_fetch_daily();
        if app.problems.is_empty() {
            app.trigger_refresh_problems();
        } else {
            app.set_banner(
                format!("Loaded {} problems from cache", app.problems.len()),
                false,
            );
        }

        if let Some(slug) = app.config.last_slug.clone() {
            app.select_problem(slug);
        } else if !app.problems.is_empty() {
            let first = app.problems[0].title_slug.clone();
            app.select_problem(first);
        }

        app
    }

    fn current_theme(&self) -> Theme {
        theme::get_theme(&self.config.theme_id).with_opacity(self.config.opacity)
    }

    fn set_banner(&mut self, msg: impl Into<String>, is_error: bool) {
        self.status_banner = Some((msg.into(), is_error, Instant::now()));
    }

    fn is_bookmarked(&self, slug: &str) -> bool {
        self.config.bookmarks.iter().any(|s| s == slug)
    }

    fn toggle_bookmark(&mut self, slug: &str) {
        if let Some(pos) = self.config.bookmarks.iter().position(|s| s == slug) {
            self.config.bookmarks.remove(pos);
        } else {
            self.config.bookmarks.push(slug.to_string());
        }
        let _ = config::save_config(&self.config);
        if self.status_filter == StatusFilter::Starred {
            self.rebuild_filter();
        }
    }

    fn rebuild_filter(&mut self) {
        let q = self.search_query.trim().to_ascii_lowercase();
        self.filtered_indices.clear();
        for (idx, p) in self.problems.iter().enumerate() {
            if self.hide_premium && p.paid_only {
                continue;
            }
            match self.diff_filter {
                DiffFilter::All => {}
                DiffFilter::Easy if p.difficulty != Difficulty::Easy => continue,
                DiffFilter::Medium if p.difficulty != Difficulty::Medium => continue,
                DiffFilter::Hard if p.difficulty != Difficulty::Hard => continue,
                _ => {}
            }
            match self.status_filter {
                StatusFilter::All => {}
                StatusFilter::Todo if p.status != ProblemStatus::Todo => continue,
                StatusFilter::Solved if p.status != ProblemStatus::Solved => continue,
                StatusFilter::Attempted if p.status != ProblemStatus::Attempted => continue,
                StatusFilter::Starred if !self.is_bookmarked(&p.title_slug) => continue,
                _ => {}
            }
            if !q.is_empty() {
                let id_match = p.frontend_id.to_ascii_lowercase().contains(&q);
                let title_match = p.title.to_ascii_lowercase().contains(&q);
                let slug_match = p.title_slug.to_ascii_lowercase().contains(&q);
                if !id_match && !title_match && !slug_match {
                    continue;
                }
            }
            self.filtered_indices.push(idx);
        }
    }

    fn trigger_verify_auth(&mut self) {
        let cfg = self.config.clone();
        let tx = self.tx.clone();
        self.checking_auth = true;
        self.auth_error = None;
        thread::spawn(move || {
            let res = api::verify_auth(&cfg);
            let _ = tx.send(WorkerMsg::AuthChecked(res));
        });
    }

    fn trigger_fetch_daily(&mut self) {
        let cfg = self.config.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = api::fetch_daily_challenge(&cfg);
            let _ = tx.send(WorkerMsg::DailyLoaded(res));
        });
    }

    fn trigger_refresh_problems(&mut self) {
        if self.loading_problems {
            return;
        }
        let cfg = self.config.clone();
        let tx = self.tx.clone();
        self.loading_problems = true;
        self.set_banner("Syncing question bank...", false);
        thread::spawn(move || {
            let res = api::fetch_all_problems(&cfg);
            let _ = tx.send(WorkerMsg::ProblemsLoaded(res));
        });
    }

    fn ensure_image_requested(&mut self, url: &str) {
        if self.image_textures.contains_key(url)
            || self.image_loading.contains(url)
            || self.image_errors.contains_key(url)
        {
            return;
        }
        let url_owned = url.to_string();
        self.image_loading.insert(url_owned.clone());
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = images::fetch_and_decode(&url_owned);
            let _ = tx.send(WorkerMsg::ImageLoaded {
                url: url_owned,
                result,
            });
        });
    }

    fn select_problem(&mut self, slug: String) {
        self.flush_draft();
        self.flush_note();

        self.selected_slug = Some(slug.clone());
        self.config.last_slug = Some(slug.clone());
        self.note_text = config::load_note(&slug);
        self.note_dirty = false;
        self.note_last_edit = None;

        self.detail_error = None;
        self.judge_result = None;
        self.judge_error = None;
        self.submissions.clear();
        self.ai_solution = None;
        self.ai_error = None;
        self.ai_loading = false;
        self.ai_in_flight_key = None;
        self.ai_review = None;
        self.ai_review_error = None;
        self.ai_review_loading = false;

        if let Some(cached) = cache::load_detail_cache(&slug) {
            self.apply_problem_detail(cached);
            self.loading_detail = false;
            return;
        }

        self.active_detail = None;
        self.parsed_blocks.clear();
        self.loading_detail = true;
        let cfg = self.config.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = api::fetch_problem_detail(&cfg, &slug);
            let _ = tx.send(WorkerMsg::ProblemDetailLoaded { slug, result: res });
        });
    }

    fn apply_problem_detail(&mut self, detail: ProblemDetail) {
        self.testcase_input = if !detail.example_testcases.trim().is_empty() {
            detail.example_testcases.clone()
        } else {
            detail.sample_test_case.clone()
        };

        let blocks = if !detail.content_html.is_empty() {
            html::parse_html_blocks(&detail.content_html)
        } else {
            vec![DocBlock::Paragraph(vec![RichSpan {
                text: detail.content_text.clone(),
                bold: false,
                italic: false,
                code: false,
            }])]
        };

        let image_urls: Vec<String> = blocks
            .iter()
            .filter_map(|b| match b {
                DocBlock::Image { url, .. } => Some(url.clone()),
                _ => None,
            })
            .collect();
        for url in image_urls {
            self.ensure_image_requested(&url);
        }
        self.parsed_blocks = blocks;

        let desired = &self.selected_lang_slug;
        let chosen_lang = detail
            .code_snippets
            .iter()
            .find(|s| s.lang_slug == *desired)
            .or_else(|| {
                detail
                    .code_snippets
                    .iter()
                    .find(|s| s.lang_slug == self.config.default_lang)
            })
            .or_else(|| detail.code_snippets.first())
            .map(|s| s.lang_slug.clone());

        if let Some(lang) = chosen_lang {
            self.selected_lang_slug = lang;
        }

        self.active_detail = Some(detail);
        self.load_editor_code();
        self.load_or_request_ai_solution(false);
    }

    fn load_or_request_ai_solution(&mut self, force: bool) {
        let Some(detail) = self.active_detail.clone() else {
            return;
        };
        let lang = self.selected_lang_slug.clone();
        let slug = detail.title_slug.clone();

        if !force {
            if let Some(cached) = ai::load_cached_solution(&slug, &lang) {
                self.ai_solution = Some(cached);
                self.ai_error = None;
            } else {
                self.ai_solution = None;
                self.ai_error = None;
            }
            self.ai_loading = false;
            self.ai_in_flight_key = None;
            return;
        } else if !ai::has_api_key(&self.config) {
            self.ai_loading = false;
            self.ai_error = Some(
                "No Gemini API key configured. Open Account / AI Settings to add one.".to_string(),
            );
            return;
        }

        let key = (slug.clone(), lang.clone());
        if self.ai_loading && self.ai_in_flight_key.as_ref() == Some(&key) {
            return;
        }

        let starter_code = detail
            .code_snippets
            .iter()
            .find(|s| s.lang_slug == lang)
            .map(|s| s.code.clone())
            .unwrap_or_else(|| self.code.clone());

        self.ai_loading = true;
        self.ai_error = None;
        self.ai_in_flight_key = Some(key);
        let cfg = self.config.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = ai::generate_solution(&cfg, &detail, &lang, &starter_code);
            let _ = tx.send(WorkerMsg::AiSolutionLoaded {
                slug,
                lang_slug: lang,
                result,
            });
        });
    }

    fn insert_ai_solution_into_editor(&mut self) {
        let Some(sol) = self.ai_solution.as_ref() else {
            return;
        };
        if sol.code.trim().is_empty() {
            return;
        }
        self.code = sol.code.clone();
        self.dirty_draft = true;
        self.last_edit_at = Some(Instant::now());
        self.draft_status = "From AI".to_string();
        self.set_banner("Inserted AI solution into editor", false);
    }

    fn trigger_ai_code_check(&mut self) {
        if self.ai_review_loading {
            return;
        }
        let Some(detail) = self.active_detail.clone() else {
            return;
        };
        self.center_tab = CenterTab::AiCheck;
        self.config.show_problem = true;

        if !ai::has_api_key(&self.config) {
            self.ai_review_error = Some(
                "No Gemini API key configured. Open Account & Gemini AI Settings to add one."
                    .to_string(),
            );
            return;
        }
        if self.code.trim().is_empty() {
            self.ai_review_error =
                Some("Write some code in the editor first before clicking Check.".to_string());
            return;
        }

        let judge_error_snapshot = self
            .judge_result
            .as_ref()
            .filter(|jr| !jr.status_msg.eq_ignore_ascii_case("Accepted"))
            .map(format_judge_error_detail)
            .unwrap_or_default();

        let code_snapshot = self.code.clone();
        let lang_slug = self.selected_lang_slug.clone();
        let slug = detail.title_slug.clone();
        let frontend_id = detail.frontend_id.clone();
        let title = detail.title.clone();
        let difficulty = detail.difficulty.label().to_string();
        let cfg = self.config.clone();
        let tx = self.tx.clone();

        self.ai_review_loading = true;
        self.ai_review_error = None;
        let judge_ctx_opt = if judge_error_snapshot.is_empty() {
            None
        } else {
            Some(judge_error_snapshot.clone())
        };

        thread::spawn(move || {
            let result = ai::review_code(
                &cfg,
                &detail,
                &lang_slug,
                &code_snapshot,
                judge_ctx_opt.as_deref(),
            );
            let _ = tx.send(WorkerMsg::AiReviewLoaded {
                slug,
                frontend_id,
                title,
                difficulty,
                lang_slug,
                code_snapshot,
                judge_error_snapshot,
                result,
            });
        });
    }

    fn export_practice_log(&mut self, format: ExportFormat) {
        let filtered: Vec<LogEntry> = if self.log_only_current {
            if let Some(slug) = self.selected_slug.as_deref() {
                self.practice_log
                    .iter()
                    .filter(|e| e.slug == slug)
                    .cloned()
                    .collect()
            } else {
                Vec::new()
            }
        } else {
            self.practice_log.clone()
        };

        let scope = if self.log_only_current {
            self.selected_slug.as_deref().unwrap_or("current")
        } else {
            "all"
        };

        match log::export_entries(&filtered, format, scope) {
            Ok(path) => {
                let p_str = path.display().to_string();
                self.last_export_path = Some(p_str.clone());
                self.set_banner(format!("Exported log → {p_str}"), false);
            }
            Err(err) => self.set_banner(err, true),
        }
    }

    fn load_editor_code(&mut self) {
        let Some(detail) = &self.active_detail else {
            return;
        };
        if let Some(draft) = config::load_draft(&detail.title_slug, &self.selected_lang_slug) {
            self.code = draft;
            self.draft_status = "Draft".to_string();
        } else if let Some(snippet) = detail
            .code_snippets
            .iter()
            .find(|s| s.lang_slug == self.selected_lang_slug)
        {
            self.code = snippet.code.clone();
            self.draft_status = "Starter".to_string();
        } else {
            self.code.clear();
            self.draft_status.clear();
        }
        self.dirty_draft = false;
        self.last_edit_at = None;
    }

    fn reset_starter_code(&mut self) {
        if let Some(detail) = &self.active_detail {
            if let Some(snippet) = detail
                .code_snippets
                .iter()
                .find(|s| s.lang_slug == self.selected_lang_slug)
            {
                self.code = snippet.code.clone();
                self.dirty_draft = true;
                self.last_edit_at = Some(Instant::now());
                self.draft_status = "Reset".to_string();
            }
        }
    }

    fn flush_draft(&mut self) {
        if !self.dirty_draft {
            return;
        }
        if let Some(detail) = &self.active_detail {
            if config::save_draft(&detail.title_slug, &self.selected_lang_slug, &self.code).is_ok()
            {
                self.dirty_draft = false;
                self.last_edit_at = None;
                self.draft_status = "Saved".to_string();
            }
        }
    }

    fn flush_note(&mut self) {
        if !self.note_dirty {
            return;
        }
        if let Some(slug) = &self.selected_slug {
            if config::save_note(slug, &self.note_text).is_ok() {
                self.note_dirty = false;
                self.note_last_edit = None;
            }
        }
    }

    fn trigger_run(&mut self) {
        if self.judging {
            return;
        }
        let Some((slug, qid, fid, title, diff)) = self.active_detail.as_ref().map(|d| {
            (
                d.title_slug.clone(),
                d.question_id.clone(),
                d.frontend_id.clone(),
                d.title.clone(),
                d.difficulty.label().to_string(),
            )
        }) else {
            return;
        };
        if !self.config.has_auth() {
            self.show_auth_modal = true;
            return;
        }
        self.flush_draft();

        let cfg = self.config.clone();
        let lang = self.selected_lang_slug.clone();
        let code = self.code.clone();
        let data_input = self.testcase_input.clone();
        let tx = self.tx.clone();
        self.pending_judge_snapshot = Some((fid, title, slug.clone(), diff, lang.clone(), code.clone()));

        self.judging = true;
        self.judging_label = "Running testcases...".to_string();
        self.judge_result = None;
        self.judge_error = None;
        self.bottom_tab = BottomTab::Result;
        self.config.show_bottom = true;

        thread::spawn(move || {
            let res = api::run_code(&cfg, &slug, &qid, &lang, &code, &data_input);
            let _ = tx.send(WorkerMsg::JudgeFinished(res));
        });
    }

    fn trigger_submit(&mut self) {
        if self.judging {
            return;
        }
        let Some((slug, qid, fid, title, diff)) = self.active_detail.as_ref().map(|d| {
            (
                d.title_slug.clone(),
                d.question_id.clone(),
                d.frontend_id.clone(),
                d.title.clone(),
                d.difficulty.label().to_string(),
            )
        }) else {
            return;
        };
        if !self.config.has_auth() {
            self.show_auth_modal = true;
            return;
        }
        self.flush_draft();

        let cfg = self.config.clone();
        let lang = self.selected_lang_slug.clone();
        let code = self.code.clone();
        let tx = self.tx.clone();
        self.pending_judge_snapshot = Some((fid, title, slug.clone(), diff, lang.clone(), code.clone()));

        self.judging = true;
        self.judging_label = "Submitting solution...".to_string();
        self.judge_result = None;
        self.judge_error = None;
        self.bottom_tab = BottomTab::Result;
        self.config.show_bottom = true;

        thread::spawn(move || {
            let res = api::submit_code(&cfg, &slug, &qid, &lang, &code);
            let _ = tx.send(WorkerMsg::JudgeFinished(res));
        });
    }

    fn trigger_local_python(&mut self, code: String, is_scratchpad: bool, label: String) {
        if self.term_running {
            return;
        }
        self.term_running = true;
        self.config.show_bottom = true;
        self.bottom_tab = if is_scratchpad {
            BottomTab::Scratchpad
        } else {
            BottomTab::Terminal
        };
        let tx = self.tx.clone();
        thread::spawn(move || {
            let output = terminal::run_python_code(&code, &label);
            let _ = tx.send(WorkerMsg::TerminalFinished {
                is_scratchpad,
                output,
            });
        });
    }

    fn trigger_shell_command(&mut self, cmd: String) {
        let trimmed = cmd.trim().to_string();
        if trimmed.is_empty() || self.term_running {
            return;
        }
        if trimmed == "clear" {
            self.term_outputs.clear();
            self.term_input.clear();
            return;
        }
        self.term_history.push(trimmed.clone());
        self.term_history_idx = None;
        self.term_input.clear();
        self.term_running = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let output = terminal::run_shell_command(&trimmed);
            let _ = tx.send(WorkerMsg::TerminalFinished {
                is_scratchpad: false,
                output,
            });
        });
    }

    fn trigger_fetch_submissions(&mut self) {
        let Some(detail) = &self.active_detail else {
            return;
        };
        if !self.config.has_auth() {
            return;
        }
        let cfg = self.config.clone();
        let slug = detail.title_slug.clone();
        let tx = self.tx.clone();
        self.loading_submissions = true;
        thread::spawn(move || {
            let res = api::fetch_submissions(&cfg, &slug);
            let _ = tx.send(WorkerMsg::SubmissionsLoaded { slug, result: res });
        });
    }

    fn pick_random(&mut self) {
        if self.filtered_indices.is_empty() {
            return;
        }
        let mut x = self.rng_seed;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_seed = x;
        let idx = self.filtered_indices[(x as usize) % self.filtered_indices.len()];
        let slug = self.problems[idx].title_slug.clone();
        self.select_problem(slug);
    }

    fn current_timer_duration(&self) -> Duration {
        if self.timer_running {
            if let Some(started) = self.timer_started_at {
                return self.timer_elapsed + started.elapsed();
            }
        }
        self.timer_elapsed
    }

    fn poll_messages(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                WorkerMsg::AuthChecked(res) => {
                    self.checking_auth = false;
                    match res {
                        Ok(profile) if profile.is_signed_in => {
                            let name = profile.username.clone();
                            self.profile = Some(profile);
                            self.auth_error = None;
                            self.show_auth_modal = false;
                            self.set_banner(format!("Connected as {name}"), false);
                            self.trigger_refresh_problems();
                        }
                        Ok(_) => {
                            self.profile = None;
                            self.auth_error = Some(
                                "Cookie not signed in. Make sure LEETCODE_SESSION & csrftoken are fresh.".to_string(),
                            );
                        }
                        Err(err) => {
                            self.profile = None;
                            self.auth_error = Some(err);
                        }
                    }
                }
                WorkerMsg::ProblemsLoaded(res) => {
                    self.loading_problems = false;
                    match res {
                        Ok(list) => {
                            let count = list.len();
                            let _ = cache::save_problems_cache(&list);
                            self.problems = list;
                            self.rebuild_filter();
                            self.set_banner(format!("Synced {count} problems"), false);
                            if self.selected_slug.is_none() && !self.problems.is_empty() {
                                let first = self.problems[0].title_slug.clone();
                                self.select_problem(first);
                            }
                        }
                        Err(err) => self.set_banner(err, true),
                    }
                }
                WorkerMsg::ProblemDetailLoaded { slug, result } => {
                    if self.selected_slug.as_deref() != Some(&slug) {
                        continue;
                    }
                    self.loading_detail = false;
                    match result {
                        Ok(detail) => {
                            let _ = cache::save_detail_cache(&detail);
                            self.apply_problem_detail(detail);
                            self.detail_error = None;
                        }
                        Err(err) => self.detail_error = Some(err),
                    }
                }
                WorkerMsg::SubmissionsLoaded { slug, result } => {
                    if self.selected_slug.as_deref() != Some(&slug) {
                        continue;
                    }
                    self.loading_submissions = false;
                    if let Ok(items) = result {
                        self.submissions = items;
                    }
                }
                WorkerMsg::JudgeFinished(res) => {
                    self.judging = false;
                    let snapshot = self.pending_judge_snapshot.take();
                    match res {
                        Ok(jr) => {
                            let accepted = jr.status_msg.eq_ignore_ascii_case("Accepted");
                            if let Some((fid, title, slug, diff, lang, code)) = snapshot {
                                log::append_entry(
                                    &mut self.practice_log,
                                    LogEntry {
                                        id: log::now_id(),
                                        timestamp: log::now_timestamp(),
                                        event_type: if jr.is_submit {
                                            "submit".to_string()
                                        } else {
                                            "run".to_string()
                                        },
                                        question_id: fid,
                                        title,
                                        slug,
                                        difficulty: diff,
                                        lang,
                                        code,
                                        status: jr.status_msg.clone(),
                                        error_detail: if accepted {
                                            String::new()
                                        } else {
                                            format_judge_error_detail(&jr)
                                        },
                                        ai_explanation: String::new(),
                                        topic_understanding: String::new(),
                                        suggested_fix: String::new(),
                                        runtime: jr.status_runtime.clone().unwrap_or_default(),
                                        memory: jr.status_memory.clone().unwrap_or_default(),
                                    },
                                );
                            }
                            if jr.is_submit {
                                if let Some(slug) = &self.selected_slug {
                                    if let Some(p) =
                                        self.problems.iter_mut().find(|p| p.title_slug == *slug)
                                    {
                                        if accepted {
                                            p.status = ProblemStatus::Solved;
                                        } else if p.status == ProblemStatus::Todo {
                                            p.status = ProblemStatus::Attempted;
                                        }
                                        let _ = cache::save_problems_cache(&self.problems);
                                    }
                                }
                                if self.center_tab == CenterTab::Submissions {
                                    self.trigger_fetch_submissions();
                                }
                            }
                            self.judge_result = Some(jr);
                            self.judge_error = None;
                        }
                        Err(err) => self.judge_error = Some(err),
                    }
                }
                WorkerMsg::ImageLoaded { url, result } => {
                    self.image_loading.remove(&url);
                    match result {
                        Ok(color_img) => {
                            let handle = ctx.load_texture(
                                format!("diagram_{url}"),
                                color_img,
                                TextureOptions::LINEAR,
                            );
                            self.image_textures.insert(url, handle);
                        }
                        Err(err) => {
                            self.image_errors.insert(url, err);
                        }
                    }
                }
                WorkerMsg::TerminalFinished {
                    is_scratchpad,
                    output,
                } => {
                    self.term_running = false;
                    if is_scratchpad {
                        self.scratchpad_output = Some(output);
                    } else {
                        self.term_outputs.push(output);
                        if self.term_outputs.len() > 60 {
                            self.term_outputs.remove(0);
                        }
                    }
                }
                WorkerMsg::DailyLoaded(res) => {
                    if let Ok(d) = res {
                        self.daily = Some(d);
                    }
                }
                WorkerMsg::AiSolutionLoaded {
                    slug,
                    lang_slug,
                    result,
                } => {
                    if self.ai_in_flight_key.as_ref() == Some(&(slug.clone(), lang_slug.clone())) {
                        self.ai_in_flight_key = None;
                        self.ai_loading = false;
                    }
                    if self.selected_slug.as_deref() == Some(slug.as_str())
                        && self.selected_lang_slug == lang_slug
                    {
                        self.ai_loading = false;
                        match result {
                            Ok(sol) => {
                                self.ai_solution = Some(sol);
                                self.ai_error = None;
                            }
                            Err(err) => {
                                self.ai_error = Some(err);
                            }
                        }
                    }
                }
                WorkerMsg::AiReviewLoaded {
                    slug,
                    frontend_id,
                    title,
                    difficulty,
                    lang_slug,
                    code_snapshot,
                    judge_error_snapshot,
                    result,
                } => {
                    self.ai_review_loading = false;
                    match result {
                        Ok(rev) => {
                            let mut err_parts = Vec::new();
                            if !judge_error_snapshot.trim().is_empty() {
                                err_parts.push(judge_error_snapshot.trim().to_string());
                            }
                            if !rev.mistakes.is_empty() {
                                err_parts.push(
                                    rev.mistakes
                                        .iter()
                                        .map(|m| format!("- {m}"))
                                        .collect::<Vec<_>>()
                                        .join("\n"),
                                );
                            }
                            log::append_entry(
                                &mut self.practice_log,
                                LogEntry {
                                    id: log::now_id(),
                                    timestamp: log::now_timestamp(),
                                    event_type: "ai_check".to_string(),
                                    question_id: frontend_id,
                                    title,
                                    slug: slug.clone(),
                                    difficulty,
                                    lang: lang_slug,
                                    code: code_snapshot,
                                    status: rev.verdict.clone(),
                                    error_detail: err_parts.join("\n\n"),
                                    ai_explanation: rev.explanation.clone(),
                                    topic_understanding: rev.topic_understanding.clone(),
                                    suggested_fix: rev.suggested_fix.clone(),
                                    runtime: rev.time_complexity.clone(),
                                    memory: rev.space_complexity.clone(),
                                },
                            );
                            if self.selected_slug.as_deref() == Some(slug.as_str()) {
                                self.ai_review = Some(rev);
                                self.ai_review_error = None;
                            }
                        }
                        Err(err) => {
                            if self.selected_slug.as_deref() == Some(slug.as_str()) {
                                self.ai_review_error = Some(err);
                            }
                        }
                    }
                }
            }
        }
    }

    /// Independent per-segment Ctrl + Scroll zoom!
    /// Only zooms the exact panel under the mouse cursor.
    fn handle_per_pane_zoom(&mut self, ctx: &egui::Context) {
        let ctrl = ctx.input(|i| i.modifiers.ctrl || i.modifiers.command);
        if !ctrl {
            return;
        }
        let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
            return;
        };

        // Ctrl+0 resets the hovered pane zoom
        let reset_zero = ctx.input(|i| i.key_pressed(Key::Num0));

        let scroll_y = ctx.input(|i| {
            let s = i.smooth_scroll_delta.y;
            if s.abs() > 0.01 {
                s
            } else {
                i.raw_scroll_delta.y
            }
        });

        if !reset_zero && scroll_y.abs() < 0.05 {
            return;
        }

        let step = if scroll_y > 0.0 { 1.0 } else { -1.0 };

        let mut zoomed = false;
        if self.config.show_bank && self.rect_bank.contains(pos) {
            if reset_zero {
                self.config.bank_font_size = 12.5;
            } else {
                self.config.bank_font_size = (self.config.bank_font_size + step).clamp(9.0, 22.0);
            }
            zoomed = true;
        } else if self.config.show_problem && self.rect_problem.contains(pos) {
            if reset_zero {
                self.config.statement_font_size = 14.0;
            } else {
                self.config.statement_font_size =
                    (self.config.statement_font_size + step).clamp(9.0, 28.0);
            }
            zoomed = true;
        } else if self.config.show_bottom && self.rect_console.contains(pos) {
            if matches!(self.bottom_tab, BottomTab::Terminal | BottomTab::Scratchpad) {
                if reset_zero {
                    self.config.terminal_font_size = 13.0;
                } else {
                    self.config.terminal_font_size =
                        (self.config.terminal_font_size + step).clamp(9.0, 26.0);
                }
            } else if reset_zero {
                self.config.console_font_size = 13.0;
            } else {
                self.config.console_font_size =
                    (self.config.console_font_size + step).clamp(9.0, 26.0);
            }
            zoomed = true;
        } else if self.rect_editor.contains(pos) {
            if reset_zero {
                self.config.font_size = 14.0;
            } else {
                self.config.font_size = (self.config.font_size + step).clamp(9.0, 32.0);
            }
            zoomed = true;
        }

        if zoomed {
            // Eat scroll delta so the pane zooms without simultaneously scrolling
            ctx.input_mut(|i| {
                i.smooth_scroll_delta.y = 0.0;
                i.raw_scroll_delta.y = 0.0;
            });
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let ctrl = ctx.input(|i| i.modifiers.ctrl || i.modifiers.command);
        let shift = ctx.input(|i| i.modifiers.shift);

        if ctrl && shift && ctx.input(|i| i.key_pressed(Key::P)) {
            self.show_palette = !self.show_palette;
            self.palette_query.clear();
        }
        if ctx.input(|i| i.key_pressed(Key::F5)) {
            let code = self.code.clone();
            self.trigger_local_python(code, false, "python3 <editor>".to_string());
        }
        if ctrl && ctx.input(|i| i.key_pressed(Key::Enter)) {
            if shift {
                self.trigger_submit();
            } else {
                self.trigger_run();
            }
        }
        if ctrl && ctx.input(|i| i.key_pressed(Key::K)) && !shift {
            self.config.show_bank = true;
            self.focus_search = true;
        }
        if ctrl && ctx.input(|i| i.key_pressed(Key::B)) {
            self.config.show_bank = !self.config.show_bank;
        }
        if ctrl && ctx.input(|i| i.key_pressed(Key::Backtick)) {
            self.config.show_bottom = true;
            self.bottom_tab = BottomTab::Terminal;
        }
        if ctrl && ctx.input(|i| i.key_pressed(Key::S)) {
            self.flush_draft();
            self.flush_note();
            let _ = config::save_config(&self.config);
            self.set_banner("Saved", false);
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.show_palette {
                self.show_palette = false;
            } else if self.show_shortcuts {
                self.show_shortcuts = false;
            } else if self.zoomed_image_url.is_some() {
                self.zoomed_image_url = None;
            }
        }
    }

    fn render_top_bar(&mut self, ctx: &egui::Context, t: &Theme) {
        egui::TopBottomPanel::top("top_bar")
            .exact_height(46.0)
            .frame(
                egui::Frame::new()
                    .fill(t.bg_panel)
                    .inner_margin(Margin::symmetric(14, 8))
                    .stroke(Stroke::new(1.0_f32, t.border)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(
                        RichText::new("◈ ADI Code")
                            .size(16.0)
                            .strong()
                            .color(t.accent),
                    );
                    ui.separator();

                    // Pane toggles
                    if ui
                        .selectable_label(self.config.show_bank, RichText::new("Bank").size(12.0))
                        .on_hover_text("Toggle Question Bank (Ctrl+B)")
                        .clicked()
                    {
                        self.config.show_bank = !self.config.show_bank;
                    }
                    if ui
                        .selectable_label(
                            self.config.show_problem,
                            RichText::new("Problem").size(12.0),
                        )
                        .on_hover_text("Toggle Problem Statement")
                        .clicked()
                    {
                        self.config.show_problem = !self.config.show_problem;
                    }
                    if ui
                        .selectable_label(
                            self.config.show_bottom,
                            RichText::new("Console").size(12.0),
                        )
                        .on_hover_text("Toggle Console / Terminal (Ctrl+`)")
                        .clicked()
                    {
                        self.config.show_bottom = !self.config.show_bottom;
                    }
                    if ui
                        .small_button("Terminal")
                        .on_hover_text("Open integrated Python terminal tab")
                        .clicked()
                    {
                        self.config.show_bottom = true;
                        self.bottom_tab = BottomTab::Terminal;
                    }
                    if let Some(daily) = self.daily.clone() {
                        if ui
                            .small_button(RichText::new("📅 Daily").color(t.amber))
                            .on_hover_text(format!(
                                "Daily ({}) — #{}. {} [{}]",
                                daily.date,
                                daily.frontend_id,
                                daily.title,
                                daily.difficulty.label()
                            ))
                            .clicked()
                        {
                            self.select_problem(daily.title_slug);
                        }
                    }
                    if ui
                        .small_button("Reset Layout")
                        .on_hover_text("Restore default panel sizes & zoom")
                        .clicked()
                    {
                        self.config.show_bank = true;
                        self.config.show_problem = true;
                        self.config.show_bottom = true;
                        self.config.bank_width = 290.0;
                        self.config.problem_width = 460.0;
                        self.config.bottom_height = 250.0;
                        self.config.bank_font_size = 12.5;
                        self.config.statement_font_size = 14.0;
                        self.config.font_size = 14.0;
                        self.config.console_font_size = 13.0;
                        self.config.terminal_font_size = 13.0;
                        self.reset_layout_requested = true;
                    }

                    ui.separator();

                    // Theme & transparency menu button
                    ui.menu_button(
                        RichText::new("🎨 Theme").size(12.0).color(t.accent_secondary),
                        |ui| {
                            ui.set_min_width(210.0);
                            ui.label(
                                RichText::new("Color Theme")
                                    .strong()
                                    .size(12.0)
                                    .color(t.text_muted),
                            );
                            ui.add_space(4.0);
                            for th in THEMES {
                                let selected = self.config.theme_id == th.id;
                                ui.horizontal(|ui| {
                                    let (swatch_rect, _) = ui.allocate_exact_size(
                                        Vec2::new(14.0, 14.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().rect_filled(
                                        swatch_rect,
                                        CornerRadius::same(4),
                                        th.bg_panel,
                                    );
                                    ui.painter().circle_filled(
                                        swatch_rect.center(),
                                        3.5,
                                        th.accent,
                                    );
                                    if ui.selectable_label(selected, th.name).clicked() {
                                        self.config.theme_id = th.id.to_string();
                                        self.theme_dirty = true;
                                    }
                                });
                            }
                            ui.separator();
                            ui.label(
                                RichText::new(format!(
                                    "Transparency: {:.0}%",
                                    self.config.opacity * 100.0
                                ))
                                .size(12.0)
                                .color(t.text_muted),
                            );
                            if ui
                                .add(
                                    egui::Slider::new(&mut self.config.opacity, 0.65..=1.0)
                                        .show_value(false),
                                )
                                .changed()
                            {
                                self.theme_dirty = true;
                            }
                        },
                    );

                    ui.separator();

                    // Interview stopwatch timer
                    let secs = self.current_timer_duration().as_secs();
                    let mins = secs / 60;
                    let rem = secs % 60;
                    let t_icon = if self.timer_running { "⏸" } else { "▶" };
                    if ui
                        .small_button(format!("{t_icon} {mins:02}:{rem:02}"))
                        .on_hover_text("Click to start/pause coding timer")
                        .clicked()
                    {
                        if self.timer_running {
                            if let Some(st) = self.timer_started_at.take() {
                                self.timer_elapsed += st.elapsed();
                            }
                            self.timer_running = false;
                        } else {
                            self.timer_started_at = Some(Instant::now());
                            self.timer_running = true;
                        }
                    }
                    if (self.timer_elapsed > Duration::ZERO || self.timer_running)
                        && ui
                            .small_button("↺")
                            .on_hover_text("Reset timer")
                            .clicked()
                    {
                        self.timer_running = false;
                        self.timer_elapsed = Duration::ZERO;
                        self.timer_started_at = None;
                    }

                    if self.loading_problems
                        || self.judging
                        || self.checking_auth
                        || self.term_running
                        || self.ai_loading
                        || self.ai_review_loading
                        || !self.image_loading.is_empty()
                    {
                        ui.spinner();
                    }

                    if let Some((msg, is_err, ts)) = &self.status_banner {
                        if ts.elapsed() < Duration::from_secs(5) || *is_err {
                            let color = if *is_err { t.red } else { t.text_muted };
                            ui.label(RichText::new(msg).size(11.5).color(color));
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let auth_label = if self.profile.is_some() {
                            "Account"
                        } else {
                            "Connect"
                        };
                        let auth_btn = egui::Button::new(
                            RichText::new(auth_label).color(Color32::WHITE).size(12.0),
                        )
                        .fill(if self.profile.is_some() {
                            t.bg_elevated
                        } else {
                            t.accent
                        });
                        if ui.add(auth_btn).clicked() {
                            self.show_auth_modal = true;
                        }

                        if ui
                            .button(RichText::new("↻ Sync").size(12.0))
                            .on_hover_text("Refresh question bank from LeetCode")
                            .clicked()
                        {
                            self.trigger_refresh_problems();
                        }

                        if let Some(p) = &self.profile {
                            ui.separator();
                            if let (Some(tot), Some(e), Some(m), Some(h)) = (
                                p.solved_total,
                                p.solved_easy,
                                p.solved_medium,
                                p.solved_hard,
                            ) {
                                stat_pill(ui, &format!("H:{h}"), t.red, 11.0);
                                stat_pill(ui, &format!("M:{m}"), t.amber, 11.0);
                                stat_pill(ui, &format!("E:{e}"), t.green, 11.0);
                                ui.label(
                                    RichText::new(format!("{} • {tot}", p.username))
                                        .size(12.0)
                                        .strong()
                                        .color(t.text_primary),
                                );
                            } else {
                                ui.label(
                                    RichText::new(&p.username)
                                        .size(12.0)
                                        .strong()
                                        .color(t.green),
                                );
                            }
                        }
                    });
                });
            });
    }

    fn render_question_bank(&mut self, ctx: &egui::Context, t: &Theme) {
        if !self.config.show_bank {
            self.rect_bank = Rect::NOTHING;
            return;
        }

        let mut panel = egui::SidePanel::left("question_bank")
            .resizable(true)
            .default_width(self.config.bank_width)
            .min_width(190.0)
            .max_width(640.0)
            .frame(
                egui::Frame::new()
                    .fill(t.bg_panel)
                    .inner_margin(Margin::symmetric(10, 10))
                    .stroke(Stroke::new(1.0_f32, t.border)),
            );

        if self.reset_layout_requested {
            panel = panel.exact_width(self.config.bank_width);
        }

        let resp = panel.show(ctx, |ui| {
            let bank_fs = self.config.bank_font_size;

            ui.horizontal(|ui| {
                let search_resp = ui.add_sized(
                    [ui.available_width() - 56.0, 26.0],
                    egui::TextEdit::singleline(&mut self.search_query)
                        .hint_text("Search #id or title... (Ctrl+K)"),
                );
                if self.focus_search {
                    search_resp.request_focus();
                    self.focus_search = false;
                }
                if search_resp.changed() {
                    self.rebuild_filter();
                }
                if ui
                    .button("Rand")
                    .on_hover_text("Pick a random filtered question")
                    .clicked()
                {
                    self.pick_random();
                }
            });

            ui.add_space(6.0);

            ui.horizontal(|ui| {
                let mut changed = false;
                for (df, label, color) in [
                    (DiffFilter::All, "All", t.text_primary),
                    (DiffFilter::Easy, "Easy", t.green),
                    (DiffFilter::Medium, "Med", t.amber),
                    (DiffFilter::Hard, "Hard", t.red),
                ] {
                    let selected = self.diff_filter == df;
                    if ui
                        .selectable_label(
                            selected,
                            RichText::new(label).size(11.5).color(if selected {
                                color
                            } else {
                                t.text_muted
                            }),
                        )
                        .clicked()
                    {
                        self.diff_filter = df;
                        changed = true;
                    }
                }
                if changed {
                    self.rebuild_filter();
                }
            });

            ui.horizontal(|ui| {
                let mut changed = false;
                egui::ComboBox::from_id_salt("status_filter")
                    .width(96.0)
                    .selected_text(match self.status_filter {
                        StatusFilter::All => "All",
                        StatusFilter::Todo => "Todo",
                        StatusFilter::Solved => "Solved",
                        StatusFilter::Attempted => "Attempted",
                        StatusFilter::Starred => "★ Starred",
                    })
                    .show_ui(ui, |ui| {
                        changed |= ui
                            .selectable_value(&mut self.status_filter, StatusFilter::All, "All")
                            .clicked();
                        changed |= ui
                            .selectable_value(&mut self.status_filter, StatusFilter::Todo, "Todo")
                            .clicked();
                        changed |= ui
                            .selectable_value(
                                &mut self.status_filter,
                                StatusFilter::Solved,
                                "Solved",
                            )
                            .clicked();
                        changed |= ui
                            .selectable_value(
                                &mut self.status_filter,
                                StatusFilter::Attempted,
                                "Attempted",
                            )
                            .clicked();
                        changed |= ui
                            .selectable_value(
                                &mut self.status_filter,
                                StatusFilter::Starred,
                                "★ Starred",
                            )
                            .clicked();
                    });
                changed |= ui.checkbox(&mut self.hide_premium, "Free").changed();
                if changed {
                    self.rebuild_filter();
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{}  ({:.0}px)", self.filtered_indices.len(), bank_fs))
                            .size(11.0)
                            .color(t.text_muted),
                    )
                    .on_hover_text("Ctrl+Scroll here to zoom Question Bank only");
                });
            });

            ui.add_space(4.0);
            ui.separator();

            // Progress footer height reserve
            let list_height = (ui.available_height() - 28.0).max(60.0);
            let total_rows = self.filtered_indices.len();
            let row_height = (bank_fs * 2.25).max(24.0);
            let mut clicked_slug: Option<String> = None;

            ui.allocate_ui(Vec2::new(ui.available_width(), list_height), |ui| {
                if total_rows == 0 {
                    ui.add_space(20.0);
                    ui.vertical_centered(|ui| {
                        if self.loading_problems {
                            ui.spinner();
                            ui.label(RichText::new("Loading question bank...").color(t.text_muted));
                        } else {
                            ui.label(RichText::new("No matching questions").color(t.text_muted));
                        }
                    });
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("bank_scroll")
                        .auto_shrink([false, false])
                        .show_rows(ui, row_height, total_rows, |ui, row_range| {
                            for i in row_range {
                                let p = &self.problems[self.filtered_indices[i]];
                                let is_selected =
                                    self.selected_slug.as_deref() == Some(&p.title_slug);
                                let starred = self.is_bookmarked(&p.title_slug);

                                let row_bg_slot = ui.painter().add(egui::Shape::Noop);
                                let bg = if is_selected {
                                    Color32::from_rgba_unmultiplied(
                                        t.accent.r(),
                                        t.accent.g(),
                                        t.accent.b(),
                                        if t.is_dark { 42 } else { 32 },
                                    )
                                } else if i % 2 == 1 {
                                    Color32::from_rgba_unmultiplied(
                                        t.bg_elevated.r(),
                                        t.bg_elevated.g(),
                                        t.bg_elevated.b(),
                                        if t.is_dark { 65 } else { 90 },
                                    )
                                } else {
                                    Color32::TRANSPARENT
                                };

                                let frame = egui::Frame::new()
                                    .fill(bg)
                                    .inner_margin(Margin::symmetric(8, 3))
                                    .corner_radius(6.0);

                                let row_resp = frame
                                    .show(ui, |ui| {
                                        ui.set_min_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            let (status_glyph, status_color) = match p.status {
                                                ProblemStatus::Solved => ("●", t.green),
                                                ProblemStatus::Attempted => ("◐", t.amber),
                                                ProblemStatus::Todo => ("○", t.border),
                                            };
                                            ui.label(
                                                RichText::new(status_glyph)
                                                    .size(bank_fs - 1.5)
                                                    .color(status_color),
                                            );

                                            if starred {
                                                ui.label(
                                                    RichText::new("★")
                                                        .size(bank_fs - 1.0)
                                                        .color(t.amber),
                                                );
                                            }

                                            let lock = if p.paid_only { "🔒 " } else { "" };
                                            let label =
                                                format!("{lock}{}. {}", p.frontend_id, p.title);
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(label).size(bank_fs).color(
                                                        if is_selected {
                                                            t.text_primary
                                                        } else {
                                                            t.text_primary
                                                        },
                                                    ),
                                                )
                                                .truncate()
                                                .selectable(false),
                                            );

                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    let (d_label, d_col) = match p.difficulty {
                                                        Difficulty::Easy => ("E", t.green),
                                                        Difficulty::Medium => ("M", t.amber),
                                                        Difficulty::Hard => ("H", t.red),
                                                    };
                                                    stat_pill(
                                                        ui,
                                                        d_label,
                                                        d_col,
                                                        (bank_fs - 2.0).max(9.0),
                                                    );
                                                },
                                            );
                                        });
                                    })
                                    .response;

                                let click_resp = ui.interact(
                                    row_resp.rect,
                                    ui.id().with(("prob_row", &p.title_slug)),
                                    egui::Sense::click(),
                                );
                                if is_selected {
                                    let r = row_resp.rect;
                                    ui.painter().set(
                                        row_bg_slot,
                                        egui::Shape::rect_filled(
                                            Rect::from_min_size(
                                                egui::pos2(r.left() + 1.0, r.top() + 3.0),
                                                Vec2::new(3.0, (r.height() - 6.0).max(8.0)),
                                            ),
                                            2.0,
                                            t.accent,
                                        ),
                                    );
                                } else if click_resp.hovered() {
                                    ui.painter().set(
                                        row_bg_slot,
                                        egui::Shape::rect_filled(
                                            row_resp.rect,
                                            CornerRadius::same(6),
                                            Color32::from_rgba_unmultiplied(
                                                t.accent.r(),
                                                t.accent.g(),
                                                t.accent.b(),
                                                if t.is_dark { 22 } else { 18 },
                                            ),
                                        ),
                                    );
                                }
                                if click_resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if click_resp.clicked() {
                                    clicked_slug = Some(p.title_slug.clone());
                                }
                            }
                        });
                }
            });

            if let Some(slug) = clicked_slug {
                self.select_problem(slug);
            }

            // Multi-segment difficulty breakdown bar + solved progress footer
            let (mut easy_ok, mut med_ok, mut hard_ok) = (0usize, 0usize, 0usize);
            for p in &self.problems {
                if p.status == ProblemStatus::Solved {
                    match p.difficulty {
                        Difficulty::Easy => easy_ok += 1,
                        Difficulty::Medium => med_ok += 1,
                        Difficulty::Hard => hard_ok += 1,
                    }
                }
            }
            let solved_count = easy_ok + med_ok + hard_ok;
            let total_count = self.problems.len().max(1);
            ui.add_space(5.0);
            let (bar_rect, _) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), 6.0),
                egui::Sense::hover(),
            );
            ui.painter()
                .rect_filled(bar_rect, CornerRadius::same(3), t.bg_elevated);
            let mut x_cur = bar_rect.left();
            for (cnt, col) in [(easy_ok, t.green), (med_ok, t.amber), (hard_ok, t.red)] {
                if cnt == 0 {
                    continue;
                }
                let seg_w = (cnt as f32 / total_count as f32) * bar_rect.width();
                ui.painter().rect_filled(
                    Rect::from_min_size(egui::pos2(x_cur, bar_rect.top()), Vec2::new(seg_w.max(2.0), bar_rect.height())),
                    CornerRadius::same(3),
                    col,
                );
                x_cur += seg_w;
            }
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{solved_count} / {} solved", self.problems.len()))
                        .size(10.5)
                        .strong()
                        .color(t.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(format!("H:{hard_ok}")).size(10.0).color(t.red));
                    ui.label(RichText::new(format!("M:{med_ok}")).size(10.0).color(t.amber));
                    ui.label(RichText::new(format!("E:{easy_ok}")).size(10.0).color(t.green));
                });
            });
        });

        self.rect_bank = resp.response.rect;
        self.config.bank_width = resp.response.rect.width();
    }

    fn render_problem_pane(&mut self, ctx: &egui::Context, t: &Theme) {
        if !self.config.show_problem {
            self.rect_problem = Rect::NOTHING;
            return;
        }

        let mut panel = egui::SidePanel::left("problem_pane")
            .resizable(true)
            .default_width(self.config.problem_width)
            .min_width(240.0)
            .max_width(960.0)
            .frame(
                egui::Frame::new()
                    .fill(t.bg_editor)
                    .inner_margin(Margin::symmetric(16, 12))
                    .stroke(Stroke::new(1.0_f32, t.border)),
            );

        if self.reset_layout_requested {
            panel = panel.exact_width(self.config.problem_width);
        }

        let resp = panel.show(ctx, |ui| {
            if self.loading_detail {
                ui.centered_and_justified(|ui| {
                    ui.vertical_centered(|ui| {
                        ui.spinner();
                        ui.add_space(6.0);
                        ui.label(RichText::new("Loading problem...").color(t.text_muted));
                    });
                });
                return;
            }

            if let Some(err) = &self.detail_error {
                ui.colored_label(t.red, err);
                return;
            }

            let Some(detail_meta) = self.active_detail.as_ref().map(|d| {
                (
                    d.frontend_id.clone(),
                    d.title.clone(),
                    d.title_slug.clone(),
                    d.difficulty,
                    d.ac_rate,
                    d.likes,
                    d.topic_tags.clone(),
                    d.hints.clone(),
                )
            }) else {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        RichText::new("Select a question from the bank.").color(t.text_muted),
                    );
                });
                return;
            };

            let (fid, title, slug, difficulty, ac_rate, likes, topic_tags, hints) = detail_meta;
            let stmt_size = self.config.statement_font_size;

            ui.horizontal_wrapped(|ui| {
                if ui
                    .selectable_label(self.center_tab == CenterTab::Description, "Description")
                    .clicked()
                {
                    self.center_tab = CenterTab::Description;
                }
                if ui
                    .selectable_label(
                        self.center_tab == CenterTab::Hints,
                        format!("Hints ({})", hints.len()),
                    )
                    .clicked()
                {
                    self.center_tab = CenterTab::Hints;
                }
                let ai_label = if self.ai_loading {
                    "✨ AI ..."
                } else if self.ai_solution.is_some() {
                    "✨ Answer"
                } else {
                    "✨ AI"
                };
                if ui
                    .selectable_label(self.center_tab == CenterTab::AiAnswer, ai_label)
                    .on_hover_text("Gemini AI approach, steps, and complete solution")
                    .clicked()
                {
                    self.center_tab = CenterTab::AiAnswer;
                }
                let check_label = if self.ai_review_loading {
                    "🔍 ..."
                } else {
                    "🔍 Check"
                };
                if ui
                    .selectable_label(self.center_tab == CenterTab::AiCheck, check_label)
                    .on_hover_text("Ask Gemini AI to check your code, explain mistakes & teach the topic")
                    .clicked()
                {
                    self.center_tab = CenterTab::AiCheck;
                }
                if ui
                    .selectable_label(self.center_tab == CenterTab::Notes, "Notes")
                    .clicked()
                {
                    self.center_tab = CenterTab::Notes;
                }
                if ui
                    .selectable_label(
                        self.center_tab == CenterTab::Log,
                        format!("Log ({})", self.practice_log.len()),
                    )
                    .on_hover_text("View & export history of all code attempts, errors & AI reviews")
                    .clicked()
                {
                    self.center_tab = CenterTab::Log;
                }
                if ui
                    .selectable_label(self.center_tab == CenterTab::Submissions, "Submissions")
                    .clicked()
                {
                    self.center_tab = CenterTab::Submissions;
                    self.trigger_fetch_submissions();
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{stmt_size:.0}px"))
                            .size(10.5)
                            .color(t.text_muted),
                    )
                    .on_hover_text("Ctrl+Scroll here to zoom Problem Statement only");

                    let starred = self.is_bookmarked(&slug);
                    let star_txt = if starred { "★" } else { "☆" };
                    let star_col = if starred { t.amber } else { t.text_muted };
                    if ui
                        .button(RichText::new(star_txt).color(star_col).size(14.0))
                        .on_hover_text("Bookmark / Star this problem")
                        .clicked()
                    {
                        self.toggle_bookmark(&slug);
                    }
                });
            });
            ui.separator();

            egui::ScrollArea::vertical()
                .id_salt("problem_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| match self.center_tab {
                    CenterTab::Description => {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!("{fid}. {title}"))
                                .size(stmt_size + 5.0)
                                .strong()
                                .color(t.text_primary),
                        );
                        ui.add_space(6.0);

                        ui.horizontal_wrapped(|ui| {
                            let d_color = match difficulty {
                                Difficulty::Easy => t.green,
                                Difficulty::Medium => t.amber,
                                Difficulty::Hard => t.red,
                            };
                            egui::Frame::new()
                                .fill(Color32::from_rgba_unmultiplied(
                                    d_color.r(),
                                    d_color.g(),
                                    d_color.b(),
                                    32,
                                ))
                                .corner_radius(10.0)
                                .inner_margin(Margin::symmetric(8, 2))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(difficulty.label())
                                            .strong()
                                            .size(11.5)
                                            .color(d_color),
                                    );
                                });
                            ui.label(
                                RichText::new(format!("AC {ac_rate:.1}%"))
                                    .size(12.0)
                                    .color(t.text_muted),
                            );
                            ui.label(
                                RichText::new(format!("👍 {likes}"))
                                    .size(12.0)
                                    .color(t.text_muted),
                            );
                        });

                        if !topic_tags.is_empty() {
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                for tag in &topic_tags {
                                    egui::Frame::new()
                                        .fill(t.bg_elevated)
                                        .corner_radius(5.0)
                                        .inner_margin(Margin::symmetric(7, 2))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(tag).size(11.0).color(t.text_muted),
                                            );
                                        });
                                }
                            });
                        }

                        ui.add_space(12.0);
                        self.render_doc_blocks(ui, stmt_size, t);
                        ui.add_space(16.0);
                    }
                    CenterTab::Hints => {
                        if hints.is_empty() {
                            ui.label(RichText::new("No hints for this problem.").color(t.text_muted));
                        } else {
                            for (idx, hint) in hints.iter().enumerate() {
                                ui.collapsing(format!("Hint {}", idx + 1), |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(hint)
                                                .size(stmt_size - 0.5)
                                                .color(t.text_primary),
                                        )
                                        .wrap()
                                        .selectable(true),
                                    );
                                });
                            }
                        }
                    }
                    CenterTab::AiAnswer => {
                        self.render_ai_answer_tab(ui, stmt_size, t);
                    }
                    CenterTab::AiCheck => {
                        self.render_ai_check_tab(ui, stmt_size, t);
                    }
                    CenterTab::Log => {
                        self.render_log_tab(ui, stmt_size, t);
                    }
                    CenterTab::Notes => {
                        ui.label(
                            RichText::new("Personal notes (auto-saved locally):")
                                .size(11.5)
                                .color(t.text_muted),
                        );
                        ui.add_space(4.0);
                        let resp = ui.add_sized(
                            [ui.available_width(), ui.available_height().max(260.0)],
                            egui::TextEdit::multiline(&mut self.note_text)
                                .font(FontId::new(stmt_size, FontFamily::Proportional))
                                .hint_text("Approach, edge cases, Time: O(n), Space: O(1)..."),
                        );
                        if resp.changed() {
                            self.note_dirty = true;
                            self.note_last_edit = Some(Instant::now());
                        }
                    }
                    CenterTab::Submissions => {
                        if !self.config.has_auth() {
                            ui.label(
                                RichText::new("Connect cookies to view your submissions.")
                                    .color(t.text_muted),
                            );
                        } else if self.loading_submissions {
                            ui.spinner();
                        } else if self.submissions.is_empty() {
                            ui.label(
                                RichText::new("No submissions yet for this problem.")
                                    .color(t.text_muted),
                            );
                        } else {
                            egui::Grid::new("submissions_grid")
                                .striped(true)
                                .spacing([14.0, 6.0])
                                .show(ui, |ui| {
                                    ui.label(RichText::new("Status").strong());
                                    ui.label(RichText::new("Lang").strong());
                                    ui.label(RichText::new("Runtime").strong());
                                    ui.label(RichText::new("Memory").strong());
                                    ui.end_row();

                                    for s in &self.submissions {
                                        let col = if s.status_display == "Accepted" {
                                            t.green
                                        } else {
                                            t.red
                                        };
                                        ui.label(
                                            RichText::new(&s.status_display)
                                                .color(col)
                                                .size(12.5),
                                        );
                                        ui.label(
                                            RichText::new(&s.lang).color(t.text_muted).size(12.0),
                                        );
                                        ui.label(
                                            RichText::new(&s.runtime)
                                                .color(t.text_primary)
                                                .size(12.0),
                                        );
                                        ui.label(
                                            RichText::new(&s.memory)
                                                .color(t.text_primary)
                                                .size(12.0),
                                        );
                                        ui.end_row();
                                    }
                                });
                        }
                    }
                });
        });

        self.rect_problem = resp.response.rect;
        self.config.problem_width = resp.response.rect.width();
    }

    fn render_doc_blocks(&mut self, ui: &mut egui::Ui, font_size: f32, t: &Theme) {
        let mut clicked_zoom: Option<String> = None;
        let mut pending_images: Vec<String> = Vec::new();

        for block in &self.parsed_blocks {
            match block {
                DocBlock::Heading(h) => {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(h)
                            .size(font_size + 2.0)
                            .strong()
                            .color(t.text_primary),
                    );
                    ui.add_space(4.0);
                }
                DocBlock::Paragraph(spans) => {
                    let job = build_layout_job(spans, font_size, t);
                    ui.add(egui::Label::new(job).wrap().selectable(true));
                    ui.add_space(7.0);
                }
                DocBlock::ListItem { bullet, spans } => {
                    ui.horizontal_top(|ui| {
                        ui.label(RichText::new(bullet).size(font_size).color(t.accent));
                        let job = build_layout_job(spans, font_size, t);
                        ui.add(egui::Label::new(job).wrap().selectable(true));
                    });
                    ui.add_space(3.0);
                }
                DocBlock::CodeBlock(text) => {
                    egui::Frame::new()
                        .fill(t.bg_code_block)
                        .stroke(Stroke::new(1.0_f32, t.border))
                        .corner_radius(7.0)
                        .inner_margin(Margin::symmetric(12, 9))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            let job =
                                build_example_block_job(text, (font_size - 0.5).max(10.5), t);
                            ui.add(egui::Label::new(job).wrap().selectable(true));
                        });
                    ui.add_space(8.0);
                }
                DocBlock::Image { url, alt } => {
                    if !self.image_textures.contains_key(url)
                        && !self.image_loading.contains(url)
                        && !self.image_errors.contains_key(url)
                    {
                        pending_images.push(url.clone());
                    }
                    egui::Frame::new()
                        .fill(Color32::from_rgb(245, 247, 250))
                        .stroke(Stroke::new(1.0_f32, t.border))
                        .corner_radius(7.0)
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            if let Some(tex) = self.image_textures.get(url) {
                                let avail_w = ui.available_width().max(120.0);
                                let tex_size = tex.size_vec2();
                                let scale = (avail_w / tex_size.x.max(1.0)).min(1.0);
                                let display_size = tex_size * scale;
                                let img_resp = ui.add(
                                    egui::Image::new((tex.id(), display_size))
                                        .sense(egui::Sense::click()),
                                );
                                if img_resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::ZoomIn);
                                }
                                if img_resp
                                    .on_hover_text("Click to zoom diagram")
                                    .clicked()
                                {
                                    clicked_zoom = Some(url.clone());
                                }
                            } else if let Some(err) = self.image_errors.get(url) {
                                ui.label(
                                    RichText::new(format!(
                                        "Diagram failed to load ({err}){}",
                                        if alt.is_empty() {
                                            String::new()
                                        } else {
                                            format!(" — {alt}")
                                        }
                                    ))
                                    .size(11.5)
                                    .color(Color32::from_rgb(160, 40, 40)),
                                );
                            } else {
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.label(
                                        RichText::new(if alt.is_empty() {
                                            "Loading diagram..."
                                        } else {
                                            alt
                                        })
                                        .size(12.0)
                                        .color(Color32::from_rgb(50, 56, 68)),
                                    );
                                });
                            }
                        });
                    ui.add_space(8.0);
                }
                DocBlock::Divider => {
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);
                }
            }
        }

        for url in pending_images {
            self.ensure_image_requested(&url);
        }
        if let Some(url) = clicked_zoom {
            self.zoomed_image_url = Some(url);
        }
    }

    fn render_editor_and_results(&mut self, ctx: &egui::Context, t: &Theme) {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(t.bg_editor).inner_margin(Margin::ZERO))
            .show(ctx, |ui| {
                // Toolbar
                egui::Frame::new()
                    .fill(t.bg_panel)
                    .inner_margin(Margin::symmetric(12, 7))
                    .stroke(Stroke::new(1.0_f32, t.border))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let snippets = self
                                .active_detail
                                .as_ref()
                                .map(|d| d.code_snippets.clone())
                                .unwrap_or_default();

                            if !snippets.is_empty() {
                                let current_lang_label = snippets
                                    .iter()
                                    .find(|s| s.lang_slug == self.selected_lang_slug)
                                    .map(|s| s.lang.clone())
                                    .unwrap_or_else(|| self.selected_lang_slug.clone());

                                egui::ComboBox::from_id_salt("lang_selector")
                                    .selected_text(current_lang_label)
                                    .width(128.0)
                                    .show_ui(ui, |ui| {
                                        for s in &snippets {
                                            if ui
                                                .selectable_label(
                                                    self.selected_lang_slug == s.lang_slug,
                                                    &s.lang,
                                                )
                                                .clicked()
                                            {
                                                self.flush_draft();
                                                self.selected_lang_slug = s.lang_slug.clone();
                                                self.load_editor_code();
                                                self.load_or_request_ai_solution(false);
                                            }
                                        }
                                    });

                                if ui
                                    .small_button("Reset")
                                    .on_hover_text("Reset to starter code")
                                    .clicked()
                                {
                                    self.reset_starter_code();
                                }

                                ui.menu_button(
                                    RichText::new("Snippets").size(11.5),
                                    |ui| {
                                        for snip in snippets::SNIPPETS {
                                            if ui.button(snip.name).clicked() {
                                                if !self.code.ends_with('\n') && !self.code.is_empty() {
                                                    self.code.push('\n');
                                                }
                                                self.code.push('\n');
                                                self.code.push_str(snip.python);
                                                self.dirty_draft = true;
                                                self.last_edit_at = Some(Instant::now());
                                                self.draft_status = "Inserted snippet".to_string();
                                                ui.close_menu();
                                            }
                                        }
                                    },
                                );

                                ui.label(
                                    RichText::new(format!(
                                        "{}  •  {:.0}px",
                                        self.draft_status, self.config.font_size
                                    ))
                                    .size(11.0)
                                    .color(t.text_muted),
                                )
                                .on_hover_text("Ctrl+Scroll in editor to zoom code only");
                            } else {
                                ui.label(RichText::new("Editor").color(t.text_muted));
                            }

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let submit_btn = egui::Button::new(
                                        RichText::new("Submit")
                                            .color(Color32::WHITE)
                                            .strong()
                                            .size(12.0),
                                    )
                                    .fill(t.green)
                                    .min_size(Vec2::new(72.0, 26.0));
                                    if ui
                                        .add_enabled(
                                            self.active_detail.is_some() && !self.judging,
                                            submit_btn,
                                        )
                                        .on_hover_text("Submit to LeetCode (Ctrl+Shift+Enter)")
                                        .clicked()
                                    {
                                        self.trigger_submit();
                                    }

                                    let run_btn = egui::Button::new(
                                        RichText::new("▶ Run")
                                            .color(Color32::WHITE)
                                            .strong()
                                            .size(12.0),
                                    )
                                    .fill(t.accent_secondary)
                                    .min_size(Vec2::new(66.0, 26.0));
                                    if ui
                                        .add_enabled(
                                            self.active_detail.is_some() && !self.judging,
                                            run_btn,
                                        )
                                        .on_hover_text("Run testcases on LeetCode (Ctrl+Enter)")
                                        .clicked()
                                    {
                                        self.trigger_run();
                                    }

                                    let check_btn = egui::Button::new(
                                        RichText::new(if self.ai_review_loading {
                                            "Checking..."
                                        } else {
                                            "🔍 Check"
                                        })
                                        .color(Color32::WHITE)
                                        .size(12.0),
                                    )
                                    .fill(t.accent)
                                    .min_size(Vec2::new(72.0, 26.0));
                                    if ui
                                        .add_enabled(
                                            self.active_detail.is_some() && !self.ai_review_loading,
                                            check_btn,
                                        )
                                        .on_hover_text(
                                            "Check your code with Gemini AI, explain mistakes & log it",
                                        )
                                        .clicked()
                                    {
                                        self.trigger_ai_code_check();
                                    }

                                    if self.selected_lang_slug.starts_with("python") {
                                        let local_btn = egui::Button::new(
                                            RichText::new("⚡ Local")
                                                .color(t.text_primary)
                                                .size(12.0),
                                        )
                                        .fill(t.bg_elevated)
                                        .min_size(Vec2::new(68.0, 26.0));
                                        if ui
                                            .add_enabled(!self.term_running, local_btn)
                                            .on_hover_text(
                                                "Execute current Python file locally in Terminal tab",
                                            )
                                            .clicked()
                                        {
                                            let code = self.code.clone();
                                            self.trigger_local_python(
                                                code,
                                                false,
                                                "python3 <editor>".to_string(),
                                            );
                                        }
                                    }
                                },
                            );
                        });
                    });

                let total_h = ui.available_height();
                let splitter_h = 6.0_f32;
                let max_bottom = (total_h * 0.78).max(120.0);
                let bottom_h = if self.config.show_bottom {
                    self.config.bottom_height.clamp(95.0, max_bottom)
                } else {
                    0.0
                };
                let arena_bar_h = 28.0_f32;

                // Slim interactive coding arena bar (live variable pill, color legend, spacing & toggles)
                let font_size_now = self.config.font_size;
                egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(
                        t.bg_elevated.r(),
                        t.bg_elevated.g(),
                        t.bg_elevated.b(),
                        if t.is_dark { 175 } else { 215 },
                    ))
                    .inner_margin(Margin::symmetric(12, 4))
                    .stroke(Stroke::new(1.0_f32, t.border))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            // Live active variable pill under caret
                            if let Some(word) =
                                syntax::word_at_char_index(&self.code, self.cursor_char_idx)
                            {
                                let hits = syntax::count_identifier_occurrences(&self.code, word);
                                let wcol = syntax::variable_color(word, t);
                                egui::Frame::new()
                                    .fill(Color32::from_rgba_unmultiplied(
                                        wcol.r(),
                                        wcol.g(),
                                        wcol.b(),
                                        38,
                                    ))
                                    .stroke(Stroke::new(1.0_f32, wcol))
                                    .corner_radius(6.0)
                                    .inner_margin(Margin::symmetric(7, 1))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(format!("● {word} ×{hits}"))
                                                .size(11.0)
                                                .strong()
                                                .color(wcol),
                                        );
                                    })
                                    .response
                                    .on_hover_text(
                                        "Active identifier under cursor (all occurrences highlighted)",
                                    );
                                ui.separator();
                            } else {
                                let var_count =
                                    syntax::count_unique_vars(&self.code, &self.selected_lang_slug);
                                ui.label(
                                    RichText::new(format!(
                                        "{} lines • {var_count} vars",
                                        self.code.lines().count().max(1)
                                    ))
                                    .size(10.5)
                                    .color(t.text_muted),
                                );
                                ui.separator();
                            }

                            // Compact interactive syntax color legend
                            for (lbl, col, tip) in [
                                ("kw", t.syn_keyword, "Keywords (def, if, return, for...)"),
                                ("fn", t.syn_func, "Functions & methods"),
                                ("type", t.syn_type, "Classes & types (ListNode, Solution)"),
                                ("param", t.syn_param, "Function parameters"),
                                ("var", t.syn_vars[0], "Variables (unique color per name)"),
                                ("num", t.syn_number, "Numbers"),
                                ("str", t.syn_string, "Strings"),
                                ("op", t.syn_operator, "Operators (+, ==, ->, :)"),
                            ] {
                                ui.label(RichText::new(lbl).size(10.5).strong().color(col))
                                    .on_hover_text(tip);
                            }

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .small_button("Tidy")
                                        .on_hover_text(
                                            "Convert tabs to 4 spaces and strip trailing whitespace",
                                        )
                                        .clicked()
                                    {
                                        let tidied = self
                                            .code
                                            .lines()
                                            .map(|l| l.replace('\t', "    ").trim_end().to_string())
                                            .collect::<Vec<_>>()
                                            .join("\n");
                                        if tidied != self.code {
                                            self.code = tidied;
                                            self.dirty_draft = true;
                                            self.last_edit_at = Some(Instant::now());
                                            self.draft_status = "Tidied".to_string();
                                            self.set_banner("Tidied indentation & whitespace", false);
                                        }
                                    }

                                    if ui
                                        .selectable_label(
                                            self.config.show_indent_guides,
                                            RichText::new("Guides").size(10.5),
                                        )
                                        .on_hover_text("Toggle indent guides & active-line highlight")
                                        .clicked()
                                    {
                                        self.config.show_indent_guides =
                                            !self.config.show_indent_guides;
                                        let _ = config::save_config(&self.config);
                                    }

                                    if ui
                                        .selectable_label(
                                            self.config.var_colors,
                                            RichText::new("Var Colors").size(10.5),
                                        )
                                        .on_hover_text("Toggle semantic per-variable coloring")
                                        .clicked()
                                    {
                                        self.config.var_colors = !self.config.var_colors;
                                        let _ = config::save_config(&self.config);
                                    }

                                    ui.separator();

                                    if ui
                                        .small_button("+")
                                        .on_hover_text("Increase editor font size")
                                        .clicked()
                                    {
                                        self.config.font_size =
                                            (self.config.font_size + 1.0).clamp(10.0, 30.0);
                                    }
                                    ui.label(
                                        RichText::new(format!("{font_size_now:.0}px"))
                                            .size(10.5)
                                            .color(t.text_muted),
                                    );
                                    if ui
                                        .small_button("−")
                                        .on_hover_text("Decrease editor font size")
                                        .clicked()
                                    {
                                        self.config.font_size =
                                            (self.config.font_size - 1.0).clamp(10.0, 30.0);
                                    }
                                },
                            );
                        });
                    });

                let editor_h = (total_h
                    - bottom_h
                    - arena_bar_h
                    - if self.config.show_bottom {
                        splitter_h
                    } else {
                        0.0
                    })
                .max(100.0);

                // Code editor with spacious line height, colored variables, active-line band & indent guides
                let editor_frame = egui::Frame::new()
                    .fill(t.bg_editor)
                    .inner_margin(Margin::symmetric(0, 8))
                    .show(ui, |ui| {
                        ui.set_height((editor_h - 16.0).max(80.0));
                        egui::ScrollArea::both()
                            .id_salt("code_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let line_count = self.code.lines().count().max(1);
                                let font_size = self.config.font_size;
                                let lh = syntax::code_line_height(font_size);
                                let mono = FontId::new(font_size, FontFamily::Monospace);
                                let lang_slug = self.selected_lang_slug.clone();
                                let theme_copy = *t;
                                let cursor_char = self.cursor_char_idx;
                                let var_colors = self.config.var_colors;
                                let show_guides = self.config.show_indent_guides;

                                ui.horizontal_top(|ui| {
                                    // Styled line-number gutter with matching line height & active-line bar
                                    let gutter_frame = egui::Frame::new()
                                        .fill(Color32::from_rgba_unmultiplied(
                                            t.bg_panel.r(),
                                            t.bg_panel.g(),
                                            t.bg_panel.b(),
                                            if t.is_dark { 165 } else { 200 },
                                        ))
                                        .inner_margin(Margin {
                                            left: 10,
                                            right: 10,
                                            top: 0,
                                            bottom: 0,
                                        })
                                        .show(ui, |ui| {
                                            let mut nums = LayoutJob::default();
                                            for i in 1..=line_count {
                                                let color = if i == self.cursor_line {
                                                    t.accent
                                                } else {
                                                    t.syn_comment
                                                };
                                                let bg = if show_guides && i == self.cursor_line {
                                                    Color32::from_rgba_unmultiplied(
                                                        t.accent.r(),
                                                        t.accent.g(),
                                                        t.accent.b(),
                                                        24,
                                                    )
                                                } else {
                                                    Color32::TRANSPARENT
                                                };
                                                nums.append(
                                                    &format!("{i:>3}\n"),
                                                    0.0,
                                                    TextFormat {
                                                        font_id: mono.clone(),
                                                        color,
                                                        background: bg,
                                                        line_height: Some(lh),
                                                        ..Default::default()
                                                    },
                                                );
                                            }
                                            ui.add(egui::Label::new(nums).selectable(false));
                                        });
                                    let g_rect = gutter_frame.response.rect;
                                    // Divider line between gutter and code
                                    ui.painter().line_segment(
                                        [g_rect.right_top(), g_rect.right_bottom()],
                                        Stroke::new(1.0_f32, t.border),
                                    );
                                    // Crisp active-line indicator bar on the left edge of the gutter
                                    let active_y = g_rect.top()
                                        + (self.cursor_line.saturating_sub(1) as f32) * lh;
                                    ui.painter().rect_filled(
                                        Rect::from_min_size(
                                            egui::pos2(g_rect.left(), active_y),
                                            Vec2::new(3.0, lh),
                                        ),
                                        1.5,
                                        t.accent,
                                    );

                                    ui.add_space(10.0);

                                    let mut layouter =
                                        |ui: &egui::Ui, string: &str, wrap_width: f32| {
                                            let mut job = syntax::highlight_code_interactive(
                                                string,
                                                &lang_slug,
                                                font_size,
                                                &theme_copy,
                                                Some(cursor_char),
                                                var_colors,
                                            );
                                            job.wrap.max_width = wrap_width;
                                            ui.fonts(|f| f.layout_job(job))
                                        };

                                    let editor_id = ui.id().with("main_code_editor");
                                    let avail_w = (ui.available_width() - 12.0).max(320.0);

                                    // Handle Ctrl+/, Ctrl+D, Ctrl+Shift+K, Tab/Shift+Tab, smart Backspace
                                    let smart_mod = if ui.memory(|m| m.has_focus(editor_id)) {
                                        editor::handle_smart_keys(
                                            ui.ctx(),
                                            editor_id,
                                            &mut self.code,
                                            &lang_slug,
                                        )
                                    } else {
                                        false
                                    };

                                    let enter_pressed = ui.memory(|m| m.has_focus(editor_id))
                                        && ui.input(|i| {
                                            i.key_pressed(Key::Enter)
                                                && !i.modifiers.ctrl
                                                && !i.modifiers.command
                                        });

                                    // Reserve a background layer slot so active-line band & indent guides sit BEHIND text
                                    let bg_slot = ui.painter().add(egui::Shape::Noop);

                                    let te_out = egui::TextEdit::multiline(&mut self.code)
                                        .id(editor_id)
                                        .font(mono.clone())
                                        .code_editor()
                                        .lock_focus(true)
                                        .frame(false)
                                        .desired_width(avail_w)
                                        .min_size(Vec2::new(avail_w, (editor_h - 24.0).max(200.0)))
                                        .layouter(&mut layouter)
                                        .hint_text("Write your solution here...  (Ctrl+Shift+P for Command Palette)")
                                        .show(ui);

                                    let editor_resp = te_out.response;

                                    if show_guides {
                                        let mut bg_shapes = Vec::new();
                                        let text_rect = te_out.galley_pos;
                                        let band_w = avail_w.max(te_out.galley.size().x + 24.0);
                                        let band_y = text_rect.y
                                            + (self.cursor_line.saturating_sub(1) as f32) * lh;
                                        bg_shapes.push(egui::Shape::rect_filled(
                                            Rect::from_min_size(
                                                egui::pos2(text_rect.x - 6.0, band_y),
                                                Vec2::new(band_w + 12.0, lh),
                                            ),
                                            2.0,
                                            Color32::from_rgba_unmultiplied(
                                                t.accent.r(),
                                                t.accent.g(),
                                                t.accent.b(),
                                                if t.is_dark { 18 } else { 15 },
                                            ),
                                        ));

                                        // Subtle vertical 4-space indent guides
                                        let char_w = ui.fonts(|f| f.glyph_width(&mono, ' '));
                                        let indent_step_px = char_w * 4.0;
                                        let guide_col = Color32::from_rgba_unmultiplied(
                                            t.border.r(),
                                            t.border.g(),
                                            t.border.b(),
                                            if t.is_dark { 95 } else { 115 },
                                        );
                                        let mut row_y = text_rect.y;
                                        for line in self.code.split('\n') {
                                            let spaces = line
                                                .bytes()
                                                .take_while(|b| *b == b' ')
                                                .count();
                                            let levels = spaces / 4;
                                            for lvl in 1..=levels {
                                                let gx = text_rect.x + (lvl as f32) * indent_step_px;
                                                bg_shapes.push(egui::Shape::line_segment(
                                                    [
                                                        egui::pos2(gx, row_y),
                                                        egui::pos2(gx, row_y + lh),
                                                    ],
                                                    Stroke::new(1.0_f32, guide_col),
                                                ));
                                            }
                                            row_y += lh;
                                        }
                                        ui.painter().set(bg_slot, egui::Shape::Vec(bg_shapes));
                                    }

                                    if self.editor_focus_requested {
                                        editor_resp.request_focus();
                                        self.editor_focus_requested = false;
                                    }

                                    let mut extra_mod = smart_mod;
                                    if editor_resp.changed() && enter_pressed {
                                        extra_mod |= editor::apply_auto_indent_on_enter(
                                            ui.ctx(),
                                            editor_id,
                                            &mut self.code,
                                            &lang_slug,
                                        );
                                    } else if editor_resp.changed() && !smart_mod {
                                        extra_mod |= editor::apply_auto_pair(
                                            ui.ctx(),
                                            editor_id,
                                            &mut self.code,
                                        );
                                    }

                                    // Update live cursor char index, Ln, Col for interactive highlighting & status bar
                                    if let Some(state) =
                                        egui::TextEdit::load_state(ui.ctx(), editor_id)
                                    {
                                        if let Some(range) = state.cursor.char_range() {
                                            self.cursor_char_idx = range.primary.index;
                                            let (ln, col) = editor::line_col_from_char(
                                                &self.code,
                                                range.primary.index,
                                            );
                                            self.cursor_line = ln;
                                            self.cursor_col = col;
                                        }
                                    }

                                    if editor_resp.changed() || extra_mod {
                                        self.dirty_draft = true;
                                        self.last_edit_at = Some(Instant::now());
                                        self.draft_status = "Unsaved".to_string();
                                    }
                                });
                            });
                    });
                self.rect_editor = editor_frame.response.rect;

                // Draggable horizontal splitter + Bottom console (Testcase | Result | Terminal | Scratchpad)
                if self.config.show_bottom {
                    let (splitter_rect, splitter_resp) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), splitter_h),
                        egui::Sense::drag(),
                    );
                    let splitter_color = if splitter_resp.hovered() || splitter_resp.dragged() {
                        t.accent
                    } else {
                        t.border
                    };
                    if splitter_resp.hovered() || splitter_resp.dragged() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
                    }
                    if splitter_resp.dragged() {
                        let dy = splitter_resp.drag_delta().y;
                        self.config.bottom_height =
                            (self.config.bottom_height - dy).clamp(95.0, max_bottom);
                    }
                    ui.painter()
                        .rect_filled(splitter_rect, 0.0, splitter_color);

                    let console_frame = egui::Frame::new()
                        .fill(t.bg_panel)
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.set_height((bottom_h - 16.0).max(60.0));
                            ui.horizontal(|ui| {
                                if ui
                                    .selectable_label(
                                        self.bottom_tab == BottomTab::Testcase,
                                        "Testcase",
                                    )
                                    .clicked()
                                {
                                    self.bottom_tab = BottomTab::Testcase;
                                }
                                let res_label = if self.judging {
                                    "Result (Running...)"
                                } else {
                                    "Result"
                                };
                                if ui
                                    .selectable_label(
                                        self.bottom_tab == BottomTab::Result,
                                        res_label,
                                    )
                                    .clicked()
                                {
                                    self.bottom_tab = BottomTab::Result;
                                }
                                if ui
                                    .selectable_label(
                                        self.bottom_tab == BottomTab::Terminal,
                                        "Terminal",
                                    )
                                    .clicked()
                                {
                                    self.bottom_tab = BottomTab::Terminal;
                                }
                                if ui
                                    .selectable_label(
                                        self.bottom_tab == BottomTab::Scratchpad,
                                        "Python Scratchpad",
                                    )
                                    .clicked()
                                {
                                    self.bottom_tab = BottomTab::Scratchpad;
                                }

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let fs = if matches!(
                                            self.bottom_tab,
                                            BottomTab::Terminal | BottomTab::Scratchpad
                                        ) {
                                            self.config.terminal_font_size
                                        } else {
                                            self.config.console_font_size
                                        };
                                        ui.label(
                                            RichText::new(format!("{fs:.0}px"))
                                                .size(10.5)
                                                .color(t.text_muted),
                                        )
                                        .on_hover_text("Ctrl+Scroll here to zoom this pane only");

                                        match self.bottom_tab {
                                            BottomTab::Testcase => {
                                                if ui.small_button("Reset Sample").clicked() {
                                                    if let Some(d) = &self.active_detail {
                                                        self.testcase_input = if !d
                                                            .example_testcases
                                                            .trim()
                                                            .is_empty()
                                                        {
                                                            d.example_testcases.clone()
                                                        } else {
                                                            d.sample_test_case.clone()
                                                        };
                                                    }
                                                }
                                            }
                                            BottomTab::Terminal => {
                                                if ui
                                                    .small_button("Pop Out ↗")
                                                    .on_hover_text(
                                                        "Open external Omarchy terminal running python3",
                                                    )
                                                    .clicked()
                                                {
                                                    if let Err(e) =
                                                        terminal::pop_out_external_terminal()
                                                    {
                                                        self.set_banner(e, true);
                                                    }
                                                }
                                                if ui.small_button("Clear").clicked() {
                                                    self.term_outputs.clear();
                                                }
                                            }
                                            BottomTab::Scratchpad => {
                                                if ui
                                                    .add_enabled(
                                                        !self.term_running,
                                                        egui::Button::new(
                                                            RichText::new("▶ Run Python")
                                                                .color(Color32::WHITE)
                                                                .size(11.5),
                                                        )
                                                        .fill(t.green),
                                                    )
                                                    .clicked()
                                                {
                                                    let code = self.config.scratchpad_code.clone();
                                                    self.trigger_local_python(
                                                        code,
                                                        true,
                                                        "scratchpad.py".to_string(),
                                                    );
                                                }
                                            }
                                            BottomTab::Result => {}
                                        }
                                    },
                                );
                            });
                            ui.separator();

                            match self.bottom_tab {
                                BottomTab::Testcase => {
                                    egui::ScrollArea::vertical()
                                        .id_salt("tc_scroll")
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            ui.add_sized(
                                                [ui.available_width(), (bottom_h - 74.0).max(50.0)],
                                                egui::TextEdit::multiline(&mut self.testcase_input)
                                                    .font(FontId::new(
                                                        self.config.console_font_size,
                                                        FontFamily::Monospace,
                                                    ))
                                                    .code_editor()
                                                    .hint_text(
                                                        "Enter testcases (one argument per line)...",
                                                    ),
                                            );
                                        });
                                }
                                BottomTab::Result => {
                                    let mut ask_ai_check = false;
                                    egui::ScrollArea::vertical()
                                        .id_salt("res_scroll")
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            ask_ai_check = self.render_result_view(ui, t);
                                        });
                                    if ask_ai_check {
                                        self.trigger_ai_code_check();
                                    }
                                }
                                BottomTab::Terminal => {
                                    self.render_terminal_tab(ui, t, bottom_h);
                                }
                                BottomTab::Scratchpad => {
                                    self.render_scratchpad_tab(ui, t, bottom_h);
                                }
                            }
                        });
                    self.rect_console = console_frame.response.rect;
                } else {
                    self.rect_console = Rect::NOTHING;
                }
            });
    }

    fn render_terminal_tab(&mut self, ui: &mut egui::Ui, t: &Theme, bottom_h: f32) {
        let tfs = self.config.terminal_font_size;
        let mono = FontId::new(tfs, FontFamily::Monospace);

        let out_h = (bottom_h - 106.0).max(40.0);
        egui::Frame::new()
            .fill(t.bg_editor)
            .corner_radius(6.0)
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_height(out_h);
                egui::ScrollArea::vertical()
                    .id_salt("term_out_scroll")
                    .stick_to_bottom(true)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.term_outputs.is_empty() && !self.term_running {
                            ui.label(
                                RichText::new(
                                    "Integrated Terminal — try:  python3 -c \"print([i**2 for i in range(5)])\"  or any bash command.\nClick 'Pop Out ↗' for a full external python3 REPL.",
                                )
                                .font(mono.clone())
                                .color(t.text_muted),
                            );
                        }
                        for out in &self.term_outputs {
                            ui.label(
                                RichText::new(format!(
                                    "$ {}   ({}ms)",
                                    out.command, out.elapsed_ms
                                ))
                                .font(mono.clone())
                                .color(t.accent),
                            );
                            if !out.stdout.is_empty() {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(out.stdout.trim_end())
                                            .font(mono.clone())
                                            .color(t.text_primary),
                                    )
                                    .wrap()
                                    .selectable(true),
                                );
                            }
                            if !out.stderr.is_empty() {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(out.stderr.trim_end())
                                            .font(mono.clone())
                                            .color(t.red),
                                    )
                                    .wrap()
                                    .selectable(true),
                                );
                            }
                            ui.add_space(4.0);
                        }
                        if self.term_running {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(RichText::new("Running...").font(mono.clone()).color(t.amber));
                            });
                        }
                    });
            });

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("$").font(mono.clone()).strong().color(t.green));
            let resp = ui.add_sized(
                [ui.available_width() - 56.0, 24.0],
                egui::TextEdit::singleline(&mut self.term_input)
                    .font(mono)
                    .hint_text("Enter command and press Enter..."),
            );
            if resp.has_focus() {
                if ui.input(|i| i.key_pressed(Key::ArrowUp)) && !self.term_history.is_empty() {
                    let next = match self.term_history_idx {
                        None => self.term_history.len() - 1,
                        Some(i) => i.saturating_sub(1),
                    };
                    self.term_history_idx = Some(next);
                    self.term_input = self.term_history[next].clone();
                } else if ui.input(|i| i.key_pressed(Key::ArrowDown)) {
                    if let Some(i) = self.term_history_idx {
                        if i + 1 < self.term_history.len() {
                            self.term_history_idx = Some(i + 1);
                            self.term_input = self.term_history[i + 1].clone();
                        } else {
                            self.term_history_idx = None;
                            self.term_input.clear();
                        }
                    }
                }
            }
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            let run_clicked = ui.small_button("Run").clicked();
            if enter || run_clicked {
                let cmd = self.term_input.clone();
                self.trigger_shell_command(cmd);
                resp.request_focus();
            }
        });
    }

    fn render_scratchpad_tab(&mut self, ui: &mut egui::Ui, t: &Theme, bottom_h: f32) {
        let tfs = self.config.terminal_font_size;
        let mono = FontId::new(tfs, FontFamily::Monospace);
        let theme_copy = *t;
        let avail_w = ui.available_width();
        let pane_h = (bottom_h - 74.0).max(50.0);

        ui.horizontal_top(|ui| {
            // Left: Python practice editor
            let ed_w = (avail_w * 0.56).max(160.0);
            egui::Frame::new()
                .fill(t.bg_editor)
                .corner_radius(6.0)
                .inner_margin(Margin::same(6))
                .show(ui, |ui| {
                    ui.set_width(ed_w);
                    ui.set_height(pane_h);
                    egui::ScrollArea::vertical()
                        .id_salt("scratch_ed_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let mut layouter = |ui: &egui::Ui, string: &str, wrap_width: f32| {
                                let mut job = syntax::highlight_code(
                                    string,
                                    "python3",
                                    tfs,
                                    &theme_copy,
                                );
                                job.wrap.max_width = wrap_width;
                                ui.fonts(|f| f.layout_job(job))
                            };
                            let scratch_id = ui.id().with("scratchpad_code_editor");
                            let smart_mod = if ui.memory(|m| m.has_focus(scratch_id)) {
                                editor::handle_smart_keys(
                                    ui.ctx(),
                                    scratch_id,
                                    &mut self.config.scratchpad_code,
                                    "python3",
                                )
                            } else {
                                false
                            };
                            let enter_pressed = ui.memory(|m| m.has_focus(scratch_id))
                                && ui.input(|i| {
                                    i.key_pressed(Key::Enter)
                                        && !i.modifiers.ctrl
                                        && !i.modifiers.command
                                });
                            let r = ui.add_sized(
                                [ui.available_width(), pane_h],
                                egui::TextEdit::multiline(&mut self.config.scratchpad_code)
                                    .id(scratch_id)
                                    .font(mono.clone())
                                    .code_editor()
                                    .lock_focus(true)
                                    .frame(false)
                                    .layouter(&mut layouter),
                            );
                            let mut extra_mod = smart_mod;
                            if r.changed() && enter_pressed {
                                extra_mod |= editor::apply_auto_indent_on_enter(
                                    ui.ctx(),
                                    scratch_id,
                                    &mut self.config.scratchpad_code,
                                    "python3",
                                );
                            } else if r.changed() && !smart_mod {
                                extra_mod |= editor::apply_auto_pair(
                                    ui.ctx(),
                                    scratch_id,
                                    &mut self.config.scratchpad_code,
                                );
                            }
                            if r.changed() || extra_mod {
                                self.scratchpad_dirty = true;
                            }
                        });
                });

            // Right: Output
            egui::Frame::new()
                .fill(t.bg_editor)
                .corner_radius(6.0)
                .inner_margin(Margin::same(6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_height(pane_h);
                    egui::ScrollArea::vertical()
                        .id_salt("scratch_out_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if self.term_running {
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.label(
                                        RichText::new("Running Python...").color(t.amber),
                                    );
                                });
                            } else if let Some(out) = &self.scratchpad_output {
                                ui.label(
                                    RichText::new(format!(
                                        "Output  ({}ms, exit {:?})",
                                        out.elapsed_ms,
                                        out.exit_code.unwrap_or(0)
                                    ))
                                    .size(11.0)
                                    .color(t.text_muted),
                                );
                                if !out.stdout.is_empty() {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&out.stdout)
                                                .font(mono.clone())
                                                .color(t.green),
                                        )
                                        .wrap()
                                        .selectable(true),
                                    );
                                }
                                if !out.stderr.is_empty() {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&out.stderr)
                                                .font(mono)
                                                .color(t.red),
                                        )
                                        .wrap()
                                        .selectable(true),
                                    );
                                }
                                if out.stdout.is_empty() && out.stderr.is_empty() {
                                    ui.label(
                                        RichText::new("(no output)").color(t.text_muted),
                                    );
                                }
                            } else {
                                ui.label(
                                    RichText::new("Click '▶ Run Python' to test your code here.")
                                        .color(t.text_muted),
                                );
                            }
                        });
                });
        });
    }

    fn render_result_view(&self, ui: &mut egui::Ui, t: &Theme) -> bool {
        let mut ask_ai_check = false;
        let cfs = self.config.console_font_size;
        if self.judging {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(&self.judging_label).size(cfs).color(t.accent));
            });
            return false;
        }

        if let Some(err) = &self.judge_error {
            ui.label(RichText::new("Error").strong().color(t.red));
            ui.label(RichText::new(err).size(cfs).color(t.text_primary));
            return false;
        }

        let Some(res) = &self.judge_result else {
            ui.label(
                RichText::new(
                    "Click Run (Ctrl+Enter), Submit (Ctrl+Shift+Enter), 🔍 Check, or ⚡ Local.",
                )
                .size(cfs - 0.5)
                .color(t.text_muted),
            );
            return false;
        };

        let is_accepted = res.status_msg.eq_ignore_ascii_case("Accepted");
        let status_color = if is_accepted {
            t.green
        } else if res.status_msg.contains("Time Limit") || res.status_msg.contains("Memory Limit") {
            t.amber
        } else {
            t.red
        };

        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(&res.status_msg)
                    .size(cfs + 3.0)
                    .strong()
                    .color(status_color),
            );

            if let (Some(ok), Some(total)) = (res.total_correct, res.total_testcases) {
                ui.label(
                    RichText::new(format!("({ok}/{total} passed)"))
                        .size(cfs - 0.5)
                        .color(t.text_muted),
                );
            }

            if let Some(rt) = &res.status_runtime {
                let pct = res
                    .runtime_percentile
                    .map(|p| format!(" (beats {p:.1}%)"))
                    .unwrap_or_default();
                ui.label(
                    RichText::new(format!("• Runtime: {rt}{pct}"))
                        .size(cfs - 0.5)
                        .color(t.text_primary),
                );
            }

            if let Some(mem) = &res.status_memory {
                let pct = res
                    .memory_percentile
                    .map(|p| format!(" (beats {p:.1}%)"))
                    .unwrap_or_default();
                ui.label(
                    RichText::new(format!("• Memory: {mem}{pct}"))
                        .size(cfs - 0.5)
                        .color(t.text_primary),
                );
            }

            if !is_accepted
                && ui
                    .add_enabled(
                        !self.ai_review_loading,
                        egui::Button::new(
                            RichText::new("🔍 Explain Error with AI")
                                .size(11.5)
                                .color(Color32::WHITE),
                        )
                        .fill(t.accent),
                    )
                    .clicked()
            {
                ask_ai_check = true;
            }
        });

        ui.add_space(6.0);

        if let Some(err) = res.full_compile_error.as_ref().or(res.compile_error.as_ref()) {
            code_box(ui, "Compile Error", err, t.red, t, cfs);
            return ask_ai_check;
        }
        if let Some(err) = res.full_runtime_error.as_ref().or(res.runtime_error.as_ref()) {
            code_box(ui, "Runtime Error", err, t.red, t, cfs);
            if let Some(tc) = &res.last_testcase {
                code_box(ui, "Last Executed Input", tc, t.text_muted, t, cfs);
            }
            return ask_ai_check;
        }

        if res.is_submit {
            if !is_accepted {
                if let Some(tc) = &res.last_testcase {
                    code_box(ui, "Input", tc, t.text_muted, t, cfs);
                }
                if let Some(out) = &res.code_output {
                    code_box(ui, "Your Output", out, t.red, t, cfs);
                }
                if let Some(exp) = &res.expected_output {
                    code_box(ui, "Expected", exp, t.green, t, cfs);
                }
            } else {
                ui.label(
                    RichText::new(format!(
                        "All testcases accepted! ({:.2}s)",
                        res.elapsed_ms as f64 / 1000.0
                    ))
                    .size(cfs - 0.5)
                    .color(t.text_muted),
                );
            }
        } else {
            let n = res.code_answer.len().max(res.expected_code_answer.len());
            let compare_chars: Vec<char> = res
                .compare_result
                .as_deref()
                .unwrap_or("")
                .chars()
                .collect();

            for i in 0..n {
                let got = res.code_answer.get(i).map(|s| s.as_str()).unwrap_or("");
                let exp = res
                    .expected_code_answer
                    .get(i)
                    .map(|s| s.as_str())
                    .unwrap_or("");
                let stdout = res.std_output_list.get(i).map(|s| s.as_str()).unwrap_or("");
                let passed =
                    compare_chars.get(i).copied() == Some('1') || (!exp.is_empty() && got == exp);

                let (badge, col) = if passed {
                    ("✓ Pass", t.green)
                } else {
                    ("✗ Fail", t.red)
                };

                egui::Frame::new()
                    .fill(t.bg_elevated)
                    .corner_radius(6.0)
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("Case {}  {badge}", i + 1))
                                .strong()
                                .size(cfs - 0.5)
                                .color(col),
                        );
                        if !stdout.is_empty() {
                            code_box(ui, "Stdout", stdout, t.text_muted, t, cfs);
                        }
                        code_box(ui, "Output", got, col, t, cfs);
                        if !exp.is_empty() {
                            code_box(ui, "Expected", exp, t.green, t, cfs);
                        }
                    });
                ui.add_space(6.0);
            }
        }
        ask_ai_check
    }

    fn render_zoom_modal(&mut self, ctx: &egui::Context) {
        let Some(url) = self.zoomed_image_url.clone() else {
            return;
        };
        let mut open = true;
        let mut close_clicked = false;
        egui::Window::new("Diagram Viewer")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .default_size([760.0, 520.0])
            .show(ctx, |ui| {
                if let Some(tex) = self.image_textures.get(&url) {
                    egui::ScrollArea::both().show(ui, |ui| {
                        let avail = ui.available_size();
                        let tsize = tex.size_vec2();
                        let scale = (avail.x / tsize.x.max(1.0))
                            .min(avail.y / tsize.y.max(1.0))
                            .min(2.0);
                        ui.add(egui::Image::new((tex.id(), tsize * scale)));
                    });
                }
                if ui.button("Close (Esc)").clicked() {
                    close_clicked = true;
                }
            });
        if !open || close_clicked {
            self.zoomed_image_url = None;
        }
    }

    fn render_auth_modal(&mut self, ctx: &egui::Context, t: &Theme) {
        if !self.show_auth_modal {
            return;
        }

        let mut open = self.show_auth_modal;
        let mut close_requested = false;
        egui::Window::new("Account & Gemini AI Settings")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(520.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(
                        "1. Sign in to leetcode.com in your browser.\n\
                         2. Open DevTools (F12) → Application → Cookies → https://leetcode.com.\n\
                         3. Copy the full `LEETCODE_SESSION` & `csrftoken` (or paste `Cookie:` header below).",
                    )
                    .size(12.5)
                    .color(t.text_muted),
                );
                ui.add_space(10.0);

                ui.label(
                    RichText::new("Quick Paste (Full Cookie Header)")
                        .strong()
                        .size(12.5),
                );
                let paste_resp = ui.add_sized(
                    [ui.available_width(), 54.0],
                    egui::TextEdit::multiline(&mut self.cookie_paste_buf)
                        .hint_text("LEETCODE_SESSION=...; csrftoken=...; ..."),
                );
                if paste_resp.changed() {
                    let (sess, csrf) = config::parse_cookie_header(&self.cookie_paste_buf);
                    if let Some(s) = sess {
                        self.config.leetcode_session = s;
                    }
                    if let Some(c) = csrf {
                        self.config.csrf_token = c;
                    }
                }

                ui.add_space(8.0);
                ui.label(RichText::new("LEETCODE_SESSION").size(12.0));
                ui.add_sized(
                    [ui.available_width(), 24.0],
                    egui::TextEdit::singleline(&mut self.config.leetcode_session)
                        .password(!self.show_secrets),
                );

                ui.add_space(4.0);
                ui.label(RichText::new("csrftoken").size(12.0));
                ui.add_sized(
                    [ui.available_width(), 24.0],
                    egui::TextEdit::singleline(&mut self.config.csrf_token)
                        .password(!self.show_secrets),
                );

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);

                let key_source = ai::api_key_source(&self.config);
                let key_status = match key_source {
                    "config" => ("Configured locally", t.green),
                    "env" => ("Using GEMINI_API_KEY env var", t.green),
                    _ => ("Not configured", t.amber),
                };
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("✨ Gemini AI Solutions")
                            .strong()
                            .size(13.0)
                            .color(t.accent),
                    );
                    ui.label(
                        RichText::new(format!("• {}", key_status.0))
                            .size(11.5)
                            .color(key_status.1),
                    );
                });
                ui.add_space(4.0);

                ui.label(RichText::new("Gemini API Key (stored locally only)").size(12.0));
                ui.add_sized(
                    [ui.available_width(), 24.0],
                    egui::TextEdit::singleline(&mut self.config.gemini_api_key)
                        .password(!self.show_secrets)
                        .hint_text("Leave empty to use GEMINI_API_KEY env var"),
                );

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Model:").size(12.0));
                    egui::ComboBox::from_id_salt("gemini_model_combo")
                        .selected_text(&self.config.gemini_model)
                        .show_ui(ui, |ui| {
                            for m in ai::MODEL_PRESETS {
                                ui.selectable_value(
                                    &mut self.config.gemini_model,
                                    (*m).to_string(),
                                    *m,
                                );
                            }
                        });
                });

                ui.label(
                    RichText::new("On-demand only: Gemini is called ONLY when you click Generate Answer or Check.")
                        .size(11.5)
                        .color(t.text_muted),
                );

                ui.add_space(4.0);
                ui.checkbox(&mut self.show_secrets, "Show secrets (cookies & API key)");

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Site:");
                    egui::ComboBox::from_id_salt("site_combo")
                        .selected_text(&self.config.site)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.config.site,
                                "https://leetcode.com".to_string(),
                                "https://leetcode.com",
                            );
                            ui.selectable_value(
                                &mut self.config.site,
                                "https://leetcode.cn".to_string(),
                                "https://leetcode.cn",
                            );
                        });
                });

                if let Some(err) = &self.auth_error {
                    ui.add_space(6.0);
                    ui.colored_label(t.red, err);
                }

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            !self.checking_auth,
                            egui::Button::new(
                                RichText::new(if self.checking_auth {
                                    "Verifying..."
                                } else {
                                    "Save & Verify"
                                })
                                .color(Color32::WHITE)
                                .strong(),
                            )
                            .fill(t.accent),
                        )
                        .clicked()
                    {
                        self.config.leetcode_session =
                            self.config.leetcode_session.trim().to_string();
                        self.config.csrf_token = self.config.csrf_token.trim().to_string();
                        self.config.gemini_api_key =
                            self.config.gemini_api_key.trim().to_string();
                        let _ = config::save_config(&self.config);
                        if self.config.has_auth() {
                            self.trigger_verify_auth();
                        } else {
                            self.set_banner("Saved AI settings", false);
                            close_requested = true;
                        }
                    }

                    if ui.button("Cancel").clicked() {
                        close_requested = true;
                    }
                });

                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!(
                        "Stored locally at: {}",
                        config::config_path().display()
                    ))
                    .size(11.0)
                    .color(t.text_muted),
                );
            });

        self.show_auth_modal = open && !close_requested;
    }

    fn render_status_bar(&mut self, ctx: &egui::Context, t: &Theme) {
        egui::TopBottomPanel::bottom("vscode_status_bar")
            .exact_height(24.0)
            .frame(
                egui::Frame::new()
                    .fill(t.bg_panel)
                    .inner_margin(Margin::symmetric(12, 3))
                    .stroke(Stroke::new(1.0_f32, t.border)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let (dot_col, status_txt) = if let Some(p) = &self.profile {
                        (t.green, format!("● {}", p.username))
                    } else if self.config.has_auth() {
                        (t.amber, "● Connecting...".to_string())
                    } else {
                        (t.red, "● Offline".to_string())
                    };
                    if ui
                        .label(RichText::new(status_txt).size(11.0).color(dot_col))
                        .on_hover_text("Click Account to manage LeetCode cookies")
                        .clicked()
                    {
                        self.show_auth_modal = true;
                    }

                    ui.separator();

                    if let Some(d) = &self.active_detail {
                        ui.label(
                            RichText::new(format!(
                                "#{} • {}",
                                d.frontend_id,
                                d.difficulty.label()
                            ))
                            .size(11.0)
                            .color(t.text_muted),
                        );
                        ui.separator();
                    }

                    if ui
                        .small_button(RichText::new("⌘ Palette").size(10.5))
                        .on_hover_text("Open Command Palette (Ctrl+Shift+P)")
                        .clicked()
                    {
                        self.show_palette = true;
                        self.palette_query.clear();
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .small_button(RichText::new("? Shortcuts").size(10.5))
                            .on_hover_text("Show all keyboard shortcuts")
                            .clicked()
                        {
                            self.show_shortcuts = !self.show_shortcuts;
                        }

                        ui.separator();
                        let theme_name = theme::get_theme(&self.config.theme_id).name;
                        ui.label(RichText::new(theme_name).size(11.0).color(t.accent_secondary));

                        ui.separator();
                        ui.label(RichText::new("UTF-8").size(11.0).color(t.text_muted));
                        ui.label(RichText::new("Spaces: 4").size(11.0).color(t.text_muted));
                        ui.label(
                            RichText::new(format!(
                                "Ln {}, Col {}",
                                self.cursor_line, self.cursor_col
                            ))
                            .size(11.0)
                            .color(t.text_primary),
                        );

                        ui.separator();
                        ui.label(
                            RichText::new(&self.selected_lang_slug)
                                .size(11.0)
                                .color(t.accent),
                        );
                    });
                });
            });
    }

    fn render_command_palette(&mut self, ctx: &egui::Context, t: &Theme) {
        if !self.show_palette {
            return;
        }
        let mut close = false;
        let mut action: Option<String> = None;

        egui::Window::new("Command Palette")
            .collapsible(false)
            .resizable(false)
            .title_bar(false)
            .default_width(480.0)
            .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, 90.0))
            .frame(
                egui::Frame::new()
                    .fill(t.bg_panel)
                    .stroke(Stroke::new(1.5_f32, t.accent))
                    .corner_radius(10.0)
                    .inner_margin(Margin::same(12)),
            )
            .show(ctx, |ui| {
                ui.set_min_width(460.0);
                let input = ui.add_sized(
                    [ui.available_width(), 30.0],
                    egui::TextEdit::singleline(&mut self.palette_query)
                        .hint_text("Type a command or theme... (Esc to close)"),
                );
                input.request_focus();

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);

                let q = self.palette_query.trim().to_ascii_lowercase();
                let mut cmds: Vec<(String, String, &'static str)> = vec![
                    ("ai".into(), "AI: Open Answer Tab".into(), ""),
                    ("ai_check".into(), "AI: Check My Code & Explain Mistakes".into(), ""),
                    ("ai_gen".into(), "AI: Generate / Regenerate Answer".into(), ""),
                    ("ai_insert".into(), "AI: Insert Answer into Editor".into(), ""),
                    ("log".into(), "Log: Open Practice Log & Export".into(), ""),
                    ("log_md".into(), "Log: Export as Markdown (.md)".into(), ""),
                    ("log_csv".into(), "Log: Export as CSV (.csv)".into(), ""),
                    ("log_json".into(), "Log: Export as JSON (.json)".into(), ""),
                    ("run".into(), "LeetCode: Run Testcases".into(), "Ctrl+Enter"),
                    ("submit".into(), "LeetCode: Submit Solution".into(), "Ctrl+Shift+Enter"),
                    ("local".into(), "Python: Run Editor Locally".into(), "F5"),
                    ("random".into(), "LeetCode: Random Problem".into(), ""),
                    ("sync".into(), "LeetCode: Sync Question Bank".into(), ""),
                    ("bank".into(), "View: Toggle Question Bank".into(), "Ctrl+B"),
                    ("problem".into(), "View: Toggle Problem Statement".into(), ""),
                    ("console".into(), "View: Toggle Console".into(), ""),
                    ("terminal".into(), "Terminal: Open Integrated Terminal".into(), "Ctrl+`"),
                    ("scratch".into(), "Terminal: Open Python Scratchpad".into(), ""),
                    ("popout".into(), "Terminal: Pop Out External python3 REPL".into(), ""),
                    ("reset".into(), "View: Reset Layout & Zoom".into(), ""),
                    ("save".into(), "File: Save Draft & Notes".into(), "Ctrl+S"),
                    ("auth".into(), "Account: Connect / Manage Cookies".into(), ""),
                    ("shortcuts".into(), "Help: Keyboard Shortcuts".into(), ""),
                ];

                // Dynamically include all 8 themes
                for th in THEMES {
                    cmds.push((format!("theme:{}", th.id), format!("Theme: {}", th.name), ""));
                }

                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .show(ui, |ui| {
                        for (id, label, shortcut) in &cmds {
                            if !q.is_empty() && !label.to_ascii_lowercase().contains(&q) {
                                continue;
                            }
                            let row = ui.horizontal(|ui| {
                                let btn =
                                    ui.selectable_label(false, RichText::new(label).size(13.0));
                                if !shortcut.is_empty() {
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new(*shortcut)
                                                    .size(11.0)
                                                    .color(t.text_muted),
                                            );
                                        },
                                    );
                                }
                                btn
                            });
                            if row.inner.clicked() {
                                action = Some(id.clone());
                                close = true;
                            }
                        }
                    });
            });

        if let Some(act) = action {
            match act.as_str() {
                "ai" => {
                    self.config.show_problem = true;
                    self.center_tab = CenterTab::AiAnswer;
                }
                "ai_check" => self.trigger_ai_code_check(),
                "ai_gen" => {
                    self.config.show_problem = true;
                    self.center_tab = CenterTab::AiAnswer;
                    self.load_or_request_ai_solution(true);
                }
                "ai_insert" => self.insert_ai_solution_into_editor(),
                "log" => {
                    self.config.show_problem = true;
                    self.center_tab = CenterTab::Log;
                }
                "log_md" => self.export_practice_log(ExportFormat::Markdown),
                "log_csv" => self.export_practice_log(ExportFormat::Csv),
                "log_json" => self.export_practice_log(ExportFormat::Json),
                "run" => self.trigger_run(),
                "submit" => self.trigger_submit(),
                "local" => {
                    let code = self.code.clone();
                    self.trigger_local_python(code, false, "python3 <editor>".to_string());
                }
                "random" => self.pick_random(),
                "sync" => self.trigger_refresh_problems(),
                "bank" => self.config.show_bank = !self.config.show_bank,
                "problem" => self.config.show_problem = !self.config.show_problem,
                "console" => self.config.show_bottom = !self.config.show_bottom,
                "terminal" => {
                    self.config.show_bottom = true;
                    self.bottom_tab = BottomTab::Terminal;
                }
                "scratch" => {
                    self.config.show_bottom = true;
                    self.bottom_tab = BottomTab::Scratchpad;
                }
                "popout" => {
                    let _ = terminal::pop_out_external_terminal();
                }
                "reset" => {
                    self.config.show_bank = true;
                    self.config.show_problem = true;
                    self.config.show_bottom = true;
                    self.config.bank_width = 290.0;
                    self.config.problem_width = 460.0;
                    self.config.bottom_height = 250.0;
                    self.config.bank_font_size = 12.5;
                    self.config.statement_font_size = 14.0;
                    self.config.font_size = 14.0;
                    self.config.console_font_size = 13.0;
                    self.config.terminal_font_size = 13.0;
                    self.reset_layout_requested = true;
                }
                "save" => {
                    self.flush_draft();
                    self.flush_note();
                    let _ = config::save_config(&self.config);
                    self.set_banner("Saved", false);
                }
                "auth" => self.show_auth_modal = true,
                "shortcuts" => self.show_shortcuts = true,
                other if other.starts_with("theme:") => {
                    self.config.theme_id = other["theme:".len()..].to_string();
                    self.theme_dirty = true;
                }
                _ => {}
            }
        }

        if close {
            self.show_palette = false;
        }
    }

    fn render_ai_answer_tab(&mut self, ui: &mut egui::Ui, stmt_size: f32, t: &Theme) {
        let mut request_generate = false;
        let mut request_insert = false;
        let mut copy_code: Option<String> = None;

        ui.horizontal_wrapped(|ui| {
            let gen_label = if self.ai_solution.is_some() {
                "↻ Regenerate"
            } else {
                "✨ Generate Answer"
            };
            if ui
                .add_enabled(
                    !self.ai_loading && self.active_detail.is_some(),
                    egui::Button::new(RichText::new(gen_label).size(11.5).color(Color32::WHITE))
                        .fill(t.accent),
                )
                .clicked()
            {
                request_generate = true;
            }

            if let Some(sol) = self.ai_solution.as_ref() {
                if ui
                    .small_button("Copy Code")
                    .on_hover_text("Copy solution code to clipboard")
                    .clicked()
                {
                    copy_code = Some(sol.code.clone());
                }
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Insert → Editor")
                                .size(11.5)
                                .color(Color32::WHITE),
                        )
                        .fill(t.green),
                    )
                    .on_hover_text("Replace editor contents with this solution")
                    .clicked()
                {
                    request_insert = true;
                }
            }

            ui.label(
                RichText::new("On-demand only (no auto calls)")
                    .size(11.0)
                    .color(t.text_muted),
            );
        });

        ui.add_space(6.0);

        if !ai::has_api_key(&self.config) {
            egui::Frame::new()
                .fill(t.bg_elevated)
                .stroke(Stroke::new(1.0_f32, t.border))
                .corner_radius(7.0)
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("Gemini API Key Not Configured")
                            .strong()
                            .size(stmt_size)
                            .color(t.amber),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            "Add your Gemini API key in Account & Gemini AI Settings (or export GEMINI_API_KEY) to auto-generate solutions for every problem.",
                        )
                        .size(stmt_size - 1.0)
                        .color(t.text_muted),
                    );
                    ui.add_space(8.0);
                    if ui.button("Open AI Settings").clicked() {
                        self.show_auth_modal = true;
                    }
                });
            return;
        }

        if self.ai_loading {
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    RichText::new(format!(
                        "Generating {} solution with {}...",
                        self.selected_lang_slug, self.config.gemini_model
                    ))
                    .size(stmt_size - 0.5)
                    .color(t.accent),
                );
            });
            return;
        }

        if let Some(err) = self.ai_error.clone() {
            egui::Frame::new()
                .fill(Color32::from_rgba_unmultiplied(t.red.r(), t.red.g(), t.red.b(), 26))
                .stroke(Stroke::new(1.0_f32, t.red))
                .corner_radius(7.0)
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.label(RichText::new("AI Generation Error").strong().color(t.red));
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(err)
                                .size(stmt_size - 1.0)
                                .color(t.text_primary),
                        )
                        .wrap()
                        .selectable(true),
                    );
                    ui.add_space(6.0);
                    if ui.small_button("Retry").clicked() {
                        request_generate = true;
                    }
                });
        }

        if let Some(sol) = self.ai_solution.clone() {
            ui.horizontal_wrapped(|ui| {
                egui::Frame::new()
                    .fill(t.bg_elevated)
                    .corner_radius(6.0)
                    .inner_margin(Margin::symmetric(8, 2))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("Time: {}", sol.time_complexity))
                                .size(11.5)
                                .strong()
                                .color(t.green),
                        );
                    });
                egui::Frame::new()
                    .fill(t.bg_elevated)
                    .corner_radius(6.0)
                    .inner_margin(Margin::symmetric(8, 2))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("Space: {}", sol.space_complexity))
                                .size(11.5)
                                .strong()
                                .color(t.accent_secondary),
                        );
                    });
                ui.label(
                    RichText::new(format!("{} • cached locally", sol.model))
                        .size(11.0)
                        .color(t.text_muted),
                );
            });

            if !sol.approach.is_empty() {
                ui.add_space(10.0);
                ui.label(
                    RichText::new("Approach")
                        .strong()
                        .size(stmt_size)
                        .color(t.accent),
                );
                ui.add_space(3.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(&sol.approach)
                            .size(stmt_size - 0.5)
                            .color(t.text_primary),
                    )
                    .wrap()
                    .selectable(true),
                );
            }

            if !sol.key_steps.is_empty() {
                ui.add_space(10.0);
                ui.label(
                    RichText::new("Steps to Write")
                        .strong()
                        .size(stmt_size)
                        .color(t.accent),
                );
                ui.add_space(3.0);
                for (idx, step) in sol.key_steps.iter().enumerate() {
                    ui.horizontal_top(|ui| {
                        ui.label(
                            RichText::new(format!("{}.", idx + 1))
                                .size(stmt_size - 0.5)
                                .strong()
                                .color(t.amber),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(step)
                                    .size(stmt_size - 0.5)
                                    .color(t.text_primary),
                            )
                            .wrap()
                            .selectable(true),
                        );
                    });
                    ui.add_space(2.0);
                }
            }

            if !sol.edge_cases.is_empty() {
                ui.add_space(10.0);
                ui.label(
                    RichText::new("Edge Cases")
                        .strong()
                        .size(stmt_size)
                        .color(t.amber),
                );
                ui.add_space(3.0);
                for ec in &sol.edge_cases {
                    ui.horizontal_top(|ui| {
                        ui.label(RichText::new("•").size(stmt_size - 0.5).color(t.amber));
                        ui.add(
                            egui::Label::new(
                                RichText::new(ec)
                                    .size(stmt_size - 0.5)
                                    .color(t.text_primary),
                            )
                            .wrap()
                            .selectable(true),
                        );
                    });
                }
            }

            ui.add_space(12.0);
            ui.label(
                RichText::new(format!("Solution ({})", sol.lang_slug))
                    .strong()
                    .size(stmt_size)
                    .color(t.green),
            );
            ui.add_space(4.0);
            let job = syntax::highlight_code(
                &sol.code,
                &sol.lang_slug,
                (stmt_size - 0.5).max(10.5),
                t,
            );
            egui::Frame::new()
                .fill(t.bg_code_block)
                .stroke(Stroke::new(1.0_f32, t.border))
                .corner_radius(7.0)
                .inner_margin(Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    egui::ScrollArea::horizontal()
                        .id_salt("ai_code_hscroll")
                        .show(ui, |ui| {
                            ui.add(egui::Label::new(job).selectable(true));
                        });
                });
            ui.add_space(14.0);
        } else if self.ai_error.is_none() {
            ui.add_space(8.0);
            ui.label(
                RichText::new(
                    "On-demand mode (saves API quota). Click '✨ Generate Answer' above when you want Gemini to solve this problem.",
                )
                .size(stmt_size - 0.5)
                .color(t.text_muted),
            );
        }

        if let Some(code) = copy_code {
            ui.ctx().copy_text(code);
            self.set_banner("Copied AI solution", false);
        }
        if request_insert {
            self.insert_ai_solution_into_editor();
        }
        if request_generate {
            self.load_or_request_ai_solution(true);
        }
    }

    fn render_ai_check_tab(&mut self, ui: &mut egui::Ui, stmt_size: f32, t: &Theme) {
        let mut trigger_check = false;
        let mut copy_fix: Option<String> = None;
        let mut apply_fix: Option<String> = None;

        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    !self.ai_review_loading && self.active_detail.is_some(),
                    egui::Button::new(
                        RichText::new(if self.ai_review_loading {
                            "Checking..."
                        } else {
                            "🔍 Check My Code"
                        })
                        .size(11.5)
                        .color(Color32::WHITE),
                    )
                    .fill(t.accent),
                )
                .on_hover_text(
                    "Analyze your editor code (plus any latest judge error), explain mistakes & teach the topic",
                )
                .clicked()
            {
                trigger_check = true;
            }

            if let Some(rev) = self.ai_review.as_ref() {
                if !rev.suggested_fix.trim().is_empty() {
                    if ui.small_button("Copy Fix").clicked() {
                        copy_fix = Some(rev.suggested_fix.clone());
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Apply Fix → Editor")
                                    .size(11.5)
                                    .color(Color32::WHITE),
                            )
                            .fill(t.green),
                        )
                        .clicked()
                    {
                        apply_fix = Some(rev.suggested_fix.clone());
                    }
                }
            }
        });

        ui.add_space(6.0);

        if self.ai_review_loading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    RichText::new(format!(
                        "Reviewing your {} code with {}...",
                        self.selected_lang_slug, self.config.gemini_model
                    ))
                    .size(stmt_size - 0.5)
                    .color(t.accent),
                );
            });
            return;
        }

        if let Some(err) = self.ai_review_error.clone() {
            egui::Frame::new()
                .fill(Color32::from_rgba_unmultiplied(t.red.r(), t.red.g(), t.red.b(), 26))
                .stroke(Stroke::new(1.0_f32, t.red))
                .corner_radius(7.0)
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.label(RichText::new("Check Error").strong().color(t.red));
                    ui.add_space(3.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(err)
                                .size(stmt_size - 1.0)
                                .color(t.text_primary),
                        )
                        .wrap()
                        .selectable(true),
                    );
                });
            ui.add_space(6.0);
        }

        if let Some(rev) = self.ai_review.clone() {
            let v_color = if rev.is_correct { t.green } else { t.red };
            ui.horizontal_wrapped(|ui| {
                egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(
                        v_color.r(),
                        v_color.g(),
                        v_color.b(),
                        32,
                    ))
                    .corner_radius(8.0)
                    .inner_margin(Margin::symmetric(9, 3))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(&rev.verdict)
                                .strong()
                                .size(12.0)
                                .color(v_color),
                        );
                    });
                ui.label(
                    RichText::new(format!("Time: {}", rev.time_complexity))
                        .size(11.5)
                        .color(t.text_primary),
                );
                ui.label(
                    RichText::new(format!("Space: {}", rev.space_complexity))
                        .size(11.5)
                        .color(t.text_primary),
                );
                ui.label(
                    RichText::new(format!("• {} (saved to Log)", rev.model))
                        .size(11.0)
                        .color(t.text_muted),
                );
            });

            if !rev.summary.is_empty() {
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(&rev.summary)
                            .size(stmt_size)
                            .strong()
                            .color(t.text_primary),
                    )
                    .wrap()
                    .selectable(true),
                );
            }

            if !rev.mistakes.is_empty() {
                ui.add_space(10.0);
                egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(t.red.r(), t.red.g(), t.red.b(), 20))
                    .stroke(Stroke::new(1.0_f32, t.red))
                    .corner_radius(7.0)
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(
                            RichText::new("Where You Went Wrong")
                                .strong()
                                .size(stmt_size)
                                .color(t.red),
                        );
                        ui.add_space(4.0);
                        for m in &rev.mistakes {
                            ui.horizontal_top(|ui| {
                                ui.label(RichText::new("✗").color(t.red).size(stmt_size - 0.5));
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(m)
                                            .size(stmt_size - 0.5)
                                            .color(t.text_primary),
                                    )
                                    .wrap()
                                    .selectable(true),
                                );
                            });
                            ui.add_space(2.0);
                        }
                    });
            }

            if !rev.explanation.is_empty() {
                ui.add_space(10.0);
                ui.label(
                    RichText::new("Explanation")
                        .strong()
                        .size(stmt_size)
                        .color(t.accent),
                );
                ui.add_space(3.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(&rev.explanation)
                            .size(stmt_size - 0.5)
                            .color(t.text_primary),
                    )
                    .wrap()
                    .selectable(true),
                );
            }

            if !rev.topic_understanding.is_empty() {
                ui.add_space(10.0);
                egui::Frame::new()
                    .fill(t.bg_elevated)
                    .stroke(Stroke::new(1.0_f32, t.accent_secondary))
                    .corner_radius(7.0)
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(
                            RichText::new("Topic Understanding")
                                .strong()
                                .size(stmt_size)
                                .color(t.accent_secondary),
                        );
                        ui.add_space(4.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(&rev.topic_understanding)
                                    .size(stmt_size - 0.5)
                                    .color(t.text_primary),
                            )
                            .wrap()
                            .selectable(true),
                        );
                    });
            }

            if !rev.suggested_fix.trim().is_empty() {
                ui.add_space(12.0);
                ui.label(
                    RichText::new(format!("Suggested Fix ({})", rev.lang_slug))
                        .strong()
                        .size(stmt_size)
                        .color(t.green),
                );
                ui.add_space(4.0);
                let job = syntax::highlight_code(
                    &rev.suggested_fix,
                    &rev.lang_slug,
                    (stmt_size - 0.5).max(10.5),
                    t,
                );
                egui::Frame::new()
                    .fill(t.bg_code_block)
                    .stroke(Stroke::new(1.0_f32, t.border))
                    .corner_radius(7.0)
                    .inner_margin(Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        egui::ScrollArea::horizontal()
                            .id_salt("ai_fix_hscroll")
                            .show(ui, |ui| {
                                ui.add(egui::Label::new(job).selectable(true));
                            });
                    });
            }
            ui.add_space(14.0);
        } else if self.ai_review_error.is_none() {
            ui.label(
                RichText::new(
                    "Write your solution in the editor, then click '🔍 Check My Code' (here or in the editor toolbar). Gemini will spot mistakes, explain why, teach the core topic, and save the full report to your exportable Log.",
                )
                .size(stmt_size - 0.5)
                .color(t.text_muted),
            );
        }

        if let Some(code) = copy_fix {
            ui.ctx().copy_text(code);
            self.set_banner("Copied suggested fix", false);
        }
        if let Some(code) = apply_fix {
            self.code = code;
            self.dirty_draft = true;
            self.last_edit_at = Some(Instant::now());
            self.draft_status = "Fixed by AI".to_string();
            self.set_banner("Applied suggested fix to editor", false);
        }
        if trigger_check {
            self.trigger_ai_code_check();
        }
    }

    fn render_log_tab(&mut self, ui: &mut egui::Ui, stmt_size: f32, t: &Theme) {
        let mut export_fmt: Option<ExportFormat> = None;
        let mut load_code: Option<(String, String)> = None;

        ui.horizontal_wrapped(|ui| {
            let current_slug = self.selected_slug.as_deref().unwrap_or("");
            let cur_count = self
                .practice_log
                .iter()
                .filter(|e| e.slug == current_slug)
                .count();
            if ui
                .selectable_label(
                    !self.log_only_current,
                    format!("All ({})", self.practice_log.len()),
                )
                .clicked()
            {
                self.log_only_current = false;
            }
            if ui
                .selectable_label(self.log_only_current, format!("This Q ({cur_count})"))
                .clicked()
            {
                self.log_only_current = true;
            }

            ui.separator();

            if ui
                .add_enabled(!self.practice_log.is_empty(), egui::Button::new("Export .md").small())
                .on_hover_text("Export Markdown study log to ~/Downloads")
                .clicked()
            {
                export_fmt = Some(ExportFormat::Markdown);
            }
            if ui
                .add_enabled(!self.practice_log.is_empty(), egui::Button::new("Export .csv").small())
                .on_hover_text("Export CSV spreadsheet to ~/Downloads")
                .clicked()
            {
                export_fmt = Some(ExportFormat::Csv);
            }
            if ui
                .add_enabled(!self.practice_log.is_empty(), egui::Button::new("Export .json").small())
                .on_hover_text("Export raw JSON log to ~/Downloads")
                .clicked()
            {
                export_fmt = Some(ExportFormat::Json);
            }

            if !self.practice_log.is_empty() {
                let clear_lbl = if self.log_clear_armed {
                    "Confirm Clear?"
                } else {
                    "Clear"
                };
                if ui
                    .add(egui::Button::new(
                        RichText::new(clear_lbl)
                            .size(11.0)
                            .color(if self.log_clear_armed { t.red } else { t.text_muted }),
                    ).small())
                    .clicked()
                {
                    if self.log_clear_armed {
                        let _ = log::clear_log(&mut self.practice_log);
                        self.log_clear_armed = false;
                        self.set_banner("Practice log cleared", false);
                    } else {
                        self.log_clear_armed = true;
                    }
                }
            }
        });

        if let Some(p) = &self.last_export_path {
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    RichText::new(format!("Last export: {p}"))
                        .size(11.0)
                        .color(t.green),
                )
                .wrap()
                .selectable(true),
            );
        }

        ui.add_space(4.0);
        ui.label(
            RichText::new(format!(
                "Auto-logs every Run, Submit, and AI Check at {}",
                log::log_path().display()
            ))
            .size(10.5)
            .color(t.text_muted),
        );
        ui.add_space(6.0);

        let current_slug = self.selected_slug.as_deref().unwrap_or("");
        let visible: Vec<LogEntry> = self
            .practice_log
            .iter()
            .filter(|e| !self.log_only_current || e.slug == current_slug)
            .cloned()
            .collect();

        if visible.is_empty() {
            ui.label(
                RichText::new(
                    "No log entries yet. Run, Submit, or click 🔍 Check to start building your study log.",
                )
                .size(stmt_size - 0.5)
                .color(t.text_muted),
            );
        } else {
            for entry in &visible {
                let is_good = entry.status.eq_ignore_ascii_case("Accepted")
                    || entry.status.to_ascii_lowercase().starts_with("correct");
                let status_col = if is_good { t.green } else { t.red };
                let badge = match entry.event_type.as_str() {
                    "ai_check" => "CHECK",
                    "submit" => "SUBMIT",
                    _ => "RUN",
                };
                let header = format!(
                    "[{badge}] #{}. {} — {} ({})",
                    entry.question_id, entry.title, entry.status, entry.timestamp
                );
                egui::CollapsingHeader::new(RichText::new(header).size(12.0).color(status_col))
                    .id_salt(("log_entry", entry.id))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "Lang: {}  •  {}",
                                    entry.lang, entry.difficulty
                                ))
                                .size(11.0)
                                .color(t.text_muted),
                            );
                            if !entry.runtime.is_empty() || !entry.memory.is_empty() {
                                ui.label(
                                    RichText::new(format!(
                                        "•  {} / {}",
                                        entry.runtime, entry.memory
                                    ))
                                    .size(11.0)
                                    .color(t.text_muted),
                                );
                            }
                            if ui.small_button("Load into Editor").clicked() {
                                load_code = Some((entry.lang.clone(), entry.code.clone()));
                            }
                        });

                        if !entry.error_detail.trim().is_empty() {
                            code_box(ui, "Error / Mistakes", &entry.error_detail, t.red, t, stmt_size);
                        }
                        if !entry.ai_explanation.trim().is_empty() {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("Explanation")
                                    .strong()
                                    .size(11.5)
                                    .color(t.accent),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&entry.ai_explanation)
                                        .size(stmt_size - 1.0)
                                        .color(t.text_primary),
                                )
                                .wrap()
                                .selectable(true),
                            );
                        }
                        if !entry.topic_understanding.trim().is_empty() {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("Topic Understanding")
                                    .strong()
                                    .size(11.5)
                                    .color(t.accent_secondary),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&entry.topic_understanding)
                                        .size(stmt_size - 1.0)
                                        .color(t.text_primary),
                                )
                                .wrap()
                                .selectable(true),
                            );
                        }
                        code_box(ui, "Code Written", &entry.code, t.text_primary, t, stmt_size);
                        if !entry.suggested_fix.trim().is_empty() {
                            code_box(
                                ui,
                                "Suggested Fix",
                                &entry.suggested_fix,
                                t.green,
                                t,
                                stmt_size,
                            );
                        }
                    });
                ui.add_space(3.0);
            }
        }

        if let Some(fmt) = export_fmt {
            self.export_practice_log(fmt);
        }
        if let Some((lang, code)) = load_code {
            self.selected_lang_slug = lang;
            self.code = code;
            self.dirty_draft = true;
            self.last_edit_at = Some(Instant::now());
            self.draft_status = "From Log".to_string();
            self.set_banner("Loaded logged code into editor", false);
        }
    }

    fn render_shortcuts_modal(&mut self, ctx: &egui::Context, t: &Theme) {
        if !self.show_shortcuts {
            return;
        }
        let mut open = self.show_shortcuts;
        let mut close_btn = false;
        egui::Window::new("Keyboard Shortcuts")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(420.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                let rows = [
                    ("Ctrl + Shift + P", "Open Command Palette"),
                    ("Ctrl + Enter", "Run testcases on LeetCode"),
                    ("Ctrl + Shift + Enter", "Submit solution to LeetCode"),
                    ("F5", "Run active Python file locally"),
                    ("Ctrl + K", "Search Question Bank"),
                    ("Ctrl + B", "Toggle Question Bank"),
                    ("Ctrl + `", "Open Integrated Terminal"),
                    ("Ctrl + S", "Save draft & notes"),
                    ("Tab / Shift + Tab", "Indent / dedent selected block"),
                    ("Alt + Up / Down", "Move line or selected block"),
                    ("Ctrl + /", "Toggle line comment (# or //)"),
                    ("Ctrl + D", "Duplicate line or selected block"),
                    ("Ctrl + Shift + K", "Delete line or selected block"),
                    ("Enter", "Smart auto-indent (+4 after : or {, expands {})"),
                    ("Backspace", "Smart dedent (4 spaces) & delete empty pairs"),
                    ("( [ { \" '", "Auto-close or wrap selected text"),
                    ("Ctrl + Scroll", "Zoom ONLY the hovered panel"),
                    ("Ctrl + 0", "Reset hovered panel zoom"),
                    ("Esc", "Close palette / zoom / modal"),
                ];
                egui::Grid::new("shortcuts_grid")
                    .striped(true)
                    .spacing([20.0, 6.0])
                    .show(ui, |ui| {
                        for (k, desc) in rows {
                            ui.label(
                                RichText::new(k)
                                    .font(FontId::new(12.0, FontFamily::Monospace))
                                    .color(t.accent),
                            );
                            ui.label(RichText::new(desc).size(12.0).color(t.text_primary));
                            ui.end_row();
                        }
                    });
                ui.add_space(10.0);
                if ui.button("Close").clicked() {
                    close_btn = true;
                }
            });
        self.show_shortcuts = open && !close_btn;
    }
}

impl eframe::App for AdiCodeApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // Transparent clear so Hyprland/Omarchy blur shines through when opacity < 1.0
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_messages(ctx);

        if self.theme_dirty {
            let base = theme::get_theme(&self.config.theme_id);
            theme::apply_theme(ctx, base, self.config.opacity);
            self.theme_dirty = false;
        }

        self.handle_per_pane_zoom(ctx);
        self.handle_shortcuts(ctx);

        if self.dirty_draft {
            if let Some(ts) = self.last_edit_at {
                if ts.elapsed() >= Duration::from_millis(700) {
                    self.flush_draft();
                }
            }
        }
        if self.note_dirty {
            if let Some(ts) = self.note_last_edit {
                if ts.elapsed() >= Duration::from_millis(900) {
                    self.flush_note();
                }
            }
        }

        if self.loading_problems
            || self.loading_detail
            || self.judging
            || self.checking_auth
            || self.term_running
            || self.ai_loading
            || self.ai_review_loading
            || !self.image_loading.is_empty()
        {
            ctx.request_repaint_after(Duration::from_millis(120));
        } else if self.timer_running {
            ctx.request_repaint_after(Duration::from_millis(500));
        } else {
            // Keep the Wayland/Hyprland event loop responsive to xdg_wm_base.ping checks
            // with near-zero CPU overhead.
            ctx.request_repaint_after(Duration::from_millis(1000));
        }

        let t = self.current_theme();
        self.render_status_bar(ctx, &t);
        self.render_top_bar(ctx, &t);
        self.render_question_bank(ctx, &t);
        self.render_problem_pane(ctx, &t);
        self.render_editor_and_results(ctx, &t);
        self.render_zoom_modal(ctx);
        self.render_auth_modal(ctx, &t);
        self.render_command_palette(ctx, &t);
        self.render_shortcuts_modal(ctx, &t);

        self.reset_layout_requested = false;
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.flush_draft();
        self.flush_note();
        let _ = config::save_config(&self.config);
    }
}

fn build_layout_job(spans: &[RichSpan], font_size: f32, t: &Theme) -> LayoutJob {
    let mut job = LayoutJob::default();
    for s in spans {
        let fmt = if s.code {
            TextFormat {
                font_id: FontId::new((font_size - 0.5).max(9.5), FontFamily::Monospace),
                color: t.text_code,
                background: t.bg_code_inline,
                ..Default::default()
            }
        } else {
            TextFormat {
                font_id: FontId::new(font_size, FontFamily::Proportional),
                color: if s.bold { t.accent } else { t.text_primary },
                italics: s.italic,
                ..Default::default()
            }
        };
        job.append(&s.text, 0.0, fmt);
    }
    job
}

fn build_example_block_job(text: &str, font_size: f32, t: &Theme) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mono = FontId::new(font_size, FontFamily::Monospace);

    let key_fmt = TextFormat {
        font_id: mono.clone(),
        color: t.amber,
        ..Default::default()
    };
    let val_fmt = TextFormat {
        font_id: mono,
        color: t.text_primary,
        ..Default::default()
    };

    for (line_idx, line) in text.lines().enumerate() {
        if line_idx > 0 {
            job.append("\n", 0.0, val_fmt.clone());
        }
        let mut matched_prefix = false;
        for prefix in ["Input:", "Output:", "Explanation:", "Follow-up:", "Note:"] {
            if let Some(rest) = line.strip_prefix(prefix) {
                job.append(prefix, 0.0, key_fmt.clone());
                job.append(rest, 0.0, val_fmt.clone());
                matched_prefix = true;
                break;
            }
        }
        if !matched_prefix {
            job.append(line, 0.0, val_fmt.clone());
        }
    }
    job
}

fn stat_pill(ui: &mut egui::Ui, label: &str, color: Color32, font_size: f32) {
    egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            34,
        ))
        .stroke(Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 110),
        ))
        .corner_radius(6.0)
        .inner_margin(Margin::symmetric(6, 1))
        .show(ui, |ui| {
            ui.label(
                RichText::new(label)
                    .size(font_size)
                    .strong()
                    .color(color),
            );
        });
}

fn format_judge_error_detail(jr: &JudgeResult) -> String {
    let mut parts = Vec::new();
    parts.push(format!("Status: {}", jr.status_msg));
    if let (Some(ok), Some(tot)) = (jr.total_correct, jr.total_testcases) {
        parts.push(format!("Passed: {ok}/{tot}"));
    }
    if let Some(err) = jr.full_compile_error.as_ref().or(jr.compile_error.as_ref()) {
        parts.push(format!("Compile Error:\n{err}"));
    }
    if let Some(err) = jr.full_runtime_error.as_ref().or(jr.runtime_error.as_ref()) {
        parts.push(format!("Runtime Error:\n{err}"));
    }
    if let Some(tc) = &jr.last_testcase {
        parts.push(format!("Input:\n{tc}"));
    }
    if let Some(out) = &jr.code_output {
        parts.push(format!("Your Output:\n{out}"));
    }
    if let Some(exp) = &jr.expected_output {
        parts.push(format!("Expected Output:\n{exp}"));
    }
    if jr.last_testcase.is_none() && !jr.code_answer.is_empty() {
        parts.push(format!("Outputs: {:?}", jr.code_answer));
        if !jr.expected_code_answer.is_empty() {
            parts.push(format!("Expected: {:?}", jr.expected_code_answer));
        }
    }
    parts.join("\n")
}

fn code_box(
    ui: &mut egui::Ui,
    label: &str,
    value: &str,
    color: Color32,
    t: &Theme,
    font_size: f32,
) {
    ui.add_space(3.0);
    ui.label(RichText::new(label).size(11.0).color(t.text_muted));
    egui::Frame::new()
        .fill(t.bg_editor)
        .corner_radius(5.0)
        .inner_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.add(
                egui::Label::new(
                    RichText::new(value)
                        .font(FontId::new((font_size - 0.5).max(9.5), FontFamily::Monospace))
                        .color(color),
                )
                .wrap()
                .selectable(true),
            );
        });
}


