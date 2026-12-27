//! VS Code-style smart editor helpers: auto-indent, multi-line Tab/Shift+Tab,
//! smart Backspace, auto-closing pairs, comments, duplicate/delete/move line, and cursor math.
//!
//! All intercepted keys are explicitly consumed from `ctx.input_mut` BEFORE `egui::TextEdit::show`
//! runs, preventing double-tabbing, stray `\t` insertion, or selection replacement bugs.

use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::{self, Event, Key, Modifiers};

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

/// Removes all key/text events matching `key` (and optional literal text) so `egui::TextEdit`
/// cannot process the same keystroke a second time after we handle it.
fn consume_key_and_text(ctx: &egui::Context, key: Key, text_filter: Option<&str>) {
    ctx.input_mut(|i| {
        i.events.retain(|ev| match ev {
            Event::Key { key: k, .. } if *k == key => false,
            Event::Text(t) if text_filter == Some(t.as_str()) => false,
            _ => true,
        });
    });
}

fn consume_exact_text(ctx: &egui::Context, text: &str) {
    ctx.input_mut(|i| {
        let mut removed = false;
        i.events.retain(|ev| {
            if !removed {
                if let Event::Text(t) = ev {
                    if t == text {
                        removed = true;
                        return false;
                    }
                }
            }
            true
        });
    });
}

/// Handles VS Code-like editor keys BEFORE `egui::TextEdit::show` runs.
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

    let (ctrl, shift, alt) = ctx.input(|i| {
        (
            i.modifiers.ctrl || i.modifiers.command,
            i.modifiers.shift,
            i.modifiers.alt,
        )
    });

    // 1. Ctrl + / : Toggle line comment
    if ctrl && !shift && ctx.input(|i| i.key_pressed(Key::Slash)) {
        consume_key_and_text(ctx, Key::Slash, Some("/"));
        let prefix =
            if lang_slug.starts_with("python") || lang_slug == "ruby" || lang_slug == "bash" {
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

    // 2. Ctrl + D : Duplicate current line (or selected lines)
    if ctrl && !shift && ctx.input(|i| i.key_pressed(Key::D)) {
        consume_key_and_text(ctx, Key::D, None);
        let (sel_min, sel_max) = ordered_range(range);
        let new_range = duplicate_lines(code, sel_min, sel_max);
        state.cursor.set_char_range(Some(new_range));
        state.store(ctx, editor_id);
        return true;
    }

    // 3. Ctrl + Shift + K : Delete current line (or selected lines)
    if ctrl && shift && ctx.input(|i| i.key_pressed(Key::K)) {
        consume_key_and_text(ctx, Key::K, None);
        let (sel_min, sel_max) = ordered_range(range);
        let new_pos = delete_lines(code, sel_min, sel_max);
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(new_pos))));
        state.store(ctx, editor_id);
        return true;
    }

    // 4. Alt + Up / Alt + Down : Move current line or selected block up/down
    if alt && !ctrl && !shift && ctx.input(|i| i.key_pressed(Key::ArrowUp)) {
        consume_key_and_text(ctx, Key::ArrowUp, None);
        let (sel_min, sel_max) = ordered_range(range);
        if let Some(new_range) = move_lines_up(code, sel_min, sel_max) {
            state.cursor.set_char_range(Some(new_range));
            state.store(ctx, editor_id);
            return true;
        }
        return false;
    }
    if alt && !ctrl && !shift && ctx.input(|i| i.key_pressed(Key::ArrowDown)) {
        consume_key_and_text(ctx, Key::ArrowDown, None);
        let (sel_min, sel_max) = ordered_range(range);
        if let Some(new_range) = move_lines_down(code, sel_min, sel_max) {
            state.cursor.set_char_range(Some(new_range));
            state.store(ctx, editor_id);
            return true;
        }
        return false;
    }

    // 5. Tab / Shift+Tab : Smart indent & dedent (consumes Tab so TextEdit NEVER double-tabs
    //    or replaces selected text with '\t'!)
    if !ctrl && !alt && ctx.input(|i| i.key_pressed(Key::Tab)) {
        ctx.input_mut(|i| {
            let _ = i.consume_key(Modifiers::NONE, Key::Tab);
            let _ = i.consume_key(Modifiers::SHIFT, Key::Tab);
        });
        consume_key_and_text(ctx, Key::Tab, Some("\t"));

        let (sel_min, sel_max) = ordered_range(range);
        let reversed = range.primary.index < range.secondary.index;
        let new_range = if sel_min == sel_max && !shift {
            let byte_idx = char_to_byte(code, sel_min);
            code.insert_str(byte_idx, "    ");
            CCursorRange::one(CCursor::new(sel_min + 4))
        } else if shift {
            let r = dedent_lines(code, sel_min, sel_max);
            if reversed {
                CCursorRange::two(r.primary, r.secondary)
            } else {
                r
            }
        } else {
            let r = indent_lines(code, sel_min, sel_max);
            if reversed {
                CCursorRange::two(r.primary, r.secondary)
            } else {
                r
            }
        };
        state.cursor.set_char_range(Some(new_range));
        state.store(ctx, editor_id);
        return true;
    }

    // 6. Smart wrap selection when typing an opening bracket or quote: `(`, `[`, `{`, `"`, `'`
    let single_text = ctx.input(|i| {
        if ctrl || alt {
            return None;
        }
        let texts: Vec<String> = i
            .events
            .iter()
            .filter_map(|e| match e {
                Event::Text(t) if t.chars().count() == 1 => Some(t.clone()),
                _ => None,
            })
            .collect();
        if texts.len() == 1 {
            Some(texts[0].clone())
        } else {
            None
        }
    });
    if let Some(txt) = single_text {
        let ch = txt.chars().next().unwrap();
        let (sel_min, sel_max) = ordered_range(range);
        if sel_min < sel_max {
            if let Some(close) = matching_closer(ch) {
                consume_exact_text(ctx, &txt);
                let b0 = char_to_byte(code, sel_min);
                let b1 = char_to_byte(code, sel_max);
                code.insert(b1, close);
                code.insert(b0, ch);
                let new_range = CCursorRange::two(
                    CCursor::new(sel_min + 1),
                    CCursor::new(sel_max + 1),
                );
                state.cursor.set_char_range(Some(new_range));
                state.store(ctx, editor_id);
                return true;
            }
        } else if matches!(ch, ')' | ']' | '}' | '"' | '\'') {
            // Overtype existing closing delimiter instead of inserting a duplicate.
            let b = char_to_byte(code, sel_min);
            if code[b..].starts_with(ch) {
                consume_exact_text(ctx, &txt);
                state
                    .cursor
                    .set_char_range(Some(CCursorRange::one(CCursor::new(sel_min + 1))));
                state.store(ctx, editor_id);
                return false;
            }
        }
    }

    // 7. Smart Backspace:
    //    - Deletes matching empty pair (`()`, `[]`, `{}`, `""`, `''`) at once.
    //    - Snaps leading space indentation back to the previous multiple of 4 spaces.
    if !ctrl && !shift && !alt && ctx.input(|i| i.key_pressed(Key::Backspace)) {
        let (sel_min, sel_max) = ordered_range(range);
        if sel_min == sel_max && sel_min > 0 {
            let b_cur = char_to_byte(code, sel_min);
            let b_prev = char_to_byte(code, sel_min - 1);
            let prev_ch = code[b_prev..b_cur].chars().next();
            let next_ch = code[b_cur..].chars().next();

            if let (Some(p), Some(n)) = (prev_ch, next_ch) {
                if matching_closer(p) == Some(n) {
                    consume_key_and_text(ctx, Key::Backspace, None);
                    let b_next = char_to_byte(code, sel_min + 1);
                    code.replace_range(b_prev..b_next, "");
                    state
                        .cursor
                        .set_char_range(Some(CCursorRange::one(CCursor::new(sel_min - 1))));
                    state.store(ctx, editor_id);
                    return true;
                }
            }

            let ls = line_start_char(code, sel_min);
            let b0 = char_to_byte(code, ls);
            let before = &code[b0..b_cur];
            if !before.is_empty() && before.chars().all(|c| c == ' ') && before.len() >= 2 {
                let rem = before.len() % 4;
                let del_chars = if rem == 0 { 4 } else { rem };
                if del_chars > 1 {
                    consume_key_and_text(ctx, Key::Backspace, None);
                    let s_byte = char_to_byte(code, sel_min.saturating_sub(del_chars));
                    code.replace_range(s_byte..b_cur, "");
                    state
                        .cursor
                        .set_char_range(Some(CCursorRange::one(CCursor::new(
                            sel_min.saturating_sub(del_chars),
                        ))));
                    state.store(ctx, editor_id);
                    return true;
                }
            }
        }
    }

    false
}

/// Auto-indent right after egui has inserted a newline via Enter.
/// Preserves previous line's indentation, adds +4 spaces after `:` or `{` (ignoring trailing comments),
/// and expands `{|}` into a 3-line indented block cleanly.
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

    let prev_line_pos = pos.saturating_sub(1);
    let base_indent = leading_indent(code, prev_line_pos);
    let pls = line_start_char(code, prev_line_pos);
    let ple = line_end_char(code, prev_line_pos);
    let raw_prev = &code[char_to_byte(code, pls)..char_to_byte(code, ple)];
    let prev_no_comment = strip_trailing_comment(raw_prev, lang_slug).trim_end();

    let opens_block = if lang_slug.starts_with("python") {
        prev_no_comment.ends_with(':')
    } else {
        prev_no_comment.ends_with('{') || prev_no_comment.ends_with(':')
    };

    let insert_byte = char_to_byte(code, pos);
    let next_ch = code[insert_byte..].chars().next();

    // Expanding `{|}` (or `[|]` / `(|)`) puts the closing delimiter cleanly on its own line.
    if opens_block && matches!((prev_no_comment.chars().last(), next_ch), (Some('{'), Some('}'))) {
        let mid_indent = format!("{base_indent}    ");
        let snippet = format!("{mid_indent}\n{base_indent}");
        code.insert_str(insert_byte, &snippet);
        let new_pos = pos + mid_indent.chars().count();
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(new_pos))));
        state.store(ctx, editor_id);
        return true;
    }

    let mut indent = base_indent;
    if opens_block {
        indent.push_str("    ");
    }

    if indent.is_empty() {
        return false;
    }

    code.insert_str(insert_byte, &indent);
    let new_pos = pos + indent.chars().count();
    state
        .cursor
        .set_char_range(Some(CCursorRange::one(CCursor::new(new_pos))));
    state.store(ctx, editor_id);
    true
}

/// Auto-close brackets/quotes when typing `(`, `[`, `{`, `"`, `'` (with no selection).
pub fn apply_auto_pair(ctx: &egui::Context, editor_id: egui::Id, code: &mut String) -> bool {
    let typed_events: Vec<String> = ctx.input(|i| {
        i.events
            .iter()
            .filter_map(|e| match e {
                Event::Text(t) if t.chars().count() == 1 => Some(t.clone()),
                _ => None,
            })
            .collect()
    });
    if typed_events.len() != 1 {
        return false;
    }
    let ch = typed_events[0].chars().next().unwrap();
    let Some(close) = matching_closer(ch) else {
        return false;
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
            // Don't auto-pair right before an alphanumeric char or underscore
            if next_ch.is_ascii_alphanumeric() || next_ch == '_' {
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

fn matching_closer(ch: char) -> Option<char> {
    match ch {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        '"' => Some('"'),
        '\'' => Some('\''),
        _ => None,
    }
}

fn strip_trailing_comment<'a>(line: &'a str, lang_slug: &str) -> &'a str {
    let marker = if lang_slug.starts_with("python") || lang_slug == "ruby" || lang_slug == "bash" {
        "#"
    } else {
        "//"
    };
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && (in_single || in_double) {
            escaped = true;
            continue;
        }
        if ch == '\'' && !in_double {
            in_single = !in_single;
        } else if ch == '"' && !in_single {
            in_double = !in_double;
        } else if !in_single && !in_double && line[idx..].starts_with(marker) {
            return &line[..idx];
        }
    }
    line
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
        let remove_chars = if code[b..].starts_with('\t') {
            1
        } else {
            code[b..]
                .chars()
                .take(4)
                .take_while(|&c| c == ' ')
                .count()
        };
        if remove_chars > 0 {
            let e = char_to_byte(code, ls + remove_chars);
            code.replace_range(b..e, "");
            total_removed += remove_chars;
            if idx == 0 {
                first_removed = remove_chars;
            }
        }
    }
    CCursorRange::two(
        CCursor::new(sel_min.saturating_sub(first_removed)),
        CCursor::new(sel_max.saturating_sub(total_removed)),
    )
}

fn duplicate_lines(code: &mut String, sel_min: usize, sel_max: usize) -> CCursorRange {
    let starts = line_indices_spanning(code, sel_min, sel_max);
    let block_start = starts[0];
    let last_start = *starts.last().unwrap();
    let block_end = line_end_char(code, last_start);
    let b0 = char_to_byte(code, block_start);
    let b1 = char_to_byte(code, block_end);
    let text = code[b0..b1].to_string();
    let shift = text.chars().count() + 1;
    code.insert_str(b1, &format!("\n{text}"));
    if sel_min == sel_max {
        CCursorRange::one(CCursor::new(sel_min + shift))
    } else {
        CCursorRange::two(CCursor::new(sel_min + shift), CCursor::new(sel_max + shift))
    }
}

fn delete_lines(code: &mut String, sel_min: usize, sel_max: usize) -> usize {
    let starts = line_indices_spanning(code, sel_min, sel_max);
    let block_start = starts[0];
    let last_start = *starts.last().unwrap();
    let block_end = line_end_char(code, last_start);
    let total_chars = code.chars().count();
    let actual_start = if block_end >= total_chars && block_start > 0 {
        char_to_byte(code, block_start - 1)
    } else {
        char_to_byte(code, block_start)
    };
    let actual_end = if block_end < total_chars {
        char_to_byte(code, block_end + 1)
    } else {
        char_to_byte(code, block_end)
    };
    code.replace_range(actual_start..actual_end, "");
    code[..actual_start.min(code.len())].chars().count()
}

fn move_lines_up(code: &mut String, sel_min: usize, sel_max: usize) -> Option<CCursorRange> {
    let starts = line_indices_spanning(code, sel_min, sel_max);
    let block_start = starts[0];
    if block_start == 0 {
        return None;
    }
    let prev_start = line_start_char(code, block_start - 1);
    let last_start = *starts.last().unwrap();
    let block_end = line_end_char(code, last_start);

    let b_prev = char_to_byte(code, prev_start);
    let b_block_start = char_to_byte(code, block_start);
    let b_block_end = char_to_byte(code, block_end);

    let prev_line = code[b_prev..b_block_start - 1].to_string();
    let block = code[b_block_start..b_block_end].to_string();
    let shift = prev_line.chars().count() + 1;

    code.replace_range(b_prev..b_block_end, &format!("{block}\n{prev_line}"));
    Some(if sel_min == sel_max {
        CCursorRange::one(CCursor::new(sel_min - shift))
    } else {
        CCursorRange::two(CCursor::new(sel_min - shift), CCursor::new(sel_max - shift))
    })
}

fn move_lines_down(code: &mut String, sel_min: usize, sel_max: usize) -> Option<CCursorRange> {
    let starts = line_indices_spanning(code, sel_min, sel_max);
    let block_start = starts[0];
    let last_start = *starts.last().unwrap();
    let block_end = line_end_char(code, last_start);
    let total_chars = code.chars().count();
    if block_end >= total_chars {
        return None;
    }
    let next_start = block_end + 1;
    let next_end = line_end_char(code, next_start);

    let b_block_start = char_to_byte(code, block_start);
    let b_block_end = char_to_byte(code, block_end);
    let b_next_end = char_to_byte(code, next_end);

    let block = code[b_block_start..b_block_end].to_string();
    let next_line = code[b_block_end + 1..b_next_end].to_string();
    let shift = next_line.chars().count() + 1;

    code.replace_range(b_block_start..b_next_end, &format!("{next_line}\n{block}"));
    Some(if sel_min == sel_max {
        CCursorRange::one(CCursor::new(sel_min + shift))
    } else {
        CCursorRange::two(CCursor::new(sel_min + shift), CCursor::new(sel_max + shift))
    })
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
    fn indents_and_dedents_multiline_and_trailing_newline() {
        let mut s = "a = 1\nb = 2\nc = 3".to_string();
        // Selecting "a = 1\nb = 2\n" should only shift lines 1 and 2, not line 3.
        let r = indent_lines(&mut s, 0, 12);
        assert_eq!(s, "    a = 1\n    b = 2\nc = 3");
        assert_eq!(r.secondary.index, 4);
        assert_eq!(r.primary.index, 20);
        dedent_lines(&mut s, 4, 20);
        assert_eq!(s, "a = 1\nb = 2\nc = 3");
    }

    #[test]
    fn dedents_leading_tab() {
        let mut s = "\ta = 1\n\tb = 2".to_string();
        let len = s.chars().count();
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

    #[test]
    fn moves_and_duplicates_blocks() {
        let mut s = "a\nb\nc".to_string();
        let r = move_lines_down(&mut s, 0, 1).unwrap();
        assert_eq!(s, "b\na\nc");
        assert_eq!(r.secondary.index, 2);
        assert_eq!(r.primary.index, 3);

        let r2 = move_lines_up(&mut s, 2, 3).unwrap();
        assert_eq!(s, "a\nb\nc");
        assert_eq!(r2.secondary.index, 0);
        assert_eq!(r2.primary.index, 1);

        duplicate_lines(&mut s, 0, 3);
        assert_eq!(s, "a\nb\na\nb\nc");
    }

    #[test]
    fn strips_trailing_comment_ignoring_quotes() {
        assert_eq!(
            strip_trailing_comment("if s == '#':  # comment", "python3").trim_end(),
            "if s == '#':"
        );
    }
}
