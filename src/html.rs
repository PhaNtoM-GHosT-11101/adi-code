/// Rich HTML-to-blocks parser tailored for LeetCode problem statements.
/// Properly preserves inline code, bold/italic, superscripts/subscripts (e.g. 10⁴, -2³¹),
/// example `<pre>` blocks, lists, and embedded `<img>` diagrams.
#[derive(Debug, Clone)]
pub struct RichSpan {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
}

#[derive(Debug, Clone)]
pub enum DocBlock {
    Heading(String),
    Paragraph(Vec<RichSpan>),
    ListItem {
        bullet: String,
        spans: Vec<RichSpan>,
    },
    CodeBlock(String),
    Image {
        url: String,
        alt: String,
    },
    Divider,
}

pub fn parse_html_blocks(html: &str) -> Vec<DocBlock> {
    let mut blocks: Vec<DocBlock> = Vec::new();
    let mut cur_spans: Vec<RichSpan> = Vec::new();
    let mut cur_text = String::new();
    let mut cur_list_bullet: Option<String> = None;

    let mut bold = false;
    let mut italic = false;
    let mut code = false;
    let mut sup = false;
    let mut sub = false;
    let mut in_pre = false;
    let mut pre_buf = String::new();
    let mut in_heading = false;
    let mut heading_buf = String::new();
    let mut ordered_stack: Vec<Option<usize>> = Vec::new();

    let mut in_tag = false;
    let mut tag_buf = String::new();
    let mut chars = html.chars().peekable();

    let flush_span = |cur_text: &mut String,
                      cur_spans: &mut Vec<RichSpan>,
                      bold: bool,
                      italic: bool,
                      code: bool| {
        if !cur_text.is_empty() {
            cur_spans.push(RichSpan {
                text: std::mem::take(cur_text),
                bold,
                italic,
                code,
            });
        }
    };

    let flush_block = |cur_text: &mut String,
                       cur_spans: &mut Vec<RichSpan>,
                       cur_list_bullet: &mut Option<String>,
                       blocks: &mut Vec<DocBlock>,
                       bold: bool,
                       italic: bool,
                       code: bool| {
        flush_span(cur_text, cur_spans, bold, italic, code);
        let has_content = cur_spans.iter().any(|s| !s.text.trim().is_empty());
        if has_content {
            trim_spans_edges(cur_spans);
            if let Some(bullet) = cur_list_bullet.take() {
                blocks.push(DocBlock::ListItem {
                    bullet,
                    spans: std::mem::take(cur_spans),
                });
            } else {
                blocks.push(DocBlock::Paragraph(std::mem::take(cur_spans)));
            }
        } else {
            cur_spans.clear();
            *cur_list_bullet = None;
        }
    };

    while let Some(c) = chars.next() {
        if in_tag {
            if c == '>' {
                in_tag = false;
                let raw = tag_buf.trim().to_string();
                tag_buf.clear();

                let is_closing = raw.starts_with('/');
                let name = raw
                    .trim_start_matches('/')
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_end_matches('/')
                    .to_ascii_lowercase();

                match name.as_str() {
                    "img" => {
                        if let Some(src) = extract_attr(&raw, "src") {
                            let url = if src.starts_with("//") {
                                format!("https:{src}")
                            } else {
                                src
                            };
                            let alt = extract_attr(&raw, "alt").unwrap_or_default();
                            flush_block(
                                &mut cur_text,
                                &mut cur_spans,
                                &mut cur_list_bullet,
                                &mut blocks,
                                bold,
                                italic,
                                code,
                            );
                            blocks.push(DocBlock::Image { url, alt });
                        }
                    }
                    "pre" => {
                        if is_closing {
                            in_pre = false;
                            let trimmed = pre_buf.trim_matches('\n').to_string();
                            pre_buf.clear();
                            if !trimmed.trim().is_empty() {
                                blocks.push(DocBlock::CodeBlock(trimmed));
                            }
                        } else {
                            flush_block(
                                &mut cur_text,
                                &mut cur_spans,
                                &mut cur_list_bullet,
                                &mut blocks,
                                bold,
                                italic,
                                code,
                            );
                            in_pre = true;
                            pre_buf.clear();
                        }
                    }
                    "p" | "div" | "section" => {
                        if !in_pre {
                            flush_block(
                                &mut cur_text,
                                &mut cur_spans,
                                &mut cur_list_bullet,
                                &mut blocks,
                                bold,
                                italic,
                                code,
                            );
                        }
                    }
                    "br" => {
                        if in_pre {
                            pre_buf.push('\n');
                        } else {
                            cur_text.push('\n');
                        }
                    }
                    "hr" => {
                        flush_block(
                            &mut cur_text,
                            &mut cur_spans,
                            &mut cur_list_bullet,
                            &mut blocks,
                            bold,
                            italic,
                            code,
                        );
                        blocks.push(DocBlock::Divider);
                    }
                    "strong" | "b" => {
                        if !in_pre {
                            flush_span(&mut cur_text, &mut cur_spans, bold, italic, code);
                            bold = !is_closing;
                        }
                    }
                    "em" | "i" => {
                        if !in_pre {
                            flush_span(&mut cur_text, &mut cur_spans, bold, italic, code);
                            italic = !is_closing;
                        }
                    }
                    "code" | "tt" | "kbd" => {
                        if !in_pre {
                            flush_span(&mut cur_text, &mut cur_spans, bold, italic, code);
                            code = !is_closing;
                        }
                    }
                    "sup" => {
                        sup = !is_closing;
                    }
                    "sub" => {
                        sub = !is_closing;
                    }
                    "ul" => {
                        flush_block(
                            &mut cur_text,
                            &mut cur_spans,
                            &mut cur_list_bullet,
                            &mut blocks,
                            bold,
                            italic,
                            code,
                        );
                        if is_closing {
                            ordered_stack.pop();
                        } else {
                            ordered_stack.push(None);
                        }
                    }
                    "ol" => {
                        flush_block(
                            &mut cur_text,
                            &mut cur_spans,
                            &mut cur_list_bullet,
                            &mut blocks,
                            bold,
                            italic,
                            code,
                        );
                        if is_closing {
                            ordered_stack.pop();
                        } else {
                            ordered_stack.push(Some(1));
                        }
                    }
                    "li" => {
                        flush_block(
                            &mut cur_text,
                            &mut cur_spans,
                            &mut cur_list_bullet,
                            &mut blocks,
                            bold,
                            italic,
                            code,
                        );
                        if !is_closing {
                            let indent = "  ".repeat(ordered_stack.len().saturating_sub(1));
                            let marker = if let Some(Some(n)) = ordered_stack.last_mut() {
                                let m = format!("{indent}{}. ", *n);
                                *n += 1;
                                m
                            } else {
                                format!("{indent}• ")
                            };
                            cur_list_bullet = Some(marker);
                        }
                    }
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                        if is_closing {
                            in_heading = false;
                            let h = heading_buf.trim().to_string();
                            heading_buf.clear();
                            if !h.is_empty() {
                                blocks.push(DocBlock::Heading(h));
                            }
                        } else {
                            flush_block(
                                &mut cur_text,
                                &mut cur_spans,
                                &mut cur_list_bullet,
                                &mut blocks,
                                bold,
                                italic,
                                code,
                            );
                            in_heading = true;
                            heading_buf.clear();
                        }
                    }
                    "tr" => {
                        if in_pre {
                            pre_buf.push('\n');
                        } else if is_closing {
                            flush_block(
                                &mut cur_text,
                                &mut cur_spans,
                                &mut cur_list_bullet,
                                &mut blocks,
                                bold,
                                italic,
                                code,
                            );
                        }
                    }
                    "td" | "th" => {
                        if is_closing && !in_pre {
                            cur_text.push_str("  |  ");
                        }
                    }
                    _ => {}
                }
            } else {
                tag_buf.push(c);
            }
            continue;
        }

        if c == '<' {
            in_tag = true;
            tag_buf.clear();
            continue;
        }

        let decoded = if c == '&' {
            let mut entity = String::new();
            let mut found_semi = false;
            while let Some(&nc) = chars.peek() {
                if nc == ';' {
                    chars.next();
                    found_semi = true;
                    break;
                }
                if nc.is_whitespace() || entity.len() > 10 {
                    break;
                }
                entity.push(chars.next().unwrap());
            }
            if found_semi {
                decode_entity(&entity)
            } else {
                format!("&{entity}")
            }
        } else {
            c.to_string()
        };

        if in_pre {
            for ch in decoded.chars() {
                pre_buf.push(transform_script(ch, sup, sub));
            }
        } else if in_heading {
            for ch in decoded.chars() {
                let normalized = if ch == '\n' || ch == '\r' { ' ' } else { ch };
                heading_buf.push(transform_script(normalized, sup, sub));
            }
        } else {
            for ch in decoded.chars() {
                if ch == '\n' || ch == '\r' || ch == '\t' {
                    if !cur_text.ends_with(' ')
                        && !cur_text.ends_with('\n')
                        && !(cur_text.is_empty() && cur_spans.is_empty())
                    {
                        cur_text.push(' ');
                    }
                } else {
                    cur_text.push(transform_script(ch, sup, sub));
                }
            }
        }
    }

    flush_block(
        &mut cur_text,
        &mut cur_spans,
        &mut cur_list_bullet,
        &mut blocks,
        bold,
        italic,
        code,
    );

    if in_pre && !pre_buf.trim().is_empty() {
        blocks.push(DocBlock::CodeBlock(pre_buf.trim_matches('\n').to_string()));
    }

    blocks
}

fn transform_script(ch: char, sup: bool, sub: bool) -> char {
    if sup {
        match ch {
            '0' => '⁰',
            '1' => '¹',
            '2' => '²',
            '3' => '³',
            '4' => '⁴',
            '5' => '⁵',
            '6' => '⁶',
            '7' => '⁷',
            '8' => '⁸',
            '9' => '⁹',
            '+' => '⁺',
            '-' | '−' => '⁻',
            '=' => '⁼',
            '(' => '⁽',
            ')' => '⁾',
            'n' => 'ⁿ',
            'i' => 'ⁱ',
            other => other,
        }
    } else if sub {
        match ch {
            '0' => '₀',
            '1' => '₁',
            '2' => '₂',
            '3' => '₃',
            '4' => '₄',
            '5' => '₅',
            '6' => '₆',
            '7' => '₇',
            '8' => '₈',
            '9' => '₉',
            '+' => '₊',
            '-' | '−' => '₋',
            '=' => '₌',
            '(' => '₍',
            ')' => '₎',
            other => other,
        }
    } else {
        ch
    }
}

fn extract_attr(tag_raw: &str, attr_name: &str) -> Option<String> {
    let lower = tag_raw.to_ascii_lowercase();
    let needle = format!("{attr_name}=");
    let mut search_from = 0;
    while let Some(rel) = lower[search_from..].find(&needle) {
        let idx = search_from + rel;
        let prev_ok = idx == 0
            || lower[..idx]
                .chars()
                .last()
                .map(|c| c.is_whitespace())
                .unwrap_or(true);
        if prev_ok {
            let val_start = idx + needle.len();
            let rest = tag_raw[val_start..].trim_start();
            if let Some(quote) = rest.chars().next().filter(|&c| c == '"' || c == '\'') {
                let inner = &rest[1..];
                if let Some(end) = inner.find(quote) {
                    return Some(inner[..end].trim().to_string());
                }
            } else {
                let end = rest
                    .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
                    .unwrap_or(rest.len());
                return Some(rest[..end].trim().to_string());
            }
        }
        search_from = idx + needle.len();
    }
    None
}

fn trim_spans_edges(spans: &mut [RichSpan]) {
    if let Some(first) = spans.first_mut() {
        let trimmed = first.text.trim_start().to_string();
        first.text = trimmed;
    }
    if let Some(last) = spans.last_mut() {
        let trimmed = last.text.trim_end().to_string();
        last.text = trimmed;
    }
}

/// Plain-text converter kept for hints and compact summaries.
pub fn html_to_text(html: &str) -> String {
    let blocks = parse_html_blocks(html);
    let mut out = String::new();
    for b in blocks {
        match b {
            DocBlock::Heading(h) => {
                out.push_str(&h);
                out.push_str("\n\n");
            }
            DocBlock::Paragraph(spans) => {
                for s in spans {
                    out.push_str(&s.text);
                }
                out.push_str("\n\n");
            }
            DocBlock::ListItem { bullet, spans } => {
                out.push_str(&bullet);
                for s in spans {
                    out.push_str(&s.text);
                }
                out.push('\n');
            }
            DocBlock::CodeBlock(c) => {
                out.push_str(&c);
                out.push_str("\n\n");
            }
            DocBlock::Image { alt, url } => {
                out.push_str(&format!("[Diagram: {} ({url})]\n\n", if alt.is_empty() { "image" } else { &alt }));
            }
            DocBlock::Divider => {
                out.push_str("────────────────────\n");
            }
        }
    }
    out.trim().to_string()
}

fn decode_entity(entity: &str) -> String {
    match entity {
        "lt" => "<".into(),
        "gt" => ">".into(),
        "amp" => "&".into(),
        "quot" => "\"".into(),
        "apos" => "'".into(),
        "nbsp" => " ".into(),
        "minus" => "−".into(),
        "times" => "×".into(),
        "le" => "≤".into(),
        "ge" => "≥".into(),
        "ne" => "≠".into(),
        "rarr" => "→".into(),
        "larr" => "←".into(),
        "hellip" => "…".into(),
        "mdash" => "—".into(),
        "ndash" => "–".into(),
        "rsquo" => "’".into(),
        "lsquo" => "‘".into(),
        "rdquo" => "”".into(),
        "ldquo" => "“".into(),
        _ => {
            if let Some(hex) = entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
            {
                if let Ok(code) = u32::from_str_radix(hex, 16) {
                    if let Some(ch) = char::from_u32(code) {
                        return ch.to_string();
                    }
                }
            } else if let Some(dec) = entity.strip_prefix('#') {
                if let Ok(code) = dec.parse::<u32>() {
                    if let Some(ch) = char::from_u32(code) {
                        return ch.to_string();
                    }
                }
            }
            format!("&{entity};")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_superscripts_and_inline_code() {
        let blocks = parse_html_blocks("<p>Constraint: <code>-10<sup>9</sup> &le; x &le; 10<sup>9</sup></code></p>");
        assert_eq!(blocks.len(), 1);
        let text = html_to_text("<p>Constraint: -10<sup>9</sup> &le; x &le; 10<sup>9</sup></p>");
        assert!(text.contains("10⁹"));
        assert!(text.contains("≤"));
    }

    #[test]
    fn extracts_image_diagrams() {
        let blocks = parse_html_blocks(
            r#"<p>See diagram:<img src="https://assets.leetcode.com/uploads/test.png" alt="Tree" /></p>"#,
        );
        let has_img = blocks.iter().any(|b| matches!(
            b,
            DocBlock::Image { url, alt }
                if url == "https://assets.leetcode.com/uploads/test.png" && alt == "Tree"
        ));
        assert!(has_img);
    }

    #[test]
    fn preserves_pre_example_blocks() {
        let blocks = parse_html_blocks("<pre><strong>Input:</strong> nums = [2,7,11,15]\n<strong>Output:</strong> [0,1]</pre>");
        assert_eq!(blocks.len(), 1);
        match &blocks[0] {
            DocBlock::CodeBlock(c) => {
                assert!(c.contains("Input: nums = [2,7,11,15]"));
                assert!(c.contains("Output: [0,1]"));
            }
            _ => panic!("expected CodeBlock"),
        }
    }
}
