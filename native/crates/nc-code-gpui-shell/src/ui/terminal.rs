//! The bottom terminal dock: a real PTY shell driven through the `terminal`
//! channel (`create`/`write`/`resize`/`dispose` + the `onDynamicData` /
//! `onDynamicExit` dynamic events).
//!
//! The renderer shows plain text: ANSI escape sequences (SGR colors, cursor
//! moves, OSC title changes) are stripped from the PTY stream, which keeps the
//! dock readable without a full xterm-256color emulator.

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, div, px,
};

use super::ZcApp;
use super::widgets::icon_colored;
use crate::icons::IconName;
use crate::theme::Theme;

/// Terminal buffer cap (display lines).
const MAX_TERMINAL_LINES: usize = 500;

/// Remove ANSI escape sequences (CSI, OSC, misc two-byte escapes) and control
/// characters except `\n` and `\t` from a PTY chunk, for plain-text display.
pub fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' => match chars.next() {
                Some('[') => {
                    // CSI: parameter + intermediate bytes, then one final byte.
                    for next in chars.by_ref() {
                        if ('0'..='?').contains(&next) || (' '..='/').contains(&next) {
                            continue;
                        }
                        break;
                    }
                }
                Some(']') => {
                    // OSC: terminated by BEL or by ESC \.
                    for next in chars.by_ref() {
                        if next == '\x07' {
                            break;
                        }
                        if next == '\x1b' {
                            chars.next();
                            break;
                        }
                    }
                }
                _ => {}
            },
            '\n' | '\t' => out.push(c),
            c if c.is_control() => {}
            other => out.push(other),
        }
    }
    out
}

/// Append a PTY chunk to the display buffer, carrying a partial trailing line
/// across chunks and capping the buffer.
pub fn append_output(lines: &mut Vec<String>, tail: &mut String, chunk: &str) {
    let cleaned = strip_ansi(chunk);
    let mut combined = std::mem::take(tail);
    combined.push_str(&cleaned);
    let mut parts: Vec<&str> = combined.split('\n').collect();
    *tail = parts.pop().unwrap_or("").to_string();
    for part in parts {
        lines.push(part.to_string());
    }
    while lines.len() > MAX_TERMINAL_LINES {
        lines.remove(0);
    }
}

impl ZcApp {
    pub fn render_terminal_pane(&mut self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let output = self.terminal_lines.join("\n");
        let tail = self.terminal_tail.clone();
        let mut body = output;
        if !tail.is_empty() {
            body.push('\n');
            body.push_str(&tail);
        }

        let mut header = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_3()
            .h(px(32.))
            .flex_none()
            .border_b_1()
            .border_color(theme.border)
            .child(icon_colored(
                theme,
                IconName::Terminal,
                px(14.),
                theme.foreground_subtle,
            ))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(theme.foreground_subtle)
                    .child(self.t(crate::i18n::Msg::TerminalTitle)),
            )
            .child(div().flex_1());
        header = header.child(
            div()
                .id("terminal-close")
                .flex()
                .items_center()
                .justify_center()
                .w(px(22.))
                .h(px(22.))
                .rounded(px(5.))
                .cursor_pointer()
                .text_color(theme.foreground_subtle)
                .hover(move |style| style.bg(theme.hover).text_color(theme.foreground))
                .on_click(cx.listener(|this, _event, _window, cx| {
                    this.toggle_terminal();
                    cx.notify();
                }))
                .child(icon_colored(
                    theme,
                    IconName::X,
                    px(13.),
                    theme.foreground_subtle,
                )),
        );

        div()
            .id("terminal-pane")
            .track_focus(&self.terminal_focus)
            .on_click(cx.listener(|this, _event, window, _cx| {
                window.focus(&this.terminal_focus.clone());
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _window, cx| {
                this.terminal_key(event, cx);
            }))
            .flex()
            .flex_col()
            .h(px(240.))
            .flex_none()
            .border_t_1()
            .border_color(theme.border)
            .bg(theme.sidebar)
            .child(header)
            .child(
                div()
                    .id("terminal-output")
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .px_3()
                    .py_2()
                    .font_family("Consolas")
                    .text_size(px(12.))
                    .text_color(theme.foreground)
                    .child(SharedString::from(body)),
            )
            .into_any_element()
    }

    /// Keystrokes are forwarded to the PTY as terminal input bytes. Only keys
    /// with a real wire mapping are sent; everything else is ignored.
    pub fn terminal_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if self.terminal_id.is_none() {
            return;
        }
        let key = event.keystroke.key.as_str();
        let modifiers = &event.keystroke.modifiers;
        let data = match key {
            "enter" => Some("\r".to_string()),
            "backspace" => Some("\x08".to_string()),
            "tab" => Some("\t".to_string()),
            "space" => Some(" ".to_string()),
            "up" => Some("\x1b[A".to_string()),
            "down" => Some("\x1b[B".to_string()),
            "right" => Some("\x1b[C".to_string()),
            "left" => Some("\x1b[D".to_string()),
            "home" => Some("\x1b[H".to_string()),
            "end" => Some("\x1b[F".to_string()),
            "c" if modifiers.control => Some("\x03".to_string()),
            "d" if modifiers.control => Some("\x04".to_string()),
            _ if modifiers.control || modifiers.alt => None,
            _ if key.len() == 1 => Some(key.to_string()),
            _ => None,
        };
        if let Some(data) = data {
            self.write_terminal(data);
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_ansi_removes_sgr_cursor_and_osc_sequences() {
        assert_eq!(strip_ansi("\x1b[31mred\x1b[0m"), "red");
        assert_eq!(strip_ansi("\x1b[2J\x1b[Hclear"), "clear");
        assert_eq!(strip_ansi("\x1b]0;title\x07after"), "after");
        assert_eq!(strip_ansi("\x1b]0;title\x1b\\after"), "after");
        assert_eq!(strip_ansi("plain"), "plain");
    }

    #[test]
    fn strip_ansi_keeps_newlines_and_tabs_but_drops_cr_and_nul() {
        assert_eq!(strip_ansi("a\r\nb\tc\rd"), "a\nb\tcd");
        assert_eq!(strip_ansi("a\x00b\x07c"), "abc");
    }

    #[test]
    fn append_output_splits_lines_and_carries_the_tail() {
        let mut lines: Vec<String> = Vec::new();
        let mut tail = String::new();
        append_output(&mut lines, &mut tail, "hel");
        assert!(lines.is_empty());
        assert_eq!(tail, "hel");
        append_output(&mut lines, &mut tail, "lo\nwo");
        assert_eq!(lines, vec!["hello".to_string()]);
        assert_eq!(tail, "wo");
        append_output(&mut lines, &mut tail, "rld\n");
        assert_eq!(lines, vec!["hello".to_string(), "world".to_string()]);
        assert_eq!(tail, "");
    }

    #[test]
    fn append_output_caps_the_buffer() {
        let mut lines: Vec<String> = Vec::new();
        let mut tail = String::new();
        for i in 0..(MAX_TERMINAL_LINES + 20) {
            append_output(&mut lines, &mut tail, &format!("line-{i}\n"));
        }
        assert_eq!(lines.len(), MAX_TERMINAL_LINES);
        assert_eq!(lines[0], "line-20");
        assert_eq!(lines.last().unwrap(), "line-519");
    }

    #[test]
    fn append_output_strips_ansi_before_buffering() {
        let mut lines: Vec<String> = Vec::new();
        let mut tail = String::new();
        append_output(&mut lines, &mut tail, "\x1b[31merr\x1b[0m\n");
        assert_eq!(lines, vec!["err".to_string()]);
    }
}
