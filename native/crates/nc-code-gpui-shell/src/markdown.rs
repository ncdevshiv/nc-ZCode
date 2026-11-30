//! A dependency-free markdown subset renderer for assistant turns — the GPUI
//! analog of the web app's ai-elements `Response` (Streamdown) for the constructs
//! model answers actually use: headings, paragraphs, fenced code blocks,
//! ordered/unordered lists, blockquotes, plus inline bold/italic/code/links.
//! Tables, math and raw HTML are intentionally not supported (rendered as
//! plain text). Pure parsing is unit-tested; rendering maps the blocks onto
//! the ported theme tokens.

use gpui::{AnyElement, IntoElement, ParentElement, Styled, div, px};

use crate::theme::Theme;

/// A block-level markdown construct.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Paragraph(String),
    Heading(u8, String),
    Code {
        language: Option<String>,
        code: String,
    },
    ListItem(u64, String),
    Quote(String),
}

/// An inline markdown span.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Span {
    Text(String),
    Bold(String),
    Italic(String),
    Code(String),
    Link(String, String),
}

/// Parse a markdown document into blocks (line-based subset).
pub fn parse(text: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut paragraph: Vec<String> = Vec::new();
    let flush = |paragraph: &mut Vec<String>, blocks: &mut Vec<Block>| {
        if !paragraph.is_empty() {
            blocks.push(Block::Paragraph(paragraph.join("\n")));
            paragraph.clear();
        }
    };

    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("```") {
            // Fenced code: consume until the closing fence.
            flush(&mut paragraph, &mut blocks);
            let language = rest.trim().to_string();
            let mut code: Vec<String> = Vec::new();
            for line in lines.by_ref() {
                if line.trim().starts_with("```") {
                    break;
                }
                code.push(line.to_string());
            }
            blocks.push(Block::Code {
                language: (!language.is_empty()).then_some(language),
                code: code.join("\n"),
            });
            continue;
        }
        if trimmed.is_empty() {
            flush(&mut paragraph, &mut blocks);
            continue;
        }
        if trimmed.starts_with('#') {
            let level = trimmed.chars().take_while(|c| *c == '#').count();
            if (1..=6).contains(&level) {
                let heading = trimmed[level..].trim();
                if !heading.is_empty() {
                    flush(&mut paragraph, &mut blocks);
                    blocks.push(Block::Heading(level as u8, heading.to_string()));
                    continue;
                }
            }
        }
        if let Some(rest) = trimmed.strip_prefix("> ") {
            flush(&mut paragraph, &mut blocks);
            blocks.push(Block::Quote(rest.trim().to_string()));
            continue;
        }
        if trimmed == ">" {
            flush(&mut paragraph, &mut blocks);
            blocks.push(Block::Quote(String::new()));
            continue;
        }
        if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            flush(&mut paragraph, &mut blocks);
            blocks.push(Block::ListItem(0, rest.trim().to_string()));
            continue;
        }
        // "1. " style ordered items (any digit run).
        let digits = trimmed.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits > 0 {
            let rest = &trimmed[digits..];
            if let Some(item) = rest.strip_prefix(". ") {
                flush(&mut paragraph, &mut blocks);
                let number: u64 = trimmed[..digits].parse().unwrap_or(1);
                blocks.push(Block::ListItem(number, item.trim().to_string()));
                continue;
            }
        }
        paragraph.push(trimmed.to_string());
    }
    flush(&mut paragraph, &mut blocks);
    blocks
}

/// Split inline text into styled spans (`**bold**`, `*italic*`, `` `code` ``,
/// `[label](url)`). Unmatched markers stay literal text.
pub fn parse_inline(text: &str) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("**")
            && let Some(end) = after.find("**")
        {
            let inner = &after[..end];
            if !inner.is_empty() {
                if !plain.is_empty() {
                    spans.push(Span::Text(std::mem::take(&mut plain)));
                }
                spans.push(Span::Bold(inner.to_string()));
                rest = &after[end + 2..];
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix('`')
            && let Some(end) = after.find('`')
        {
            let inner = &after[..end];
            if !inner.is_empty() {
                if !plain.is_empty() {
                    spans.push(Span::Text(std::mem::take(&mut plain)));
                }
                spans.push(Span::Code(inner.to_string()));
                rest = &after[end + 1..];
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix('[')
            && let Some(close) = after.find(']')
            && let Some(url_part) = after[close + 1..].strip_prefix('(')
            && let Some(url_end) = url_part.find(')')
        {
            let label = &after[..close];
            let url = &url_part[..url_end];
            if !label.is_empty() && !url.is_empty() {
                if !plain.is_empty() {
                    spans.push(Span::Text(std::mem::take(&mut plain)));
                }
                spans.push(Span::Link(label.to_string(), url.to_string()));
                rest = &url_part[url_end + 1..];
                continue;
            }
        }
        if !rest.starts_with("**")
            && let Some(after) = rest.strip_prefix('*')
            && let Some(end) = after.find('*')
        {
            let inner = &after[..end];
            if !inner.is_empty() && !inner.contains("**") {
                if !plain.is_empty() {
                    spans.push(Span::Text(std::mem::take(&mut plain)));
                }
                spans.push(Span::Italic(inner.to_string()));
                rest = &after[end + 1..];
                continue;
            }
        }
        let ch = rest.chars().next().expect("non-empty rest");
        plain.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    if !plain.is_empty() {
        spans.push(Span::Text(plain));
    }
    spans
}

/// Render a markdown document with the shell's theme tokens.
pub fn render(theme: Theme, text: &str) -> AnyElement {
    let blocks = parse(text);
    if blocks.is_empty() {
        return div()
            .text_size(px(14.))
            .child(text.to_string())
            .into_any_element();
    }
    let mut column = div().flex().flex_col().gap_2();
    for block in blocks {
        column = match block {
            Block::Paragraph(content) => column.child(inline_row(theme, &content, 14., false)),
            Block::Heading(level, content) => {
                let size = match level {
                    1 => 20.,
                    2 => 17.,
                    3 => 15.,
                    _ => 14.,
                };
                column.child(inline_row(theme, &content, size, true))
            }
            Block::Code { language, code } => {
                let mut block = div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_2()
                    .rounded(px(6.))
                    .bg(theme.hover);
                if let Some(language) = language {
                    block = block.child(
                        div()
                            .text_size(px(10.))
                            .text_color(theme.foreground_subtlest)
                            .child(language),
                    );
                }
                block = block.child(
                    div()
                        .font_family("Consolas")
                        .text_size(px(12.))
                        .text_color(theme.foreground)
                        .child(code),
                );
                column.child(block)
            }
            Block::ListItem(number, content) => {
                let marker = if number == 0 {
                    "•".to_string()
                } else {
                    format!("{number}.")
                };
                let mut row = div().flex().flex_row().gap_2();
                row = row.child(
                    div()
                        .text_size(px(14.))
                        .text_color(theme.foreground_subtle)
                        .child(marker),
                );
                row = row.child(inline_row(theme, &content, 14., false));
                column.child(row)
            }
            Block::Quote(content) => column.child(
                div()
                    .border_l_2()
                    .border_color(theme.border_hover)
                    .pl_2()
                    .py_1()
                    .child(inline_row(theme, &content, 13., false)),
            ),
        };
    }
    column.into_any_element()
}

/// One line of inline spans rendered as wrapped styled text.
fn inline_row(theme: Theme, text: &str, size: f32, bold: bool) -> AnyElement {
    let mut row = div().flex().flex_row().flex_wrap().text_size(px(size));
    let spans = parse_inline(text);
    for span in spans {
        match span {
            Span::Text(content) => {
                row = row.child(styled_span(theme, &content, size, bold, false, false));
            }
            Span::Bold(content) => {
                row = row.child(styled_span(theme, &content, size, true, false, false));
            }
            Span::Italic(content) => {
                row = row.child(styled_span(theme, &content, size, bold, true, false));
            }
            Span::Code(content) => {
                row = row.child(
                    div()
                        .px_1()
                        .rounded(px(3.))
                        .bg(theme.hover)
                        .font_family("Consolas")
                        .text_size(px(size - 1.))
                        .text_color(theme.foreground)
                        .child(content),
                );
            }
            Span::Link(label, url) => {
                row = row.child(
                    div()
                        .text_color(theme.trajectory_reasoning)
                        .child(format!("{label} ({url})")),
                );
            }
        }
    }
    row.into_any_element()
}

fn styled_span(
    theme: Theme,
    content: &str,
    size: f32,
    bold: bool,
    italic: bool,
    _underline: bool,
) -> AnyElement {
    let mut span = div().text_size(px(size)).text_color(theme.foreground);
    if bold {
        span = span.font_weight(gpui::FontWeight::BOLD);
    }
    if italic {
        span = span.italic();
    }
    span.child(content.to_string()).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fenced_code_headings_lists_quotes_and_paragraphs() {
        let text = "# Title\n\nSome intro text\nspread over lines.\n\n```rust\nfn main() {}\n```\n\n- first\n- second\n\n1. one\n2. two\n\n> quoted note\n\nAfter the quote.";
        let blocks = parse(text);
        assert_eq!(
            blocks,
            vec![
                Block::Heading(1, "Title".into()),
                Block::Paragraph("Some intro text\nspread over lines.".into()),
                Block::Code {
                    language: Some("rust".into()),
                    code: "fn main() {}".into()
                },
                Block::ListItem(0, "first".into()),
                Block::ListItem(0, "second".into()),
                Block::ListItem(1, "one".into()),
                Block::ListItem(2, "two".into()),
                Block::Quote("quoted note".into()),
                Block::Paragraph("After the quote.".into()),
            ]
        );
    }

    #[test]
    fn inline_spans_cover_bold_italic_code_and_links() {
        assert_eq!(
            parse_inline("plain **bold** and *ital* and `code` and [label](https://x.y) end"),
            vec![
                Span::Text("plain ".into()),
                Span::Bold("bold".into()),
                Span::Text(" and ".into()),
                Span::Italic("ital".into()),
                Span::Text(" and ".into()),
                Span::Code("code".into()),
                Span::Text(" and ".into()),
                Span::Link("label".into(), "https://x.y".into()),
                Span::Text(" end".into()),
            ]
        );
        // Unmatched markers stay literal.
        assert_eq!(parse_inline("a * b"), vec![Span::Text("a * b".into())]);
    }
}
