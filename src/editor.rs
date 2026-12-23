//! VS Code-style smart editor helpers: auto-indent, multi-line Tab/Shift+Tab,
//! smart Backspace, auto-closing pairs, comments, duplicate/delete line, and cursor math.

use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::{self, Key};

/// Converts a char index to a byte index safely.
pub fn char_to_byte(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(i, _)| i)
        .unwrap_or(s.len())
}

/// Computes (1-based line, 1-based column) from a char offset.
pub fn line_col_from_char(s: &str, char_idx: usize) -> (usize, usize) {
    let mut line = 1usize;
    let mut col = 1usize;
    for (i, ch) in s.chars().enumerate() {
        if i >= char_idx {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

/// Returns the start char index of the line containing `char_idx`.
fn line_start_char(s: &str, char_idx: usize) -> usize {
    let mut last_nl = 0usize;
    for (i, ch) in s.chars().enumerate() {
        if i >= char_idx {
            break;
        }
        if ch == '\n' {
            last_nl = i + 1;
        }
    }
    last_nl
}

/// Returns the end char index (before '\n' or end of string) of the line containing `char_idx`.
fn line_end_char(s: &str, char_idx: usize) -> usize {
    for (i, ch) in s.chars().enumerate() {
        if i >= char_idx && ch == '\n' {
            return i;
        }
    }
    s.chars().count()
}

/// Returns leading spaces/tabs of the line containing `char_idx`.
fn leading_indent(s: &str, char_idx: usize) -> String {
    let start = line_start_char(s, char_idx);
    let end = line_end_char(s, char_idx);
    let b0 = char_to_byte(s, start);
    let b1 = char_to_byte(s, end);
    s[b0..b1]
        .chars()
        .take_while(|&c| c == ' ' || c == '\t')
        .collect()
}

/// Handles VS Code-like editor keys when the TextEdit has focus.
/// Returns `true` if the code buffer was mutated.
pub fn handle_smart_keys(
    ctx: &egui::Context,
    editor_id: egui::Id,
    code: &mut String,
    lang_slug: &str,
) -> bool {
    let Some(mut state) = egui::TextEdit::load_state(ctx, editor_id) else {
        return false;
    };
    let Some(range) = state.cursor.char_range() else {
        return false;
    };

    let (ctrl, shift) = ctx.input(|i| (i.modifiers.ctrl || i.modifiers.command, i.modifiers.shift));
    let mut modified = false;

    // 1. Ctrl + / : Toggle line comment
    if ctrl && !shift && ctx.input(|i| i.key_pressed(Key::Slash)) {
        let prefix = if lang_slug.starts_with("python") || lang_slug == "ruby" || lang_slug == "bash"
        {
            "# "
        } else {
            "// "
        };
        let (sel_min, sel_max) = ordered_range(range);
        let new_range = toggle_comment_lines(code, sel_min, sel_max, prefix);
        state.cursor.set_char_range(Some(new_range));
        state.store(ctx, editor_id);
        return true;
    }

    // 2. Ctrl + D : Duplicate current line
    if ctrl && !shift && ctx.input(|i| i.key_pressed(Key::D)) {
        let pos = range.primary.index;
        let ls = line_start_char(code, pos);
        let le = line_end_char(code, pos);
        let b0 = char_to_byte(code, ls);
        let b1 = char_to_byte(code, le);
        let line_text = code[b0..b1].to_string();
        let insert_at = b1;
        code.insert_str(insert_at, &format!("\n{line_text}"));
        let new_pos = pos + line_text.chars().count() + 1;
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(new_pos))));
        state.store(ctx, editor_id);
        return true;
    }

    // 3. Ctrl + Shift + K : Delete current line
    if ctrl && shift && ctx.input(|i| i.key_pressed(Key::K)) {
        let pos = range.primary.index;
        let ls = line_start_char(code, pos);
        let le = line_end_char(code, pos);
        let total_chars = code.chars().count();
        let del_start = char_to_byte(code, ls);
        let del_end = if le < total_chars {
            char_to_byte(code, le + 1)
        } else if ls > 0 {
            // Remove preceding newline if deleting the very last line
            char_to_byte(code, ls - 1)
        } else {
            char_to_byte(code, le)
        };
        let actual_start = if le >= total_chars && ls > 0 {
            char_to_byte(code, ls - 1)
        } else {
            del_start
        };
        code.replace_range(actual_start..del_end, "");
        let new_pos = code[..actual_start.min(code.len())].chars().count();
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(new_pos))));
        state.store(ctx, editor_id);
        return true;
    }

    // 4. Tab / Shift+Tab : Smart indent & dedent (single line or multi-line selection)
    if ctx.input(|i| i.key_pressed(Key::Tab)) && !ctrl {
        let (sel_min, sel_max) = ordered_range(range);
        if sel_min == sel_max && !shift {
            let byte_idx = char_to_byte(code, sel_min);
            code.insert_str(byte_idx, "    ");
            state
                .cursor
                .set_char_range(Some(CCursorRange::one(CCursor::new(sel_min + 4))));
            state.store(ctx, editor_id);
            return true;
        }
        let new_range = if shift {
            dedent_lines(code, sel_min, sel_max)
        } else {
            indent_lines(code, sel_min, sel_max)
        };
        state.cursor.set_char_range(Some(new_range));
        state.store(ctx, editor_id);
        return true;
    }

    // 5. Smart Backspace: delete up to 4 spaces when inside leading indentation
    if !ctrl && !shift && ctx.input(|i| i.key_pressed(Key::Backspace)) {
        let (sel_min, sel_max) = ordered_range(range);
        if sel_min == sel_max && sel_min > 0 {
            let ls = line_start_char(code, sel_min);
            let b0 = char_to_byte(code, ls);
            let b_cur = char_to_byte(code, sel_min);
            let before = &code[b0..b_cur];
            if !before.is_empty() && before.chars().all(|c| c == ' ') && before.len() >= 4 {
                let rem = before.len() % 4;
                let del_chars = if rem == 0 { 4 } else { rem };
                // Note: egui already processed backspace (deleted 1 space). We delete (del_chars - 1) more.
                let extra = del_chars.saturating_sub(1);
                if extra > 0 {
                    let s_byte = char_to_byte(code, sel_min.saturating_sub(extra));
                    let e_byte = char_to_byte(code, sel_min);
                    if s_byte < e_byte && code.is_char_boundary(s_byte) && code.is_char_boundary(e_byte) {
                        code.replace_range(s_byte..e_byte, "");
                        state
                            .cursor
                            .set_char_range(Some(CCursorRange::one(CCursor::new(
                                sel_min.saturating_sub(extra),
                            ))));
                        state.store(ctx, editor_id);
                        modified = true;
                    }
                }
            }
        }
    }

    modified
}

/// Auto-indent right after egui has inserted a newline via Enter.
/// Preserves previous line's indentation and adds +4 spaces after `:` or `{`.
pub fn apply_auto_indent_on_enter(
    ctx: &egui::Context,
    editor_id: egui::Id,
    code: &mut String,
    lang_slug: &str,
) -> bool {
    let Some(mut state) = egui::TextEdit::load_state(ctx, editor_id) else {
        return false;
    };
    let Some(range) = state.cursor.char_range() else {
        return false;
    };
    let pos = range.primary.index;
    if pos == 0 {
        return false;
    }
    let prev_char_byte = char_to_byte(code, pos - 1);
    if !code[prev_char_byte..].starts_with('\n') {
        return false;
    }

    // Look at the line right before this newline
    let prev_line_pos = pos.saturating_sub(1);
    let mut indent = leading_indent(code, prev_line_pos);
    let pls = line_start_char(code, prev_line_pos);
    let ple = line_end_char(code, prev_line_pos);
    let prev_line_trimmed = code[char_to_byte(code, pls)..char_to_byte(code, ple)].trim_end();

    let opens_block = if lang_slug.starts_with("python") {
        prev_line_trimmed.ends_with(':')
    } else {
        prev_line_trimmed.ends_with('{') || prev_line_trimmed.ends_with(':')
    };

    if opens_block {
        indent.push_str("    ");
    }

    if indent.is_empty() {
        return false;
    }

    let insert_byte = char_to_byte(code, pos);
    code.insert_str(insert_byte, &indent);
    let new_pos = pos + indent.chars().count();
    state
        .cursor
        .set_char_range(Some(CCursorRange::one(CCursor::new(new_pos))));
    state.store(ctx, editor_id);
    true
}

/// Auto-close brackets/quotes when typing `(`, `[`, `{`, `"`, `'`.
pub fn apply_auto_pair(ctx: &egui::Context, editor_id: egui::Id, code: &mut String) -> bool {
    let typed_events: Vec<String> = ctx.input(|i| {
        i.events
            .iter()
            .filter_map(|e| match e {
                egui::Event::Text(t) if t.len() == 1 => Some(t.clone()),
                _ => None,
            })
            .collect()
    });
    if typed_events.len() != 1 {
        return false;
    }
    let ch = typed_events[0].chars().next().unwrap();
    let close = match ch {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        '"' => '"',
        '\'' => '\'',
        _ => return false,
    };

    let Some(mut state) = egui::TextEdit::load_state(ctx, editor_id) else {
        return false;
    };
    let Some(range) = state.cursor.char_range() else {
        return false;
    };
    let pos = range.primary.index;
    let total = code.chars().count();
    if pos < total {
        let next_b = char_to_byte(code, pos);
        if let Some(next_ch) = code[next_b..].chars().next() {
            // Don't auto-pair right before an alphanumeric char
            if next_ch.is_ascii_alphanumeric() {
                return false;
            }
        }
    }

    let insert_byte = char_to_byte(code, pos);
    code.insert(insert_byte, close);
    state
        .cursor
        .set_char_range(Some(CCursorRange::one(CCursor::new(pos))));
    state.store(ctx, editor_id);
    true
}

fn ordered_range(range: CCursorRange) -> (usize, usize) {
    let a = range.primary.index;
    let b = range.secondary.index;
    (a.min(b), a.max(b))
}

fn line_indices_spanning(code: &str, sel_min: usize, sel_max: usize) -> Vec<usize> {
    let start_line = line_start_char(code, sel_min);
    let end_anchor = if sel_max > sel_min {
        sel_max - 1
    } else {
        sel_max
    };
    let end_line = line_start_char(code, end_anchor);

    let mut starts = Vec::new();
    let mut cur = 0usize;
    if cur >= start_line && cur <= end_line {
        starts.push(cur);
    }
    for (i, ch) in code.chars().enumerate() {
        if ch == '\n' {
            cur = i + 1;
            if cur >= start_line && cur <= end_line {
                starts.push(cur);
            }
        }
    }
    starts
}

fn indent_lines(code: &mut String, sel_min: usize, sel_max: usize) -> CCursorRange {
    let starts = line_indices_spanning(code, sel_min, sel_max);
    let count = starts.len();
    for &ls in starts.iter().rev() {
        let b = char_to_byte(code, ls);
        code.insert_str(b, "    ");
    }
    CCursorRange::two(
        CCursor::new(sel_min + 4),
        CCursor::new(sel_max + 4 * count),
    )
}

fn dedent_lines(code: &mut String, sel_min: usize, sel_max: usize) -> CCursorRange {
    let starts = line_indices_spanning(code, sel_min, sel_max);
    let mut first_removed = 0usize;
    let mut total_removed = 0usize;
    for (idx, &ls) in starts.iter().enumerate().rev() {
        let b = char_to_byte(code, ls);
        let spaces = code[b..]
            .chars()
            .take(4)
            .take_while(|&c| c == ' ')
            .count();
        if spaces > 0 {
            let e = char_to_byte(code, ls + spaces);
            code.replace_range(b..e, "");
            total_removed += spaces;
            if idx == 0 {
                first_removed = spaces;
            }
        }
    }
    CCursorRange::two(
        CCursor::new(sel_min.saturating_sub(first_removed)),
        CCursor::new(sel_max.saturating_sub(total_removed)),
    )
}

fn toggle_comment_lines(
    code: &mut String,
    sel_min: usize,
    sel_max: usize,
    prefix: &str,
) -> CCursorRange {
    let starts = line_indices_spanning(code, sel_min, sel_max);
    let short_prefix = prefix.trim_end();
    let all_commented = starts.iter().all(|&ls| {
        let b = char_to_byte(code, ls);
        let trimmed = code[b..].trim_start();
        trimmed.is_empty() || trimmed.starts_with(short_prefix)
    });

    let mut delta_first: isize = 0;
    let mut delta_total: isize = 0;

    for (idx, &ls) in starts.iter().enumerate().rev() {
        let b = char_to_byte(code, ls);
        let indent_len = code[b..]
            .chars()
            .take_while(|&c| c == ' ' || c == '\t')
            .count();
        let target_b = char_to_byte(code, ls + indent_len);
        if all_commented {
            if code[target_b..].starts_with(prefix) {
                let end_b = target_b + prefix.len();
                code.replace_range(target_b..end_b, "");
                let d = -(prefix.chars().count() as isize);
                delta_total += d;
                if idx == 0 {
                    delta_first = d;
                }
            } else if code[target_b..].starts_with(short_prefix) {
                let end_b = target_b + short_prefix.len();
                code.replace_range(target_b..end_b, "");
                let d = -(short_prefix.chars().count() as isize);
                delta_total += d;
                if idx == 0 {
                    delta_first = d;
                }
            }
        } else {
            code.insert_str(target_b, prefix);
            let d = prefix.chars().count() as isize;
            delta_total += d;
            if idx == 0 {
                delta_first = d;
            }
        }
    }

    let new_min = (sel_min as isize + delta_first).max(0) as usize;
    let new_max = (sel_max as isize + delta_total).max(0) as usize;
    if sel_min == sel_max {
        CCursorRange::one(CCursor::new(new_max))
    } else {
        CCursorRange::two(CCursor::new(new_min), CCursor::new(new_max))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_line_and_col() {
        let s = "def foo():\n    return 1\n";
        assert_eq!(line_col_from_char(s, 0), (1, 1));
        assert_eq!(line_col_from_char(s, 11), (2, 1));
        assert_eq!(line_col_from_char(s, 15), (2, 5));
    }

    #[test]
    fn indents_and_dedents_multiline() {
        let mut s = "a = 1\nb = 2".to_string();
        let len = s.len();
        let r = indent_lines(&mut s, 0, len);
        assert_eq!(s, "    a = 1\n    b = 2");
        assert_eq!(r.secondary.index, 4);
        assert_eq!(r.primary.index, 19);
        let len = s.len();
        dedent_lines(&mut s, 0, len);
        assert_eq!(s, "a = 1\nb = 2");
    }

    #[test]
    fn toggles_python_comments() {
        let mut s = "    x = 1\n    y = 2".to_string();
        let len = s.len();
        toggle_comment_lines(&mut s, 0, len, "# ");
        assert_eq!(s, "    # x = 1\n    # y = 2");
        let len = s.len();
        toggle_comment_lines(&mut s, 0, len, "# ");
        assert_eq!(s, "    x = 1\n    y = 2");
    }
}
