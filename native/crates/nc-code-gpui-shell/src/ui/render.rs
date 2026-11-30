//! Root view: the app shell layout, main-pane header, empty state and the
//! selected task's trajectory timeline.

use gpui::{
    Animation, AnimationExt, AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, Styled, Window, WindowControlArea, div, px,
};

use super::ZcApp;
use super::widgets::{icon_button, icon_colored};
use crate::icons::IconName;
use crate::theme::Theme;

impl Render for ZcApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme();
        if self.onboarding_required == Some(true) {
            return self.render_onboarding(theme, cx).into_any_element();
        }
        div()
            .id("zcode-root")
            .font_family("Segoe UI")
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_size(px(14.))
            .child(render_caption(theme))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h(px(0.))
                    .child(self.render_sidebar(theme, cx))
                    .child(self.render_main(theme, window, cx)),
            )
            .into_any_element()
    }
}

/// Windows-style caption bar: a drag region plus native min/max/close
/// window-control areas, themed with the ported tokens.
fn render_caption(theme: Theme) -> AnyElement {
    div()
        .id("caption")
        .flex()
        .flex_row()
        .items_center()
        .h(px(36.))
        .flex_none()
        .bg(theme.panel)
        .border_b_1()
        .border_color(theme.border)
        .window_control_area(WindowControlArea::Drag)
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .pl_3()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(18.))
                        .h(px(18.))
                        .rounded(px(5.))
                        .bg(theme.brand)
                        .text_color(theme.foreground_inverse)
                        .text_size(px(11.))
                        .child("Z"),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme.foreground_subtle)
                        .child("ZCode"),
                ),
        )
        .child(div().flex_1())
        .child(caption_button(
            theme,
            "caption-min",
            IconName::Minus,
            WindowControlArea::Min,
        ))
        .child(caption_button(
            theme,
            "caption-max",
            IconName::Maximize,
            WindowControlArea::Max,
        ))
        .child(caption_close_button(theme))
        .into_any_element()
}

fn caption_button(
    theme: Theme,
    id: &'static str,
    icon: IconName,
    area: WindowControlArea,
) -> AnyElement {
    div()
        .id(SharedString::from(id))
        .window_control_area(area)
        .flex()
        .items_center()
        .justify_center()
        .w(px(44.))
        .h(px(36.))
        .text_color(theme.foreground_subtle)
        .hover(move |style| style.bg(theme.hover).text_color(theme.foreground))
        .child(icon_colored(theme, icon, px(13.), theme.foreground_subtle))
        .into_any_element()
}

fn caption_close_button(theme: Theme) -> AnyElement {
    div()
        .id("caption-close")
        .window_control_area(WindowControlArea::Close)
        .flex()
        .items_center()
        .justify_center()
        .w(px(44.))
        .h(px(36.))
        .text_color(theme.foreground_subtle)
        .hover(move |style| {
            style
                .bg(theme.destructive)
                .text_color(theme.destructive_foreground)
        })
        .child(icon_colored(
            theme,
            IconName::X,
            px(13.),
            theme.foreground_subtle,
        ))
        .into_any_element()
}

impl ZcApp {
    pub fn render_main(
        &mut self,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = self.selected_task.clone();
        let selected_title = self.selected_title();
        let status_word = self.selected_status_word();
        let busy = self.busy;

        let mut header = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_4()
            .h(px(48.))
            .flex_none()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.panel)
            .child(div().text_size(px(15.)).child(selected_title));
        if let Some(status_word) = status_word {
            header = header.child(
                div()
                    .text_size(px(12.))
                    .text_color(theme.foreground_subtlest)
                    .child(status_word),
            );
        }
        header = header.child(div().flex_1());
        if busy {
            header = header.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .text_size(px(12.))
                    .text_color(theme.foreground_subtle)
                    .child(
                        div()
                            .child(icon_colored(
                                theme,
                                IconName::Loader,
                                px(14.),
                                theme.foreground_subtle,
                            ))
                            .with_animation(
                                "header-busy",
                                Animation::new(std::time::Duration::from_millis(900)).repeat(),
                                |el, delta| el.opacity(0.3 + 0.7 * delta),
                            ),
                    )
                    .child("Working…"),
            );
        }
        header = header.child(icon_button(
            theme,
            "toggle-terminal",
            IconName::Terminal,
            cx.listener(|this, _event, window, cx| {
                this.toggle_terminal();
                if this.terminal_open {
                    window.focus(&this.terminal_focus.clone());
                }
                cx.notify();
            }),
        ));
        header = header.child(icon_button(
            theme,
            "toggle-git",
            IconName::GitBranch,
            cx.listener(|this, _event, _window, cx| {
                this.toggle_git();
                cx.notify();
            }),
        ));
        header = header.child(icon_button(
            theme,
            "toggle-settings",
            IconName::Settings,
            cx.listener(|this, _event, _window, cx| {
                this.toggle_settings();
                cx.notify();
            }),
        ));

        let body = match selected {
            Some(_) => self.render_trajectory(theme, cx),
            None => self.render_empty_state(theme),
        };

        let mut main = div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(theme.background)
            .child(header)
            .child(body);
        if self.terminal_open {
            main = main.child(self.render_terminal_pane(theme, cx));
        } else if self.git_open {
            main = main.child(self.render_git_pane(theme, window, cx));
        } else if self.settings_open {
            main = main.child(self.render_settings_pane(theme, window, cx));
        }
        if let Some(dialog) = self.render_interaction_dialog(theme, cx) {
            main = main.child(dialog);
        }
        main.child(self.render_composer(theme, window, cx))
            .into_any_element()
    }

    fn render_empty_state(&self, theme: Theme) -> AnyElement {
        // The React draft view is text-only: a time-bucketed greeting,
        // centered above the composer (ConversationDraftEmptyState.tsx — no
        // logo or icon).
        let greeting = self.t(crate::i18n::greeting_msg_for_hour(crate::i18n::local_hour()));
        div()
            .flex()
            .flex_col()
            .flex_1()
            .items_center()
            .justify_center()
            .px_8()
            .child(
                div()
                    .max_w(px(672.))
                    .text_size(px(24.))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child(greeting),
            )
            .into_any_element()
    }

    fn selected_title(&self) -> String {
        let selected = self.selected_task.clone();
        if let Some(id) = selected {
            if let Some(row) = self.tasks.iter().find(|row| row.id == id) {
                return row.title.clone();
            }
            return id;
        }
        "New task".to_string()
    }

    fn selected_status_word(&self) -> Option<String> {
        let selected = self.selected_task.clone()?;
        let row = self.tasks.iter().find(|row| row.id == selected)?;
        if row.status.is_empty() || row.status == "unknown" {
            return None;
        }
        Some(row.status.clone())
    }
}
