//! Semantic, interactive live syntax highlighter for `egui::TextEdit::layouter`.
//!
//! Features:
//! - Deterministic per-variable coloring so variables pop visually and stay consistent.
//! - Function parameter detection (`syn_param`), types/classes (`syn_type`), properties (`syn_property`),
//!   and operators (`syn_operator`).
//! - Rainbow brackets by nesting depth + active matching-bracket pair highlighting.
//! - Active identifier occurrence highlighting across the whole buffer.
//! - Python f-string `{expr}` interpolation highlighting.
//! - Comfortable, consistent `line_height` shared with the line-number gutter.

use crate::theme::Theme;
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{Color32, FontFamily, FontId, Stroke};
use std::collections::HashSet;

const PY_KEYWORDS: &[&str] = &[
    "def", "class", "return", "if", "elif", "else", "for", "while", "break", "continue", "pass",
    "import", "from", "as", "try", "except", "finally", "raise", "with", "yield", "lambda", "and",
    "or", "not", "in", "is", "True", "False", "None", "global", "nonlocal", "assert", "del",
    "async", "await", "match", "case",
];

const PY_BUILTINS: &[&str] = &[
    "len", "range", "enumerate", "zip", "map", "filter", "sorted", "reversed", "sum", "min", "max",
    "abs", "pow", "round", "int", "float", "str", "bool", "list", "dict", "set", "tuple", "print",
    "input", "isinstance", "any", "all", "ord", "chr", "bin", "hex", "divmod", "self", "cls",
    "List", "Dict", "Set", "Tuple", "Optional", "Union", "Any", "deque", "Counter", "defaultdict",
    "heapq", "bisect", "math", "inf", "lru_cache", "cache",
];

const C_KEYWORDS: &[&str] = &[
    "fn", "let", "mut", "pub", "struct", "enum", "impl", "trait", "match", "use", "mod", "const",
    "static", "return", "if", "else", "for", "while", "loop", "break", "continue", "true", "false",
    "int", "long", "double", "float", "char", "void", "bool", "string", "auto", "class", "public",
    "private", "protected", "new", "function", "var", "async", "await", "null", "nullptr",
    "vector", "unordered_map", "unordered_set", "map", "set", "pair", "sizeof", "typedef",
];

/// Consistent line height shared between code editor and line-number gutter.
pub fn code_line_height(font_size: f32) -> f32 {
    (font_size * 1.48).round().max(font_size + 4.0)
}

/// Deterministic color index (FNV-1a) for a variable name so it stays identical everywhere.
pub fn variable_color_index(name: &str) -> usize {
    let mut hash: u32 = 2_166_136_261;
    for b in name.bytes() {
        hash ^= b as u32;
        hash = hash.wrapping_mul(16_777_619);
    }
    (hash as usize) % 5
}

pub fn variable_color(name: &str, theme: &Theme) -> Color32 {
    theme.syn_vars[variable_color_index(name)]
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_pascal_type(word: &str) -> bool {
    let mut chars = word.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_uppercase() {
        return false;
    }
    // Avoid treating SCREAMING_CONSTANTS (like MAX_INT) as types.
    word.chars().any(|c| c.is_ascii_lowercase())
}

fn char_to_byte_offset(code: &str, char_idx: usize) -> usize {
    code.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(code.len())
}

/// Returns the identifier token directly under or touching `char_idx`.
pub fn word_at_char_index(code: &str, char_idx: usize) -> Option<&str> {
    let bytes = code.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let pos = char_to_byte_offset(code, char_idx).min(bytes.len());
    let anchor = if pos < bytes.len() && is_ident_byte(bytes[pos]) {
        pos
    } else if pos > 0 && is_ident_byte(bytes[pos - 1]) {
        pos - 1
    } else {
        return None;
    };
    let mut start = anchor;
    while start > 0 && is_ident_byte(bytes[start - 1]) {
        start -= 1;
    }
    let mut end = anchor;
    while end < bytes.len() && is_ident_byte(bytes[end]) {
        end += 1;
    }
    let word = &code[start..end];
    if word.as_bytes()[0].is_ascii_digit() {
        None
    } else {
        Some(word)
    }
}

/// Counts whole-word occurrences of `ident` inside `code` (used for live HUD pill).
pub fn count_identifier_occurrences(code: &str, ident: &str) -> usize {
    if ident.is_empty() {
        return 0;
    }
    let bytes = code.as_bytes();
    let n = bytes.len();
    let mut i = 0;
    let mut count = 0;
    while i < n {
        if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let start = i;
            while i < n && is_ident_byte(bytes[i]) {
                i += 1;
            }
            if &code[start..i] == ident {
                count += 1;
            }
        } else {
            let c = code[i..].chars().next().unwrap();
            i += c.len_utf8();
        }
    }
    count
}

/// Counts distinct non-keyword variable identifiers in `code`.
pub fn count_unique_vars(code: &str, lang_slug: &str) -> usize {
    let is_py = lang_slug.starts_with("python");
    let bytes = code.as_bytes();
    let n = bytes.len();
    let mut i = 0;
    let mut vars = HashSet::new();
    while i < n {
        let ch = bytes[i];
        if (is_py && ch == b'#') || (!is_py && ch == b'/' && i + 1 < n && bytes[i + 1] == b'/') {
            while i < n && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if ch == b'"' || ch == b'\'' {
            let q = ch;
            i += 1;
            while i < n && bytes[i] != q && bytes[i] != b'\n' {
                if bytes[i] == b'\\' && i + 1 < n {
                    i += 2;
                } else {
                    i += 1;
                }
            }
            if i < n {
                i += 1;
            }
            continue;
        }
        if ch.is_ascii_alphabetic() || ch == b'_' {
            let start = i;
            while i < n && is_ident_byte(bytes[i]) {
                i += 1;
            }
            let word = &code[start..i];
            let next_is_paren = i < n && bytes[i] == b'(';
            let is_kw = (is_py && PY_KEYWORDS.contains(&word))
                || (!is_py && C_KEYWORDS.contains(&word));
            let is_bi = is_py && PY_BUILTINS.contains(&word);
            if !is_kw && !is_bi && !next_is_paren && !is_pascal_type(word) {
                vars.insert(word);
            }
        } else {
            let c = code[i..].chars().next().unwrap();
            i += c.len_utf8();
        }
    }
    vars.len()
}

/// Finds the byte offsets of the bracket pair touching `char_idx`, if any.
pub fn find_matching_bracket(code: &str, char_idx: usize) -> Option<(usize, usize)> {
    let bytes = code.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let pos = char_to_byte_offset(code, char_idx).min(bytes.len());
    let candidate = if pos < bytes.len() && matches!(bytes[pos], b'(' | b')' | b'[' | b']' | b'{' | b'}') {
        pos
    } else if pos > 0 && matches!(bytes[pos - 1], b'(' | b')' | b'[' | b']' | b'{' | b'}') {
        pos - 1
    } else {
        return None;
    };

    let ch = bytes[candidate];
    let (target, forward) = match ch {
        b'(' => (b')', true),
        b'[' => (b']', true),
        b'{' => (b'}', true),
        b')' => (b'(', false),
        b']' => (b'[', false),
        b'}' => (b'{', false),
        _ => return None,
    };

    let mut depth = 0i32;
    if forward {
        for (idx, &b) in bytes.iter().enumerate().skip(candidate) {
            if b == ch {
                depth += 1;
            } else if b == target {
                depth -= 1;
                if depth == 0 {
                    return Some((candidate, idx));
                }
            }
        }
    } else {
        for idx in (0..=candidate).rev() {
            let b = bytes[idx];
            if b == ch {
                depth += 1;
            } else if b == target {
                depth -= 1;
                if depth == 0 {
                    return Some((idx, candidate));
                }
            }
        }
    }
    None
}

/// Extracts parameter names from Python `def foo(a: int, b=1):` signatures.
pub fn extract_param_names(code: &str, is_py: bool) -> HashSet<String> {
    let mut params = HashSet::new();
    if !is_py {
        return params;
    }
    for line in code.lines() {
        let trimmed = line.trim_start();
        let Some(rest) = trimmed
            .strip_prefix("def ")
            .or_else(|| trimmed.strip_prefix("async def "))
        else {
            continue;
        };
        let Some(open) = rest.find('(') else {
            continue;
        };
        let Some(close) = rest[open + 1..].find(')') else {
            continue;
        };
        let inside = &rest[open + 1..open + 1 + close];
        let mut bracket_depth = 0i32;
        let mut part = String::new();
        for ch in inside.chars().chain(std::iter::once(',')) {
            match ch {
                '[' | '(' | '{' => {
                    bracket_depth += 1;
                    part.push(ch);
                }
                ']' | ')' | '}' => {
                    bracket_depth -= 1;
                    part.push(ch);
                }
                ',' if bracket_depth == 0 => {
                    let name = part
                        .trim()
                        .trim_start_matches('*')
                        .split(':')
                        .next()
                        .unwrap_or("")
                        .split('=')
                        .next()
                        .unwrap_or("")
                        .trim();
                    if !name.is_empty()
                        && name != "self"
                        && name != "cls"
                        && name.bytes().all(is_ident_byte)
                    {
                        params.insert(name.to_string());
                    }
                    part.clear();
                }
                _ => part.push(ch),
            }
        }
    }
    params
}

/// Standard syntax highlighting (used by read-only views like AI Answer & Suggested Fix).
pub fn highlight_code(code: &str, lang_slug: &str, font_size: f32, theme: &Theme) -> LayoutJob {
    highlight_code_interactive(code, lang_slug, font_size, theme, None, true)
}

/// Interactive syntax highlighting with variable colors, rainbow brackets, active-word & bracket match.
pub fn highlight_code_interactive(
    code: &str,
    lang_slug: &str,
    font_size: f32,
    theme: &Theme,
    cursor_char_idx: Option<usize>,
    var_colors_enabled: bool,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let font = FontId::new(font_size, FontFamily::Monospace);
    let lh = Some(code_line_height(font_size));

    let make_fmt = |color: Color32, italics: bool, bg: Color32, underline: Stroke| TextFormat {
        font_id: font.clone(),
        color,
        italics,
        background: bg,
        underline,
        line_height: lh,
        ..Default::default()
    };

    let fmt_default = make_fmt(theme.text_primary, false, Color32::TRANSPARENT, Stroke::NONE);
    let fmt_kw = make_fmt(theme.syn_keyword, false, Color32::TRANSPARENT, Stroke::NONE);
    let fmt_str = make_fmt(theme.syn_string, false, Color32::TRANSPARENT, Stroke::NONE);
    let fmt_cmt = make_fmt(theme.syn_comment, true, Color32::TRANSPARENT, Stroke::NONE);
    let fmt_num = make_fmt(theme.syn_number, false, Color32::TRANSPARENT, Stroke::NONE);
    let fmt_func = make_fmt(theme.syn_func, false, Color32::TRANSPARENT, Stroke::NONE);
    let fmt_op = make_fmt(theme.syn_operator, false, Color32::TRANSPARENT, Stroke::NONE);
    let fmt_param = make_fmt(theme.syn_param, false, Color32::TRANSPARENT, Stroke::NONE);

    let bracket_palette = [
        theme.amber,
        theme.accent,
        theme.accent_secondary,
        theme.green,
    ];

    let active_word = cursor_char_idx.and_then(|c| word_at_char_index(code, c));
    let active_word_bg = Color32::from_rgba_unmultiplied(
        theme.accent.r(),
        theme.accent.g(),
        theme.accent.b(),
        if theme.is_dark { 42 } else { 36 },
    );

    let bracket_pair = cursor_char_idx.and_then(|c| find_matching_bracket(code, c));
    let bracket_match_bg = Color32::from_rgba_unmultiplied(
        theme.amber.r(),
        theme.amber.g(),
        theme.amber.b(),
        if theme.is_dark { 62 } else { 52 },
    );
    let bracket_match_underline = Stroke::new(1.5_f32, theme.amber);

    let is_py = lang_slug.starts_with("python");
    let params = extract_param_names(code, is_py);
    let bytes = code.as_bytes();
    let n = bytes.len();
    let mut i = 0;
    let mut bracket_depth: usize = 0;

    let mut prev_non_ws: Option<u8> = None;

    while i < n {
        let ch = bytes[i];

        // Comments
        if is_py && ch == b'#' {
            let start = i;
            while i < n && bytes[i] != b'\n' {
                i += 1;
            }
            job.append(&code[start..i], 0.0, fmt_cmt.clone());
            continue;
        }
        if !is_py && ch == b'/' && i + 1 < n && bytes[i + 1] == b'/' {
            let start = i;
            while i < n && bytes[i] != b'\n' {
                i += 1;
            }
            job.append(&code[start..i], 0.0, fmt_cmt.clone());
            continue;
        }

        // Decorators (Python @staticmethod etc.)
        if is_py && ch == b'@' {
            let start = i;
            i += 1;
            while i < n && (is_ident_byte(bytes[i]) || bytes[i] == b'.') {
                i += 1;
            }
            job.append(&code[start..i], 0.0, fmt_func.clone());
            prev_non_ws = Some(b'@');
            continue;
        }

        // Python f-string prefix (f"...", F'...', rf"...")
        let is_fstring = is_py
            && (ch == b'f' || ch == b'F')
            && i + 1 < n
            && (bytes[i + 1] == b'"' || bytes[i + 1] == b'\'');
        if is_fstring {
            job.append(&code[i..i + 1], 0.0, fmt_kw.clone());
            i += 1;
            let quote = bytes[i];
            let triple = i + 2 < n && bytes[i + 1] == quote && bytes[i + 2] == quote;
            let qlen = if triple { 3 } else { 1 };
            job.append(&code[i..i + qlen], 0.0, fmt_str.clone());
            i += qlen;
            while i < n {
                if bytes[i] == b'\\' && i + 1 < n {
                    let end = (i + 2).min(n);
                    job.append(&code[i..end], 0.0, fmt_str.clone());
                    i = end;
                    continue;
                }
                if triple {
                    if i + 2 < n
                        && bytes[i] == quote
                        && bytes[i + 1] == quote
                        && bytes[i + 2] == quote
                    {
                        job.append(&code[i..i + 3], 0.0, fmt_str.clone());
                        i += 3;
                        break;
                    }
                } else if bytes[i] == quote || bytes[i] == b'\n' {
                    job.append(&code[i..i + 1], 0.0, fmt_str.clone());
                    i += 1;
                    break;
                }
                if bytes[i] == b'{' && !(i + 1 < n && bytes[i + 1] == b'{') {
                    // Highlight f-string interpolation `{expr}`!
                    job.append("{", 0.0, fmt_op.clone());
                    i += 1;
                    let expr_start = i;
                    let mut depth = 1i32;
                    while i < n && depth > 0 && bytes[i] != b'\n' {
                        if bytes[i] == b'{' {
                            depth += 1;
                        } else if bytes[i] == b'}' {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        i += 1;
                    }
                    let expr = &code[expr_start..i];
                    if !expr.is_empty() {
                        let expr_fmt = if var_colors_enabled && expr.bytes().all(is_ident_byte) {
                            make_fmt(
                                variable_color(expr, theme),
                                false,
                                Color32::TRANSPARENT,
                                Stroke::NONE,
                            )
                        } else {
                            fmt_param.clone()
                        };
                        job.append(expr, 0.0, expr_fmt);
                    }
                    if i < n && bytes[i] == b'}' {
                        job.append("}", 0.0, fmt_op.clone());
                        i += 1;
                    }
                    continue;
                }
                let c = code[i..].chars().next().unwrap();
                let next = i + c.len_utf8();
                job.append(&code[i..next], 0.0, fmt_str.clone());
                i = next;
            }
            prev_non_ws = Some(quote);
            continue;
        }

        // Strings (single/double/triple)
        if ch == b'"' || ch == b'\'' {
            let quote = ch;
            let start = i;
            let triple = i + 2 < n && bytes[i + 1] == quote && bytes[i + 2] == quote;
            i += if triple { 3 } else { 1 };
            while i < n {
                if bytes[i] == b'\\' && i + 1 < n {
                    i += 2;
                    continue;
                }
                if triple {
                    if i + 2 < n
                        && bytes[i] == quote
                        && bytes[i + 1] == quote
                        && bytes[i + 2] == quote
                    {
                        i += 3;
                        break;
                    }
                    i += 1;
                } else {
                    if bytes[i] == quote || bytes[i] == b'\n' {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
            }
            job.append(&code[start..i], 0.0, fmt_str.clone());
            prev_non_ws = Some(quote);
            continue;
        }

        // Numbers
        if ch.is_ascii_digit() {
            let start = i;
            while i < n
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_')
            {
                i += 1;
            }
            job.append(&code[start..i], 0.0, fmt_num.clone());
            prev_non_ws = Some(b'0');
            continue;
        }

        // Identifiers / Keywords / Types / Params / Properties / Colored Variables
        if ch.is_ascii_alphabetic() || ch == b'_' {
            let start = i;
            while i < n && is_ident_byte(bytes[i]) {
                i += 1;
            }
            let word = &code[start..i];
            let next_is_paren = i < n && bytes[i] == b'(';
            let after_dot = prev_non_ws == Some(b'.');

            let is_active = active_word == Some(word);
            let bg = if is_active {
                active_word_bg
            } else {
                Color32::TRANSPARENT
            };

            let base_color =
                if (is_py && PY_KEYWORDS.contains(&word)) || (!is_py && C_KEYWORDS.contains(&word))
                {
                    theme.syn_keyword
                } else if is_py && PY_BUILTINS.contains(&word) {
                    theme.syn_builtin
                } else if next_is_paren {
                    theme.syn_func
                } else if after_dot {
                    theme.syn_property
                } else if is_pascal_type(word) {
                    theme.syn_type
                } else if var_colors_enabled && params.contains(word) {
                    theme.syn_param
                } else if var_colors_enabled {
                    variable_color(word, theme)
                } else {
                    theme.text_primary
                };

            let underline = if is_active && active_word.is_some() {
                Stroke::new(
                    1.0_f32,
                    Color32::from_rgba_unmultiplied(
                        theme.accent.r(),
                        theme.accent.g(),
                        theme.accent.b(),
                        120,
                    ),
                )
            } else {
                Stroke::NONE
            };

            let fmt = make_fmt(base_color, false, bg, underline);
            job.append(word, 0.0, fmt);
            prev_non_ws = Some(b'a');
            continue;
        }

        // Rainbow brackets + matching bracket highlight
        if matches!(ch, b'(' | b'[' | b'{' | b')' | b']' | b'}') {
            let is_open = matches!(ch, b'(' | b'[' | b'{');
            let color = if is_open {
                let c = bracket_palette[bracket_depth % bracket_palette.len()];
                bracket_depth += 1;
                c
            } else {
                bracket_depth = bracket_depth.saturating_sub(1);
                bracket_palette[bracket_depth % bracket_palette.len()]
            };

            let matched = bracket_pair.is_some_and(|(a, b)| i == a || i == b);
            let fmt = if matched {
                make_fmt(theme.text_primary, false, bracket_match_bg, bracket_match_underline)
            } else {
                make_fmt(color, false, Color32::TRANSPARENT, Stroke::NONE)
            };
            job.append(&code[i..i + 1], 0.0, fmt);
            prev_non_ws = Some(ch);
            i += 1;
            continue;
        }

        // Operators
        if matches!(
            ch,
            b'=' | b'+' | b'-' | b'*' | b'/' | b'%' | b'<' | b'>' | b'!' | b'&' | b'|' | b'^'
                | b'~' | b':'
        ) {
            let start = i;
            if i + 1 < n
                && matches!(
                    &code[i..i + 2],
                    "==" | "!=" | "<=" | ">=" | "->" | "+=" | "-=" | "*=" | "/=" | "//" | "**"
                        | "&&" | "||" | "<<" | ">>" | ":="
                )
            {
                i += 2;
            } else {
                i += 1;
            }
            job.append(&code[start..i], 0.0, fmt_op.clone());
            prev_non_ws = Some(ch);
            continue;
        }

        // Advance by full UTF-8 character
        let c = code[i..].chars().next().unwrap();
        let next = i + c.len_utf8();
        job.append(&code[i..next], 0.0, fmt_default.clone());
        if !c.is_whitespace() {
            prev_non_ws = Some(ch);
        }
        i = next;
    }

    job
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::THEMES;

    #[test]
    fn variable_colors_are_deterministic_and_varied() {
        let a1 = variable_color_index("nums");
        let a2 = variable_color_index("nums");
        assert_eq!(a1, a2);
        let distinct: HashSet<usize> = ["nums", "target", "seen", "left", "right", "ans", "cur"]
            .into_iter()
            .map(variable_color_index)
            .collect();
        assert!(distinct.len() >= 3);
    }

    #[test]
    fn finds_matching_brackets() {
        let code = "def f(x):\n    return [a + (b * c)]";
        assert!(find_matching_bracket(code, 5).is_some()); // '('
        assert!(find_matching_bracket(code, 21).is_some()); // '['
        let (o, c) = find_matching_bracket(code, 21).unwrap();
        assert_eq!(&code[o..=o], "[");
        assert_eq!(&code[c..=c], "]");
    }

    #[test]
    fn detects_word_and_params() {
        let code = "def twoSum(self, nums: List[int], target: int):\n    return nums";
        let params = extract_param_names(code, true);
        assert!(params.contains("nums"));
        assert!(params.contains("target"));
        assert!(!params.contains("self"));
        assert_eq!(word_at_char_index(code, 19), Some("nums"));
        assert_eq!(count_identifier_occurrences(code, "nums"), 2);
    }

    #[test]
    fn highlights_with_consistent_line_height() {
        let code = "def solve(nums: List[int]):\n    seen = {}\n    return seen";
        let job = highlight_code_interactive(code, "python3", 14.0, &THEMES[0], Some(12), true);
        assert!(job.sections.len() > 8);
        assert_eq!(
            job.sections[0].format.line_height,
            Some(code_line_height(14.0))
        );
    }
}
