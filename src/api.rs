//! LeetCode GraphQL and REST API client for ADI Code.
//!
//! All requests run on background threads from the UI so rendering never blocks.

use crate::html::html_to_text;
use crate::models::{
    AppConfig, CodeSnippet, DailyChallenge, Difficulty, JudgeResult, ProblemDetail, ProblemStatus,
    ProblemSummary, SubmissionItem, UserProfile,
};
use reqwest::blocking::Client;
use reqwest::header::{HeaderMap, HeaderValue, CONTENT_TYPE, COOKIE, ORIGIN, REFERER, USER_AGENT};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const DEFAULT_UA: &str =
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

fn base_url(cfg: &AppConfig) -> String {
    cfg.site.trim_end_matches('/').to_string()
}

fn build_client() -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_secs(25))
        .gzip(true)
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {e}"))
}

fn build_headers(cfg: &AppConfig, referer_path: &str) -> Result<HeaderMap, String> {
    let base = base_url(cfg);
    let mut headers = HeaderMap::new();
    headers.insert(USER_AGENT, HeaderValue::from_static(DEFAULT_UA));
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));

    let origin = HeaderValue::from_str(&base).map_err(|e| format!("Invalid site URL: {e}"))?;
    headers.insert(ORIGIN, origin);

    let referer = format!("{base}{referer_path}");
    let referer_val =
        HeaderValue::from_str(&referer).map_err(|e| format!("Invalid referer URL: {e}"))?;
    headers.insert(REFERER, referer_val);

    if cfg.has_auth() {
        let cookie_str = format!(
            "LEETCODE_SESSION={}; csrftoken={}",
            cfg.leetcode_session.trim(),
            cfg.csrf_token.trim()
        );
        let cookie_val =
            HeaderValue::from_str(&cookie_str).map_err(|e| format!("Invalid cookie header: {e}"))?;
        headers.insert(COOKIE, cookie_val);

        let csrf_val = HeaderValue::from_str(cfg.csrf_token.trim())
            .map_err(|e| format!("Invalid csrftoken header: {e}"))?;
        headers.insert("x-csrftoken", csrf_val);
    }

    Ok(headers)
}

fn graphql_post(cfg: &AppConfig, referer_path: &str, body: Value) -> Result<Value, String> {
    let client = build_client()?;
    let url = format!("{}/graphql/", base_url(cfg));
    let headers = build_headers(cfg, referer_path)?;

    let resp = client
        .post(&url)
        .headers(headers)
        .json(&body)
        .send()
        .map_err(|e| format!("Network error: {e}"))?;

    let status = resp.status();
    let text = resp
        .text()
        .map_err(|e| format!("Failed reading response: {e}"))?;

    if !status.is_success() {
        return Err(format!(
            "LeetCode returned HTTP {} — {}",
            status.as_u16(),
            truncate(&text, 220)
        ));
    }

    let val: Value = serde_json::from_str(&text)
        .map_err(|e| format!("Invalid JSON from LeetCode ({e}): {}", truncate(&text, 180)))?;

    if let Some(errors) = val.get("errors").and_then(|e| e.as_array()) {
        if !errors.is_empty() {
            let msg = errors[0]
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("GraphQL error");
            return Err(format!("LeetCode GraphQL error: {msg}"));
        }
    }

    Ok(val)
}

pub fn verify_auth(cfg: &AppConfig) -> Result<UserProfile, String> {
    let query = json!({
        "query": r#"
            query globalData {
                userStatus {
                    username
                    isSignedIn
                    isPremium
                }
            }
        "#
    });

    let val = graphql_post(cfg, "/problemset/", query)?;
    let us = &val["data"]["userStatus"];
    let is_signed_in = us["isSignedIn"].as_bool().unwrap_or(false);
    let username = us["username"].as_str().unwrap_or("").to_string();
    let is_premium = us["isPremium"].as_bool().unwrap_or(false);

    let mut profile = UserProfile {
        username: username.clone(),
        is_signed_in,
        is_premium,
        solved_total: None,
        solved_easy: None,
        solved_medium: None,
        solved_hard: None,
    };

    if is_signed_in && !username.is_empty() {
        let stats_query = json!({
            "query": r#"
                query userStats($username: String!) {
                    matchedUser(username: $username) {
                        submitStatsGlobal {
                            acSubmissionNum {
                                difficulty
                                count
                            }
                        }
                    }
                }
            "#,
            "variables": { "username": username }
        });

        if let Ok(stats_val) = graphql_post(cfg, "/problemset/", stats_query) {
            if let Some(arr) = stats_val["data"]["matchedUser"]["submitStatsGlobal"]
                ["acSubmissionNum"]
                .as_array()
            {
                for item in arr {
                    let count = item["count"].as_i64().unwrap_or(0);
                    match item["difficulty"].as_str().unwrap_or("") {
                        "All" => profile.solved_total = Some(count),
                        "Easy" => profile.solved_easy = Some(count),
                        "Medium" => profile.solved_medium = Some(count),
                        "Hard" => profile.solved_hard = Some(count),
                        _ => {}
                    }
                }
            }
        }
    }

    Ok(profile)
}

/// Fetches the entire question bank in a single fast REST request.
pub fn fetch_all_problems(cfg: &AppConfig) -> Result<Vec<ProblemSummary>, String> {
    let client = build_client()?;
    let url = format!("{}/api/problems/all/", base_url(cfg));
    let headers = build_headers(cfg, "/problemset/")?;

    let resp = client
        .get(&url)
        .headers(headers)
        .send()
        .map_err(|e| format!("Network error fetching problems: {e}"))?;

    let status = resp.status();
    let text = resp
        .text()
        .map_err(|e| format!("Failed reading problems response: {e}"))?;

    if !status.is_success() {
        return Err(format!(
            "Failed to load problem bank: HTTP {} — {}",
            status.as_u16(),
            truncate(&text, 220)
        ));
    }

    let val: Value = serde_json::from_str(&text)
        .map_err(|e| format!("Invalid JSON in problem list ({e})"))?;

    let pairs = val["stat_status_pairs"]
        .as_array()
        .ok_or_else(|| "Unexpected problem list format from LeetCode".to_string())?;

    let mut problems = Vec::with_capacity(pairs.len());
    for pair in pairs {
        let stat = &pair["stat"];
        let frontend_id = stat["frontend_question_id"]
            .as_u64()
            .map(|n| n.to_string())
            .or_else(|| stat["frontend_question_id"].as_str().map(|s| s.to_string()))
            .unwrap_or_default();
        let title = stat["question__title"].as_str().unwrap_or("").to_string();
        let title_slug = stat["question__title_slug"]
            .as_str()
            .unwrap_or("")
            .to_string();
        if title_slug.is_empty() {
            continue;
        }
        let total_acs = stat["total_acs"].as_f64().unwrap_or(0.0);
        let total_sub = stat["total_submitted"].as_f64().unwrap_or(1.0).max(1.0);
        let ac_rate = (total_acs / total_sub) * 100.0;

        let difficulty = match pair["difficulty"]["level"].as_u64().unwrap_or(2) {
            1 => Difficulty::Easy,
            3 => Difficulty::Hard,
            _ => Difficulty::Medium,
        };
        let paid_only = pair["paid_only"].as_bool().unwrap_or(false);
        let status = ProblemStatus::from_api(pair["status"].as_str());

        problems.push(ProblemSummary {
            frontend_id,
            title,
            title_slug,
            difficulty,
            ac_rate,
            paid_only,
            status,
            topic_tags: Vec::new(),
        });
    }

    problems.sort_by_key(|p| p.frontend_id.parse::<u64>().unwrap_or(u64::MAX));
    Ok(problems)
}

pub fn fetch_problem_detail(cfg: &AppConfig, slug: &str) -> Result<ProblemDetail, String> {
    let query = json!({
        "query": r#"
            query questionData($titleSlug: String!) {
                question(titleSlug: $titleSlug) {
                    questionId
                    questionFrontendId
                    title
                    titleSlug
                    difficulty
                    content
                    likes
                    dislikes
                    isPaidOnly
                    stats
                    sampleTestCase
                    exampleTestcases
                    hints
                    topicTags {
                        name
                    }
                    codeSnippets {
                        lang
                        langSlug
                        code
                    }
                }
            }
        "#,
        "variables": { "titleSlug": slug }
    });

    let referer = format!("/problems/{slug}/");
    let val = graphql_post(cfg, &referer, query)?;
    let q = &val["data"]["question"];

    if q.is_null() {
        return Err(format!("Problem '{slug}' not found."));
    }

    let content_html = q["content"].as_str().unwrap_or("").to_string();
    let content_text = if content_html.is_empty() {
        if q["isPaidOnly"].as_bool().unwrap_or(false) {
            "This is a LeetCode Premium problem. Unlock it on leetcode.com to view the statement."
                .to_string()
        } else {
            "No problem statement available.".to_string()
        }
    } else {
        html_to_text(&content_html)
    };

    let ac_rate = q["stats"]
        .as_str()
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .and_then(|v| {
            v["acRate"]
                .as_str()
                .and_then(|r| r.trim_end_matches('%').parse::<f64>().ok())
        })
        .unwrap_or(0.0);

    let topic_tags = q["topicTags"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|t| t["name"].as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();

    let hints = q["hints"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|h| h.as_str().map(html_to_text))
                .collect()
        })
        .unwrap_or_default();

    let code_snippets = q["codeSnippets"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|s| CodeSnippet {
                    lang: s["lang"].as_str().unwrap_or("").to_string(),
                    lang_slug: s["langSlug"].as_str().unwrap_or("").to_string(),
                    code: s["code"].as_str().unwrap_or("").to_string(),
                })
                .collect()
        })
        .unwrap_or_default();

    let sample_test_case = q["sampleTestCase"].as_str().unwrap_or("").to_string();
    let example_testcases = q["exampleTestcases"]
        .as_str()
        .unwrap_or(&sample_test_case)
        .to_string();

    Ok(ProblemDetail {
        question_id: q["questionId"].as_str().unwrap_or("").to_string(),
        frontend_id: q["questionFrontendId"].as_str().unwrap_or("").to_string(),
        title: q["title"].as_str().unwrap_or(slug).to_string(),
        title_slug: q["titleSlug"].as_str().unwrap_or(slug).to_string(),
        difficulty: Difficulty::from_str(q["difficulty"].as_str().unwrap_or("Medium")),
        content_html,
        content_text,
        likes: q["likes"].as_i64().unwrap_or(0),
        dislikes: q["dislikes"].as_i64().unwrap_or(0),
        ac_rate,
        sample_test_case,
        example_testcases,
        topic_tags,
        hints,
        code_snippets,
        is_paid_only: q["isPaidOnly"].as_bool().unwrap_or(false),
    })
}

pub fn run_code(
    cfg: &AppConfig,
    slug: &str,
    question_id: &str,
    lang_slug: &str,
    typed_code: &str,
    data_input: &str,
) -> Result<JudgeResult, String> {
    if !cfg.has_auth() {
        return Err("Please add your LeetCode cookies first (click Auth).".to_string());
    }

    let started = Instant::now();
    let client = build_client()?;
    let referer = format!("/problems/{slug}/");
    let headers = build_headers(cfg, &referer)?;
    let url = format!("{}/problems/{slug}/interpret_solution/", base_url(cfg));

    let payload = json!({
        "lang": lang_slug,
        "question_id": question_id,
        "typed_code": typed_code,
        "data_input": data_input,
    });

    let resp = client
        .post(&url)
        .headers(headers)
        .json(&payload)
        .send()
        .map_err(|e| format!("Network error running code: {e}"))?;

    let status = resp.status();
    let text = resp
        .text()
        .map_err(|e| format!("Failed reading run response: {e}"))?;

    if !status.is_success() {
        return Err(format!(
            "Run failed (HTTP {}): {}",
            status.as_u16(),
            truncate(&text, 240)
        ));
    }

    let val: Value = serde_json::from_str(&text)
        .map_err(|e| format!("Invalid run response JSON ({e}): {}", truncate(&text, 200)))?;

    let interpret_id = val["interpret_id"]
        .as_str()
        .ok_or_else(|| format!("No interpret_id returned: {}", truncate(&text, 200)))?;

    poll_check(cfg, &referer, interpret_id, false, started)
}

pub fn submit_code(
    cfg: &AppConfig,
    slug: &str,
    question_id: &str,
    lang_slug: &str,
    typed_code: &str,
) -> Result<JudgeResult, String> {
    if !cfg.has_auth() {
        return Err("Please add your LeetCode cookies first (click Auth).".to_string());
    }

    let started = Instant::now();
    let client = build_client()?;
    let referer = format!("/problems/{slug}/");
    let headers = build_headers(cfg, &referer)?;
    let url = format!("{}/problems/{slug}/submit/", base_url(cfg));

    let payload = json!({
        "lang": lang_slug,
        "question_id": question_id,
        "typed_code": typed_code,
    });

    let resp = client
        .post(&url)
        .headers(headers)
        .json(&payload)
        .send()
        .map_err(|e| format!("Network error submitting code: {e}"))?;

    let status = resp.status();
    let text = resp
        .text()
        .map_err(|e| format!("Failed reading submit response: {e}"))?;

    if !status.is_success() {
        return Err(format!(
            "Submit failed (HTTP {}): {}",
            status.as_u16(),
            truncate(&text, 240)
        ));
    }

    let val: Value = serde_json::from_str(&text)
        .map_err(|e| format!("Invalid submit response JSON ({e}): {}", truncate(&text, 200)))?;

    let submission_id = val["submission_id"]
        .as_i64()
        .map(|n| n.to_string())
        .or_else(|| val["submission_id"].as_str().map(|s| s.to_string()))
        .ok_or_else(|| format!("No submission_id returned: {}", truncate(&text, 200)))?;

    poll_check(cfg, &referer, &submission_id, true, started)
}

fn poll_check(
    cfg: &AppConfig,
    referer: &str,
    id: &str,
    is_submit: bool,
    started: Instant,
) -> Result<JudgeResult, String> {
    let client = build_client()?;
    let url = format!("{}/submissions/detail/{id}/check/", base_url(cfg));
    let timeout = if is_submit {
        Duration::from_secs(60)
    } else {
        Duration::from_secs(40)
    };

    loop {
        if started.elapsed() > timeout {
            return Err("Timed out waiting for LeetCode judge result.".to_string());
        }

        std::thread::sleep(Duration::from_millis(650));

        let headers = build_headers(cfg, referer)?;
        let resp = client
            .get(&url)
            .headers(headers)
            .send()
            .map_err(|e| format!("Polling error: {e}"))?;

        let status = resp.status();
        let text = resp
            .text()
            .map_err(|e| format!("Failed reading poll response: {e}"))?;

        if !status.is_success() {
            return Err(format!(
                "Judge check HTTP {}: {}",
                status.as_u16(),
                truncate(&text, 200)
            ));
        }

        let val: Value = serde_json::from_str(&text)
            .map_err(|e| format!("Invalid judge JSON ({e}): {}", truncate(&text, 200)))?;

        let state = val["state"].as_str().unwrap_or("").to_string();
        if state == "SUCCESS" || state == "FAILURE" {
            let code_answer = json_string_array(&val["code_answer"]);
            let expected_code_answer = json_string_array(&val["expected_code_answer"]);
            let std_output_list = json_string_array(&val["std_output_list"]);

            return Ok(JudgeResult {
                is_submit,
                state,
                status_msg: val["status_msg"]
                    .as_str()
                    .unwrap_or(if is_submit { "Completed" } else { "Finished" })
                    .to_string(),
                status_code: val["status_code"].as_i64(),
                run_success: val["run_success"].as_bool(),
                status_runtime: val["status_runtime"].as_str().map(|s| s.to_string()),
                runtime_percentile: val["runtime_percentile"].as_f64(),
                status_memory: val["status_memory"].as_str().map(|s| s.to_string()),
                memory_percentile: val["memory_percentile"].as_f64(),
                total_correct: val["total_correct"].as_i64(),
                total_testcases: val["total_testcases"].as_i64(),
                compile_error: val["compile_error"].as_str().map(|s| s.to_string()),
                full_compile_error: val["full_compile_error"].as_str().map(|s| s.to_string()),
                runtime_error: val["runtime_error"].as_str().map(|s| s.to_string()),
                full_runtime_error: val["full_runtime_error"].as_str().map(|s| s.to_string()),
                code_answer,
                expected_code_answer,
                std_output_list,
                last_testcase: val["last_testcase"].as_str().map(|s| s.to_string()),
                expected_output: val["expected_output"].as_str().map(|s| s.to_string()),
                code_output: val["code_output"].as_str().map(|s| s.to_string()),
                compare_result: val["compare_result"].as_str().map(|s| s.to_string()),
                elapsed_ms: started.elapsed().as_millis(),
            });
        }
    }
}

pub fn fetch_submissions(cfg: &AppConfig, slug: &str) -> Result<Vec<SubmissionItem>, String> {
    if !cfg.has_auth() {
        return Ok(Vec::new());
    }

    let query = json!({
        "query": r#"
            query submissionList($offset: Int!, $limit: Int!, $questionSlug: String!) {
                submissionList(offset: $offset, limit: $limit, questionSlug: $questionSlug) {
                    submissions {
                        id
                        statusDisplay
                        lang
                        runtime
                        memory
                        timestamp
                    }
                }
            }
        "#,
        "variables": {
            "offset": 0,
            "limit": 20,
            "questionSlug": slug
        }
    });

    let referer = format!("/problems/{slug}/submissions/");
    let val = graphql_post(cfg, &referer, query)?;
    let list = val["data"]["submissionList"]["submissions"].as_array();

    let mut out = Vec::new();
    if let Some(arr) = list {
        for item in arr {
            out.push(SubmissionItem {
                id: item["id"].as_str().unwrap_or("").to_string(),
                status_display: item["statusDisplay"].as_str().unwrap_or("").to_string(),
                lang: item["lang"].as_str().unwrap_or("").to_string(),
                runtime: item["runtime"].as_str().unwrap_or("-").to_string(),
                memory: item["memory"].as_str().unwrap_or("-").to_string(),
                timestamp: item["timestamp"].as_str().unwrap_or("").to_string(),
            });
        }
    }
    Ok(out)
}

/// Fetches today's LeetCode Daily Coding Challenge metadata.
pub fn fetch_daily_challenge(cfg: &AppConfig) -> Result<DailyChallenge, String> {
    let query = json!({
        "query": r#"
            query questionOfToday {
                activeDailyCodingChallengeQuestion {
                    date
                    question {
                        questionFrontendId
                        title
                        titleSlug
                        difficulty
                    }
                }
            }
        "#
    });

    let val = graphql_post(cfg, "/problemset/", query)?;
    let d = &val["data"]["activeDailyCodingChallengeQuestion"];
    let q = &d["question"];
    let slug = q["titleSlug"].as_str().unwrap_or("").to_string();
    if slug.is_empty() {
        return Err("Daily challenge unavailable.".to_string());
    }
    Ok(DailyChallenge {
        date: d["date"].as_str().unwrap_or("").to_string(),
        frontend_id: q["questionFrontendId"].as_str().unwrap_or("").to_string(),
        title: q["title"].as_str().unwrap_or("").to_string(),
        title_slug: slug,
        difficulty: Difficulty::from_str(q["difficulty"].as_str().unwrap_or("Medium")),
    })
}

fn json_string_array(v: &Value) -> Vec<String> {
    match v {
        Value::Array(arr) => arr
            .iter()
            .map(|item| match item {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            })
            .collect(),
        _ => Vec::new(),
    }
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
