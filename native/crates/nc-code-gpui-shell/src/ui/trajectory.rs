//! The trajectory timeline: user/assistant turns rendered from the real
//! `zcode-task.getTaskSnapshot` messages, with thought blocks, expandable
//! tool-call cards and UTC timestamps, using the ported theme tokens and
//! lucide icons.

use gpui::{
    AnyElement, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};
use serde_json::Value;

use super::widgets::{icon_colored, status_color};
use super::{ChatTurn, FileChange, ToolChip, TurnRole, ZcApp};
use crate::diff::{DiffKind, DiffLine};
use crate::icons::IconName;
use crate::theme::Theme;

/// Tool inputs are protocol JSON; cap the rendered text so a huge argument
/// cannot stall the GPU text layout.
const MAX_TOOL_INPUT_CHARS: usize = 2_000;

impl ZcApp {
    pub fn render_trajectory(&mut self, theme: Theme, cx: &mut gpui::Context<Self>) -> AnyElement {
        let turns = self.turns.clone();
        let loading = self.turns_loading;
        let mut list = div()
            .id("trajectory")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .px_4()
            .py_4()
            .gap_3();
        if turns.is_empty() {
            list = list.child(
                div()
                    .py_4()
                    .text_size(px(13.))
                    .text_color(theme.foreground_subtlest)
                    .child(if loading {
                        "Loading conversation…"
                    } else {
                        "No messages yet. Type a prompt below to start this task."
                    }),
            );
        }
        for (index, turn) in turns.iter().enumerate() {
            list = list.child(self.render_turn(theme, turn, index, cx));
        }
        let file_changes = self.file_changes.clone();
        if !file_changes.is_empty() {
            let total_files: usize = file_changes.iter().map(|group| group.files.len()).sum();
            list = list.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .pt_2()
                    .child(icon_colored(
                        theme,
                        IconName::FileText,
                        px(14.),
                        theme.foreground_subtle,
                    ))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme.foreground_subtle)
                            .child(format!("Files changed ({total_files})")),
                    )
                    .child(div().flex_1()),
            );
            for group in file_changes.iter() {
                for (file_index, file) in group.files.iter().enumerate() {
                    list = list.child(self.render_file_card(
                        theme,
                        file,
                        group.turn_index,
                        file_index,
                        cx,
                    ));
                }
            }
        }
        list.into_any_element()
    }

    fn render_turn(
        &self,
        theme: Theme,
        turn: &ChatTurn,
        index: usize,
        cx: &mut gpui::Context<Self>,
    ) -> AnyElement {
        let (icon, label, icon_color, bubble_bg) = match turn.role {
            TurnRole::User => (IconName::User, "You", theme.trajectory_user, theme.accent),
            TurnRole::Assistant => (
                IconName::Bot,
                "ZCode",
                theme.trajectory_assistant,
                theme.card,
            ),
        };
        let turn_id = SharedString::from(format!("turn-{index}"));

        let mut header = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(icon_colored(theme, icon, px(16.), icon_color))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(theme.foreground_subtle)
                    .child(label),
            );
        if turn.timestamp.is_positive() {
            header = header.child(
                div()
                    .text_size(px(11.))
                    .text_color(theme.foreground_subtlest)
                    .child(Self::format_timestamp(turn.timestamp)),
            );
        }

        let mut bubble = div()
            .id(turn_id)
            .flex()
            .flex_col()
            .gap_2()
            .max_w(px(720.))
            .p_3()
            .rounded(px(10.))
            .border_1()
            .border_color(theme.border)
            .bg(bubble_bg)
            .child(header);
        if let Some(thought) = &turn.thought {
            bubble = bubble.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_2()
                    .rounded(px(8.))
                    .bg(theme.hover)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1()
                            .child(icon_colored(
                                theme,
                                IconName::Zap,
                                px(12.),
                                theme.trajectory_reasoning,
                            ))
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(theme.trajectory_reasoning)
                                    .child("Thinking"),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .italic()
                            .text_color(theme.foreground_subtle)
                            .child(thought.clone()),
                    ),
            );
        }
        if !turn.content.is_empty() {
            bubble = bubble.child(match turn.role {
                // Assistant answers render as markdown (the web app's
                // ai-elements Response); user text stays plain.
                TurnRole::Assistant => crate::markdown::render(theme, &turn.content),
                TurnRole::User => div()
                    .text_size(px(14.))
                    .text_color(theme.foreground)
                    .child(turn.content.clone())
                    .into_any_element(),
            });
        }
        if !turn.tools.is_empty() {
            let mut cards = div().flex().flex_col().gap_1();
            for (tool_index, tool) in turn.tools.iter().enumerate() {
                let key = format!("{index}/{tool_index}");
                cards = cards.child(self.render_tool_card(theme, tool, key, cx));
            }
            bubble = bubble.child(cards);
        }
        bubble.into_any_element()
    }

    /// One expandable tool-call card: status dot + name + status on the header
    /// row; the pretty-printed `input` JSON and the `error` line are revealed
    /// when the card is expanded (state in `ZcApp::expanded_tools`).
    fn render_tool_card(
        &self,
        theme: Theme,
        tool: &ToolChip,
        key: String,
        cx: &mut gpui::Context<Self>,
    ) -> AnyElement {
        let expanded = self.expanded_tools.contains(&key);
        let chevron = if expanded {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        let card_id = SharedString::from(format!("tool-{key}"));

        let toggle_key = key.clone();
        let header = div()
            .id(card_id)
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .cursor_pointer()
            .hover(move |style| style.bg(theme.selected))
            .on_click(cx.listener(move |this, _event, _window, cx| {
                this.toggle_tool(toggle_key.clone());
                cx.notify();
            }))
            .child(
                div()
                    .w(px(6.))
                    .h(px(6.))
                    .flex_none()
                    .rounded_full()
                    .bg(status_color(theme, &tool.status)),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(theme.foreground)
                    .child(tool.name.clone()),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(theme.foreground_subtlest)
                    .child(tool.status.clone()),
            )
            .child(div().flex_1())
            .child(icon_colored(
                theme,
                chevron,
                px(12.),
                theme.foreground_subtlest,
            ));

        let mut card = div()
            .flex()
            .flex_col()
            .rounded(px(8.))
            .border_1()
            .border_color(theme.border)
            .bg(theme.hover)
            .overflow_hidden()
            .child(header);
        if expanded {
            card = card.child(
                div()
                    .px_2()
                    .py_1()
                    .border_t_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .font_family("Consolas")
                            .text_size(px(11.))
                            .text_color(theme.foreground_subtle)
                            .child(Self::format_tool_input(&tool.input)),
                    ),
            );
            if let Some(error) = &tool.error {
                card = card.child(
                    div()
                        .px_2()
                        .py_1()
                        .border_t_1()
                        .border_color(theme.border)
                        .text_size(px(11.))
                        .text_color(theme.destructive)
                        .child(error.clone()),
                );
            }
        }
        card.into_any_element()
    }

    /// Pretty-print a tool `input` for the expanded card, capping the length.
    fn format_tool_input(input: &Value) -> String {
        match input {
            Value::Null => "(no input)".to_string(),
            Value::String(text) => Self::cap_text(text),
            other => match serde_json::to_string_pretty(other) {
                Ok(pretty) => Self::cap_text(&pretty),
                Err(_) => other.to_string(),
            },
        }
    }

    fn cap_text(text: &str) -> String {
        if text.len() <= MAX_TOOL_INPUT_CHARS {
            return text.to_string();
        }
        let mut end = MAX_TOOL_INPUT_CHARS;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        format!(
            "{}\n… truncated ({} chars total)",
            &text[..end],
            text.chars().count()
        )
    }

    /// UTC `YYYY-MM-DD HH:MM` for a unix-epoch millisecond timestamp (the
    /// transcript's `createdAt`). No timezone database is embedded; the desktop
    /// shell displays UTC until the i18n milestone adds locale formatting.
    fn format_timestamp(ms: i64) -> String {
        if !ms.is_positive() {
            return String::new();
        }
        let secs = ms / 1000;
        let days = secs.div_euclid(86_400);
        let rem = secs.rem_euclid(86_400);
        let hour = rem / 3_600;
        let minute = (rem % 3_600) / 60;
        let (year, month, day) = Self::civil_from_days(days);
        format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}")
    }

    /// Days since 1970-01-01 → (year, month, day) in the proleptic Gregorian
    /// calendar (Howard Hinnant's `civil_from_days`).
    fn civil_from_days(days: i64) -> (i64, u32, u32) {
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
        let year = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let year = if month <= 2 { year + 1 } else { year };
        (year, month, day)
    }

    /// One changed file: a header with path and +/- counts; expanding reveals
    /// the unified line diff rendered with the diff-added/removed tokens.
    fn render_file_card(
        &self,
        theme: Theme,
        file: &FileChange,
        turn_index: usize,
        file_index: usize,
        cx: &mut gpui::Context<Self>,
    ) -> AnyElement {
        let key = format!("fc-{turn_index}-{file_index}");
        let expanded = self.expanded_tools.contains(&key);
        let chevron = if expanded {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        let toggle_key = key.clone();
        let header = div()
            .id(SharedString::from(format!("card-{key}")))
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .cursor_pointer()
            .hover(move |style| style.bg(theme.selected))
            .on_click(cx.listener(move |this, _event, _window, cx| {
                this.toggle_tool(toggle_key.clone());
                cx.notify();
            }))
            .child(icon_colored(
                theme,
                IconName::FileText,
                px(12.),
                theme.foreground_subtle,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(11.))
                    .text_color(theme.foreground)
                    .child(file.path.clone()),
            )
            .child(
                div()
                    .text_size(px(10.))
                    .text_color(theme.foreground_subtlest)
                    .child(format!("turn {}", turn_index + 1)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .child(icon_colored(
                        theme,
                        IconName::Plus,
                        px(10.),
                        theme.diff_added,
                    ))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.diff_added)
                            .child(format!("{}", file.added)),
                    )
                    .child(icon_colored(
                        theme,
                        IconName::Minus,
                        px(10.),
                        theme.diff_removed,
                    ))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.diff_removed)
                            .child(format!("{}", file.removed)),
                    ),
            )
            .child(icon_colored(
                theme,
                chevron,
                px(12.),
                theme.foreground_subtlest,
            ));

        let mut card = div()
            .flex()
            .flex_col()
            .rounded(px(8.))
            .border_1()
            .border_color(theme.border)
            .overflow_hidden()
            .child(header);
        if expanded {
            let mut body = div()
                .flex()
                .flex_col()
                .border_t_1()
                .border_color(theme.border)
                .bg(theme.panel);
            for line in &file.lines {
                body = body.child(render_diff_row(theme, line));
            }
            card = card.child(body);
        }
        card.into_any_element()
    }
}

/// One unified-diff line: old/new line-number gutter plus the monospace text,
/// tinted with the diff-added/removed tokens.
fn render_diff_row(theme: Theme, line: &DiffLine) -> AnyElement {
    let (bg, text_color, old_no, new_no) = match &line.kind {
        DiffKind::Added => (
            theme.diff_added_tint,
            theme.diff_added_foreground,
            None,
            line.new_no,
        ),
        DiffKind::Removed => (
            theme.diff_removed_tint,
            theme.diff_removed_foreground,
            line.old_no,
            None,
        ),
        DiffKind::Context => (
            theme.background,
            theme.foreground_subtle,
            line.old_no,
            line.new_no,
        ),
    };
    div()
        .flex()
        .flex_row()
        .bg(bg)
        .child(
            div()
                .w(px(38.))
                .flex_none()
                .px_1()
                .text_size(px(10.))
                .text_right()
                .text_color(theme.foreground_subtlest)
                .child(old_no.map(|no| no.to_string()).unwrap_or_default()),
        )
        .child(
            div()
                .w(px(38.))
                .flex_none()
                .px_1()
                .text_size(px(10.))
                .text_right()
                .text_color(theme.foreground_subtlest)
                .child(new_no.map(|no| no.to_string()).unwrap_or_default()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .px_1()
                .font_family("Consolas")
                .text_size(px(11.))
                .text_color(text_color)
                .child(line.text.clone()),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_known_utc_timestamps() {
        assert_eq!(ZcApp::format_timestamp(0), "");
        assert_eq!(ZcApp::format_timestamp(-5), "");
        // 1970-01-01T00:01:40Z
        assert_eq!(ZcApp::format_timestamp(100_000), "1970-01-01 00:01");
        // 2023-11-14T22:13:20Z
        assert_eq!(
            ZcApp::format_timestamp(1_700_000_000_000),
            "2023-11-14 22:13"
        );
        // Unix time 2e9 = 2033-05-18T03:33:20Z.
        assert_eq!(
            ZcApp::format_timestamp(2_000_000_000_000),
            "2033-05-18 03:33"
        );
        // Leap-day boundary: 2024-02-29T12:00:00Z.
        assert_eq!(
            ZcApp::format_timestamp(1_709_208_000_000),
            "2024-02-29 12:00"
        );
    }

    #[test]
    fn tool_input_rendering_covers_null_text_and_objects() {
        assert_eq!(ZcApp::format_tool_input(&Value::Null), "(no input)");
        assert_eq!(
            ZcApp::format_tool_input(&Value::String("plain".into())),
            "plain"
        );
        let object = serde_json::json!({"path": "a.rs", "line": 3});
        let pretty = ZcApp::format_tool_input(&object);
        assert!(pretty.contains("\"path\": \"a.rs\""), "{pretty}");
        assert!(pretty.contains("\"line\": 3"), "{pretty}");
    }

    #[test]
    fn oversized_tool_input_is_truncated_honestly() {
        let big = Value::String("x".repeat(MAX_TOOL_INPUT_CHARS + 500));
        let rendered = ZcApp::format_tool_input(&big);
        assert!(rendered.starts_with("xxx"), "starts with content");
        assert!(rendered.contains("truncated"), "{rendered}");
        assert!(rendered.len() < MAX_TOOL_INPUT_CHARS + 100);
    }
}
