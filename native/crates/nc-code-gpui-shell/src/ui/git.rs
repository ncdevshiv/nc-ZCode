//! The git dock: branch/status summary and staged/unstaged change lists from
//! the `git` channel (`getRepositorySummary` + `getChanges`), rendered with
//! the ported theme tokens and lucide icons.

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};

use super::ZcApp;
use super::widgets::{icon_colored, status_color};
use crate::icons::IconName;
use crate::theme::Theme;

impl ZcApp {
    pub fn render_git_pane(
        &mut self,
        theme: Theme,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let loading = self.git_loading;
        let summary = self.git_summary.clone();
        let staged = self.git_staged.clone();
        let unstaged = self.git_unstaged.clone();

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
                IconName::GitBranch,
                px(14.),
                theme.foreground_subtle,
            ))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(theme.foreground_subtle)
                    .child("Git"),
            );
        if let Some(summary) = &summary {
            if !summary.branch.is_empty() {
                header = header.child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme.foreground)
                        .child(summary.branch.clone()),
                );
            }
            if summary.ahead > 0 || summary.behind > 0 {
                header = header.child(
                    div()
                        .text_size(px(11.))
                        .text_color(theme.foreground_subtlest)
                        .child(format!("↑{} ↓{}", summary.ahead, summary.behind)),
                );
            }
            if let Some(tracking) = &summary.tracking {
                header = header.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(px(10.))
                        .text_color(theme.foreground_subtlest)
                        .child(format!("→ {tracking}")),
                );
            }
            if summary.dirty {
                header = header.child(
                    div()
                        .w(px(7.))
                        .h(px(7.))
                        .rounded_full()
                        .bg(status_color(theme, "running")),
                );
            }
        }
        header = header.child(div().flex_1());
        header = header.child(
            div()
                .id("git-refresh")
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
                    this.request_git();
                    cx.notify();
                }))
                .child(icon_colored(
                    theme,
                    IconName::Refresh,
                    px(13.),
                    theme.foreground_subtle,
                )),
        );
        header = header.child(
            div()
                .id("git-close")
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
                    this.toggle_git();
                    cx.notify();
                }))
                .child(icon_colored(
                    theme,
                    IconName::X,
                    px(13.),
                    theme.foreground_subtle,
                )),
        );

        let mut body = div()
            .id("git-body")
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .px_3()
            .py_2()
            .flex()
            .flex_col()
            .gap_2();
        match &summary {
            Some(summary) if summary.is_repository && summary.git_available => {
                body = body.child(self.render_change_section(
                    theme,
                    &self.t(crate::i18n::Msg::GitStaged),
                    &staged,
                    true,
                    cx,
                ));
                body = body.child(self.render_change_section(
                    theme,
                    &self.t(crate::i18n::Msg::GitUnstaged),
                    &unstaged,
                    false,
                    cx,
                ));
                body = body.child(self.render_commit_bar(theme, window, cx));
            }
            Some(_) => {
                body = body.child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme.foreground_subtlest)
                        .child("This workspace is not inside a git repository."),
                );
            }
            None => {
                body = body.child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme.foreground_subtlest)
                        .child(if loading {
                            "Loading git status…"
                        } else {
                            "Open the git pane to see branch and change status."
                        }),
                );
            }
        }

        div()
            .flex()
            .flex_col()
            .h(px(240.))
            .flex_none()
            .border_t_1()
            .border_color(theme.border)
            .bg(theme.sidebar)
            .child(header)
            .child(body)
            .into_any_element()
    }

    /// One change list with real action buttons: staged rows unstage, unstaged
    /// rows stage or discard (the `GitActionMenu` behavior).
    fn render_change_section(
        &mut self,
        theme: Theme,
        label: &str,
        changes: &[super::GitChange],
        staged_section: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut section = div().flex().flex_col().gap_1();
        section = section.child(
            div()
                .text_size(px(11.))
                .text_color(theme.foreground_subtlest)
                .child(format!("{label} ({})", changes.len())),
        );
        if changes.is_empty() {
            section = section.child(
                div()
                    .text_size(px(11.))
                    .text_color(theme.foreground_subtlest)
                    .child("No changes."),
            );
        }
        for change in changes {
            let path = change.path.clone();
            let mut row = div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .px_1()
                .py_1()
                .rounded(px(4.))
                .hover(move |style| style.bg(theme.hover))
                .child(icon_colored(
                    theme,
                    IconName::FileText,
                    px(11.),
                    theme.foreground_subtlest,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_family("Consolas")
                        .text_size(px(11.))
                        .text_color(theme.foreground)
                        .child(path.clone()),
                );
            if staged_section {
                let paths = vec![path.clone()];
                row = row.child(
                    div()
                        .id(SharedString::from(format!("git-unstage-{path}")))
                        .px_2()
                        .rounded(px(4.))
                        .text_size(px(11.))
                        .text_color(theme.foreground_subtle)
                        .cursor_pointer()
                        .hover(move |style| style.bg(theme.selected))
                        .on_click(cx.listener(move |this, _event, _window, cx| {
                            this.unstage_paths(paths.clone());
                            cx.notify();
                        }))
                        .child("−".to_string()),
                );
            } else {
                let paths_for_stage = vec![path.clone()];
                let paths_for_discard = vec![path.clone()];
                row = row.child(
                    div()
                        .id(SharedString::from(format!("git-stage-{path}")))
                        .px_2()
                        .rounded(px(4.))
                        .text_size(px(11.))
                        .text_color(theme.success)
                        .cursor_pointer()
                        .hover(move |style| style.bg(theme.selected))
                        .on_click(cx.listener(move |this, _event, _window, cx| {
                            this.stage_paths(paths_for_stage.clone());
                            cx.notify();
                        }))
                        .child("+".to_string()),
                );
                row = row.child(
                    div()
                        .id(SharedString::from(format!("git-discard-{path}")))
                        .px_2()
                        .rounded(px(4.))
                        .text_size(px(11.))
                        .text_color(theme.destructive)
                        .cursor_pointer()
                        .hover(move |style| style.bg(theme.selected))
                        .on_click(cx.listener(move |this, _event, _window, cx| {
                            this.discard_paths(paths_for_discard.clone(), false);
                            cx.notify();
                        }))
                        .child("↺".to_string()),
                );
            }
            section = section.child(row);
        }
        section.into_any_element()
    }

    /// Commit message field + Commit/Push buttons over the staged list.
    fn render_commit_bar(
        &mut self,
        theme: Theme,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let draft = self.git_commit_draft.clone();
        let can_commit = !self.git_staged.is_empty() && !draft.trim().is_empty();
        let focus = self.git_commit_focus.clone();
        let focused = self.git_commit_focus.is_focused(window);
        let mut bar = div()
            .flex()
            .flex_col()
            .gap_1()
            .pt_1()
            .border_t_1()
            .border_color(theme.border);
        bar = bar.child(
            div()
                .id("git-commit-input")
                .flex()
                .flex_row()
                .items_center()
                .min_h(px(22.))
                .px_2()
                .py_1()
                .bg(theme.input)
                .border_1()
                .border_color(if focused {
                    theme.border_hover
                } else {
                    theme.border
                })
                .rounded(px(6.))
                .track_focus(&focus)
                .on_click(cx.listener(|this, _event, window, _cx| {
                    window.focus(&this.git_commit_focus.clone());
                }))
                .on_key_down(
                    cx.listener(|this, event: &gpui::KeyDownEvent, _window, cx| {
                        this.git_commit_key(event, cx);
                    }),
                )
                .child(if draft.is_empty() {
                    div()
                        .text_size(px(11.))
                        .text_color(theme.foreground_subtlest)
                        .child("Commit message…")
                        .into_any_element()
                } else {
                    div()
                        .text_size(px(11.))
                        .font_family("Consolas")
                        .text_color(theme.foreground)
                        .child(draft)
                        .into_any_element()
                }),
        );
        let mut buttons = div().flex().flex_row().gap_2();
        let mut commit_button = div()
            .id("git-commit")
            .px_3()
            .py_1()
            .rounded(px(6.))
            .text_size(px(11.))
            .cursor_pointer()
            .child("Commit");
        commit_button = if can_commit {
            commit_button
                .bg(theme.brand)
                .text_color(theme.foreground_inverse)
                .hover(|style| style.opacity(0.85))
        } else {
            commit_button
                .bg(theme.hover)
                .text_color(theme.foreground_subtlest)
        };
        buttons = buttons.child(commit_button.on_click(cx.listener(
            |this, _event, _window, cx| {
                this.submit_git_commit();
                cx.notify();
            },
        )));
        buttons = buttons.child(
            div()
                .id("git-push")
                .px_3()
                .py_1()
                .rounded(px(6.))
                .bg(theme.hover)
                .text_size(px(11.))
                .text_color(theme.foreground)
                .cursor_pointer()
                .hover(move |style| style.bg(theme.selected))
                .on_click(cx.listener(|this, _event, _window, cx| {
                    this.push_branch();
                    cx.notify();
                }))
                .child("Push"),
        );
        bar = bar.child(buttons);
        bar.into_any_element()
    }
}
