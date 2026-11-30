//! The composer: the prompt input at the bottom of the window.
//!
//! GPUI ships no general-purpose text input widget, so this implements the
//! subset the shell needs: character entry, backspace, shift+Enter newlines,
//! submit on Enter, a blinking caret and a send button. All state lives in
//! `ZcApp`; submitted prompts create/continue real tasks through the backend.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, Context, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, StatefulInteractiveElement, Styled, Window, div, px,
};

use super::ZcApp;
use super::widgets::icon_colored;
use crate::icons::IconName;
use crate::theme::Theme;

const MAX_COMPOSER_CHARS: usize = 8_000;

impl ZcApp {
    /// Key handling for the focused composer. Bound with `on_key_down` on the
    /// composer element in `render_composer`.
    pub fn composer_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let modifiers = &event.keystroke.modifiers;
        match key {
            "enter" if modifiers.shift => push_str(&mut self.composer, "\n"),
            "enter" => self.submit_composer(),
            "backspace" => {
                self.composer.pop();
            }
            "space" => push_char(&mut self.composer, ' '),
            "escape" => {}
            // Let shortcuts with modifiers pass through; plain characters are
            // appended to the draft.
            _ if modifiers.control || modifiers.alt => {}
            _ => {
                if key.len() == 1 {
                    let ch = key.chars().next().expect("single-char key");
                    push_char(&mut self.composer, ch);
                }
            }
        }
        cx.notify();
    }

    pub fn render_composer(
        &mut self,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let focused = self.composer_focus.is_focused(window);
        let can_send = !self.composer.trim().is_empty() && !self.busy;
        let draft = self.composer.clone();
        // chatPlaceholder.ts: no history → newTask, history + idle → followUpAsk.
        let placeholder = if self.selected_task.is_some() {
            self.t(crate::i18n::Msg::PlaceholderFollowUpAsk)
        } else {
            self.t(crate::i18n::Msg::PlaceholderNewTask)
        };
        // The workspace chip shows the shell's registered workspace name.
        let workspace_label = self
            .home_workspace
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or("workspace")
            .to_string();

        let send_icon = if self.busy {
            icon_colored(theme, IconName::Loader, px(16.), theme.foreground_subtlest)
        } else {
            icon_colored(
                theme,
                IconName::ArrowUp,
                px(16.),
                if can_send {
                    theme.foreground_inverse
                } else {
                    theme.foreground_subtlest
                },
            )
        };

        let send_base = div()
            .flex()
            .items_center()
            .justify_center()
            .w(px(28.))
            .h(px(28.))
            .rounded(px(8.))
            .flex_none()
            .cursor_pointer()
            .child(send_icon);
        let send_button: AnyElement = if self.busy {
            send_base
                .id("composer-send")
                .bg(theme.brand)
                .with_animation(
                    "composer-busy",
                    Animation::new(Duration::from_millis(1000)).repeat(),
                    |el, delta| el.opacity(0.4 + 0.6 * delta),
                )
                .into_any_element()
        } else {
            // ConversationComposer.tsx:2087-2098 — the send button is always
            // brand-colored; disabled = 50% opacity, not a different color.
            let mut button = send_base
                .id("composer-send")
                .bg(theme.brand)
                .opacity(if can_send { 1.0 } else { 0.5 });
            if can_send {
                button = button.hover(|style| style.opacity(0.8));
            }
            button
                .on_click(cx.listener(|this, _event, _window, cx| {
                    this.submit_composer();
                    cx.notify();
                }))
                .into_any_element()
        };

        let mut text_line = div().flex().flex_row().items_center().min_h(px(20.));
        if draft.is_empty() {
            text_line = text_line.child(
                div()
                    .text_size(px(14.))
                    .text_color(theme.foreground_subtlest)
                    .child(placeholder),
            );
        } else {
            text_line = text_line.child(
                div()
                    .text_size(px(14.))
                    .text_color(theme.foreground)
                    .child(draft),
            );
        }
        if focused && !self.busy {
            text_line = text_line.child(
                div()
                    .w(px(2.))
                    .h(px(16.))
                    .ml(px(1.))
                    .rounded(px(1.))
                    .bg(theme.foreground)
                    .flex_none()
                    .with_animation(
                        "composer-caret",
                        Animation::new(Duration::from_millis(900)).repeat(),
                        |el, delta| el.opacity(if delta < 0.5 { 1.0 } else { 0.0 }),
                    ),
            );
        }

        div()
            .px_4()
            .py_3()
            .border_t_1()
            .border_color(theme.border)
            .flex_none()
            .bg(theme.panel)
            .child(
                div()
                    .max_w(px(672.))
                    .mx_auto()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        // The React composer's context row: workspace and
                        // branch chips above the input (ConversationComposer).
                        div().flex().flex_row().items_center().gap_2().child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1()
                                .px_2()
                                .py_1()
                                .rounded(px(6.))
                                .bg(theme.hover)
                                .text_size(px(11.))
                                .text_color(theme.foreground_subtle)
                                .child(icon_colored(
                                    theme,
                                    IconName::Folder,
                                    px(12.),
                                    theme.foreground_subtlest,
                                ))
                                .child(workspace_label),
                        ),
                    )
                    .child(
                        div()
                            .id("composer")
                            .flex()
                            .flex_row()
                            .items_end()
                            .gap_2()
                            .px_3()
                            .py_2()
                            .w_full()
                            .bg(theme.input)
                            .border_1()
                            .border_color(if focused {
                                theme.border_hover
                            } else {
                                theme.border
                            })
                            .rounded(px(12.))
                            .track_focus(&self.composer_focus)
                            .on_click(cx.listener(|this, _event, window, _cx| {
                                window.focus(&this.composer_focus.clone());
                            }))
                            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _window, cx| {
                                this.composer_key(event, cx);
                            }))
                            .child(div().flex_1().min_w_0().child(text_line))
                            .child(send_button),
                    ),
            )
            .into_any_element()
    }
}

fn push_char(buffer: &mut String, ch: char) {
    push_str(buffer, &ch.to_string());
}

fn push_str(buffer: &mut String, text: &str) {
    if buffer.len() + text.len() <= MAX_COMPOSER_CHARS {
        buffer.push_str(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composer_char_budget_is_enforced() {
        let mut buffer = "x".repeat(MAX_COMPOSER_CHARS);
        push_char(&mut buffer, 'y');
        assert_eq!(buffer.len(), MAX_COMPOSER_CHARS);
        buffer.pop();
        push_char(&mut buffer, 'y');
        assert_eq!(buffer.len(), MAX_COMPOSER_CHARS);
        let mut buffer = String::new();
        push_str(&mut buffer, "héllo");
        assert_eq!(buffer, "héllo");
    }
}
