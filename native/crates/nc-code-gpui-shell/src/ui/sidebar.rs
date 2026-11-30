//! The left sidebar: brand header, the real task list returned by
//! `agent.listTasks`, and the footer with connection status, error banner
//! and theme toggle.

use gpui::{
    Animation, AnimationExt, AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, div, px,
};

use super::ZcApp;
use super::widgets::{icon, icon_button, icon_colored};
use crate::icons::IconName;
use crate::rpc::ConnectionStatus;
use crate::theme::Theme;
use crate::ui::TaskRow;

impl ZcApp {
    pub fn render_sidebar(&mut self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let tasks = self.tasks.clone();
        let selected = self.selected_task.clone();
        let status_label: String = match &self.status {
            ConnectionStatus::Connected => "Connected".to_string(),
            ConnectionStatus::Connecting => self.t(crate::i18n::Msg::Connecting),
            ConnectionStatus::Disconnected(_) => self.t(crate::i18n::Msg::NotConnected),
        };
        let status_rgba = status_rgba(theme, &self.status);
        let status_live = matches!(self.status, ConnectionStatus::Connecting);
        let mode_icon = match self.mode {
            crate::theme::ThemeMode::Light => IconName::Sun,
            crate::theme::ThemeMode::Dark => IconName::Moon,
        };
        let mode_label = self.locale().theme_mode_label(self.mode);
        let locale_label = self.locale_label();
        let empty_label = self.t(crate::i18n::Msg::NoTasks);

        // Fixed action rows above the task list (the React sidebar's quick
        // actions): New task / Search / Automations / Plugin Marketplace.
        let actions: [(IconName, &str, &str); 4] = [
            (IconName::Plus, "new-task-action", "New task"),
            (IconName::Search, "search-action", "Search"),
            (IconName::Clock, "automations-action", "Automations"),
            (
                IconName::MessageSquare,
                "plugins-action",
                "Plugin Marketplace",
            ),
        ];
        let mut action_list = div().flex().flex_col().gap_1().px_2().pt_2().flex_none();
        for (icon_name, action_id, label) in actions {
            let row = div()
                .id(SharedString::from(action_id))
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .pl(px(10.))
                .pr(px(4.))
                .py(px(4.))
                .rounded(px(8.))
                .cursor_pointer()
                .text_color(theme.foreground)
                .hover(move |style| style.bg(theme.hover));
            let row = if action_id == "new-task-action" {
                row.on_click(cx.listener(|this, _event, window, cx| {
                    this.new_task();
                    window.focus(&this.composer_focus.clone());
                    cx.notify();
                }))
            } else {
                row
            };
            action_list = action_list.child(
                row.child(icon_colored(
                    theme,
                    icon_name,
                    px(16.),
                    theme.foreground_subtle,
                ))
                .child(div().text_size(px(14.)).child(label)),
            );
        }

        let mut header = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_3()
            .h(px(48.))
            .flex_none()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(22.))
                    .h(px(22.))
                    .rounded(px(6.))
                    .bg(theme.brand)
                    .text_color(theme.foreground_inverse)
                    .text_size(px(13.))
                    .child("Z"),
            )
            .child(div().text_size(px(15.)).child("ZCode"))
            .child(div().flex_1());
        header = header.child(icon_button(
            theme,
            "new-task",
            IconName::Plus,
            cx.listener(|this, _event, window, cx| {
                this.new_task();
                window.focus(&this.composer_focus.clone());
                cx.notify();
            }),
        ));

        // Group the tasks by project, like the React sidebar's project
        // sections; a None project shares one "Tasks" bucket.
        let mut groups: Vec<(Option<String>, Vec<&TaskRow>)> = Vec::new();
        for task in &tasks {
            let key = task.project.clone();
            if let Some(group) = groups.iter_mut().find(|(group_key, _)| *group_key == key) {
                group.1.push(task);
            } else {
                groups.push((key, vec![task]));
            }
        }

        let mut list = div()
            .id("task-list")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .px_2()
            .py_2()
            .gap_1();
        if tasks.is_empty() {
            list = list.child(
                div()
                    .px_2()
                    .py_3()
                    .text_size(px(12.))
                    .text_color(theme.foreground_subtlest)
                    .child(match self.status {
                        ConnectionStatus::Connected => empty_label,
                        _ => "Waiting for the backend connection…".to_string(),
                    }),
            );
        }
        for (project, rows) in &groups {
            if let Some(project) = project {
                list = list.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .px_2()
                        .pt_2()
                        .pb_1()
                        .child(icon_colored(
                            theme,
                            IconName::Folder,
                            px(12.),
                            theme.foreground_subtlest,
                        ))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme.foreground_subtle)
                                .child(project.clone()),
                        ),
                );
            }
            for task in rows {
                list = list.child(self.render_task_row(theme, task, selected.as_deref(), cx));
            }
        }

        // Profile footer row (WorkspaceSidebarFooter.tsx): avatar + name on
        // the left, a settings gear on the right; connection state + locale +
        // theme stay in this footer as the shell's compact status line.
        let mut footer = div()
            .flex()
            .flex_col()
            .gap_2()
            .px_3()
            .pt_2()
            .pb_3()
            .flex_none()
            .border_t_1()
            .border_color(theme.border);
        if self.error.is_some() {
            footer = footer.child(self.render_error_banner(theme, cx));
        }
        footer = footer.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(24.))
                        .h(px(24.))
                        .rounded_full()
                        .bg(theme.hover)
                        .child(icon_colored(
                            theme,
                            IconName::User,
                            px(14.),
                            theme.foreground_subtle,
                        )),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(14.))
                        .text_color(theme.foreground)
                        .child("NC-Code"),
                )
                .child(icon_colored(
                    theme,
                    IconName::Settings,
                    px(14.),
                    theme.foreground_subtle,
                )),
        );
        footer = footer.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .min_w_0()
                        .child(if status_live {
                            pulsing_dot(theme, "conn-dot", status_rgba)
                        } else {
                            div()
                                .w(px(8.))
                                .h(px(8.))
                                .rounded_full()
                                .bg(status_rgba)
                                .into_any_element()
                        })
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme.foreground_subtle)
                                .min_w_0()
                                .truncate()
                                .child(status_label),
                        ),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .id("locale-toggle")
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .px_2()
                        .h(px(26.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .text_color(theme.foreground_subtle)
                        .hover(move |style| style.bg(theme.hover).text_color(theme.foreground))
                        .on_click(cx.listener(|this, _event, _window, cx| {
                            this.cycle_locale();
                            cx.notify();
                        }))
                        .child(div().text_size(px(12.)).child(locale_label)),
                )
                .child(
                    div()
                        .id("theme-toggle")
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .px_2()
                        .h(px(26.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .text_color(theme.foreground_subtle)
                        .hover(move |style| style.bg(theme.hover).text_color(theme.foreground))
                        .on_click(cx.listener(|this, _event, _window, cx| {
                            this.toggle_theme();
                            cx.notify();
                        }))
                        .child(icon(theme, mode_icon, px(14.)))
                        .child(div().text_size(px(12.)).child(mode_label)),
                ),
        );

        div()
            .flex()
            .flex_col()
            .w(px(280.))
            .h_full()
            .flex_none()
            .bg(theme.sidebar)
            .border_r_1()
            .border_color(theme.border)
            .child(header)
            .child(list)
            .child(footer)
            .into_any_element()
    }

    fn render_task_row(
        &mut self,
        theme: Theme,
        task: &super::TaskRow,
        selected: Option<&str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_selected = selected == Some(task.id.as_str());
        let id = task.id.clone();
        let row_id = SharedString::from(format!("task-{}", task.id));
        // taskList.untitled — an untitled task renders the localized label.
        let title_display = if task.title.is_empty() {
            self.t(crate::i18n::Msg::TaskUntitled)
        } else {
            task.title.clone()
        };
        let row = div()
            .id(row_id)
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .pl(px(10.))
            .pr(px(4.))
            .py(px(4.))
            .rounded(px(8.))
            .cursor_pointer()
            .min_w_0();
        let row = if is_selected {
            row.bg(theme.selected)
                .border_1()
                .border_color(theme.border_hover)
        } else {
            row.border_1()
                .border_color(gpui::rgba(0x00000000))
                .hover(move |style| style.bg(theme.hover))
        };
        // taskListItemPresentation.ts: running → spinning loader, error →
        // destructive dot, other statuses → no indicator (16px slot kept).
        let indicator: AnyElement = match task.status.to_ascii_lowercase().as_str() {
            "running" | "prewarming" | "active" | "in_progress" | "processing" | "working" => {
                super::widgets::spinner_icon(IconName::Loader, px(16.), theme.foreground_subtle)
            }
            "error" | "failed" => div()
                .w(px(6.))
                .h(px(6.))
                .rounded_full()
                .bg(theme.destructive)
                .flex_none()
                .into_any_element(),
            _ => div().w(px(16.)).flex_none().into_any_element(),
        };
        row.on_click(cx.listener(move |this, _event, _window, cx| {
            this.select_task(id.clone());
            cx.notify();
        }))
        .child(indicator)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(14.))
                .text_color(if is_selected {
                    theme.foreground
                } else {
                    theme.foreground_subtle
                })
                .child(title_display),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(theme.foreground_subtlest)
                .flex_none()
                .child(relative_timestamp(task.updated_at)),
        )
        .into_any_element()
    }

    /// The error banner: the real failure text plus a Retry button when the
    /// failed call is retryable.
    fn render_error_banner(&mut self, theme: Theme, cx: &mut Context<ZcApp>) -> AnyElement {
        let error = self.error.clone().unwrap_or_default();
        let retryable = self.last_failed.is_some();
        let mut banner = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_2()
            .py_2()
            .rounded(px(6.))
            .bg(theme.destructive)
            .text_color(theme.foreground_inverse)
            .child(icon_colored(
                theme,
                IconName::X,
                px(14.),
                theme.foreground_inverse,
            ))
            .child(div().flex_1().min_w_0().text_size(px(12.)).child(error));
        if retryable {
            banner = banner.child(
                div()
                    .id("retry-error")
                    .px_2()
                    .py_1()
                    .rounded(px(4.))
                    .text_size(px(10.))
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme.destructive).opacity(0.8))
                    .on_click(cx.listener(|this, _event, _window, cx| {
                        this.retry_last_failed();
                        cx.notify();
                    }))
                    .child("Retry"),
            );
        }
        banner = banner.child(
            div()
                .id("dismiss-error")
                .flex()
                .items_center()
                .justify_center()
                .w(px(20.))
                .h(px(20.))
                .rounded(px(4.))
                .cursor_pointer()
                .hover(move |style| style.bg(theme.destructive).opacity(0.8))
                .on_click(cx.listener(|this, _event, _window, cx| {
                    this.dismiss_error();
                    cx.notify();
                }))
                .child(icon_colored(
                    theme,
                    IconName::X,
                    px(12.),
                    theme.foreground_inverse,
                )),
        );
        banner.into_any_element()
    }
}

fn pulsing_dot(_theme: Theme, id: &'static str, color: gpui::Rgba) -> AnyElement {
    gpui::div()
        .w(px(8.))
        .h(px(8.))
        .rounded_full()
        .bg(color)
        .with_animation(
            id,
            Animation::new(std::time::Duration::from_millis(1200)).repeat(),
            |el, delta| el.opacity(0.35 + 0.65 * delta),
        )
        .into_any_element()
}

fn status_rgba(theme: Theme, status: &ConnectionStatus) -> gpui::Rgba {
    match status {
        ConnectionStatus::Connected => theme.success,
        ConnectionStatus::Connecting => theme.warning,
        ConnectionStatus::Disconnected(_) => theme.destructive,
    }
}

/// Relative timestamp for a task row ("1m", "1d", "4d"), matching the React
/// sidebar's day/minute buckets. Zero/absent timestamps render empty.
fn relative_timestamp(updated_at_ms: i64) -> String {
    if updated_at_ms <= 0 {
        return String::new();
    }
    let now_ms = crate::ui::now_ms();
    let minutes = (now_ms - updated_at_ms).max(0) / 60_000;
    if minutes < 1 {
        "now".to_string()
    } else if minutes < 60 {
        format!("{minutes}m")
    } else if minutes < 60 * 24 {
        format!("{}h", minutes / 60)
    } else {
        format!("{}d", minutes / (60 * 24))
    }
}
