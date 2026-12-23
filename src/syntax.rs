//! Lightweight live syntax highlighter for `egui::TextEdit::layouter`.

use crate::theme::Theme;
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{FontFamily, FontId};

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
    "heapq", "bisect", "math",
];

const C_KEYWORDS: &[&str] = &[
    "fn", "let", "mut", "pub", "struct", "enum", "impl", "trait", "match", "use", "mod", "const",
    "static", "return", "if", "else", "for", "while", "loop", "break", "continue", "true", "false",
    "int", "long", "double", "float", "char", "void", "bool", "string", "auto", "class", "public",
    "private", "protected", "new", "function", "var", "async", "await", "null", "nullptr",
    "vector", "unordered_map", "unordered_set", "map", "set", "pair",
];

pub fn highlight_code(code: &str, lang_slug: &str, font_size: f32, theme: &Theme) -> LayoutJob {
    let mut job = LayoutJob::default();
    let font = FontId::new(font_size, FontFamily::Monospace);

    let fmt_default = TextFormat {
        font_id: font.clone(),
        color: theme.text_primary,
        ..Default::default()
    };
    let fmt_kw = TextFormat {
        font_id: font.clone(),
        color: theme.syn_keyword,
        ..Default::default()
    };
    let fmt_str = TextFormat {
        font_id: font.clone(),
        color: theme.syn_string,
        ..Default::default()
    };
    let fmt_cmt = TextFormat {
        font_id: font.clone(),
        color: theme.syn_comment,
        italics: true,
        ..Default::default()
    };
    let fmt_num = TextFormat {
        font_id: font.clone(),
        color: theme.syn_number,
        ..Default::default()
    };
    let fmt_builtin = TextFormat {
        font_id: font.clone(),
        color: theme.syn_builtin,
        ..Default::default()
    };
    let fmt_func = TextFormat {
        font_id: font,
        color: theme.syn_func,
        ..Default::default()
    };

    let is_py = lang_slug.starts_with("python");
    let bytes = code.as_bytes();
    let n = bytes.len();
    let mut i = 0;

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
            while i < n && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'.')
            {
                i += 1;
            }
            job.append(&code[start..i], 0.0, fmt_func.clone());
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
            continue;
        }

        // Identifiers / Keywords / Function calls
        if ch.is_ascii_alphabetic() || ch == b'_' {
            let start = i;
            while i < n && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &code[start..i];
            let next_is_paren = i < n && bytes[i] == b'(';
            if (is_py && PY_KEYWORDS.contains(&word)) || (!is_py && C_KEYWORDS.contains(&word)) {
                job.append(word, 0.0, fmt_kw.clone());
            } else if is_py && PY_BUILTINS.contains(&word) {
                job.append(word, 0.0, fmt_builtin.clone());
            } else if next_is_paren {
                job.append(word, 0.0, fmt_func.clone());
            } else {
                job.append(word, 0.0, fmt_default.clone());
            }
            continue;
        }

        // Advance by full UTF-8 character
        let c = code[i..].chars().next().unwrap();
        let next = i + c.len_utf8();
        job.append(&code[i..next], 0.0, fmt_default.clone());
        i = next;
    }

    job
}
