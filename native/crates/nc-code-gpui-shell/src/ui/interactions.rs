//! Modal dialog for pending permission/elicitation interactions projected in
//! the task snapshot's runtime section.
//!
//! Resolution goes through the v4 command transport exactly like the React
//! `V4InteractionDialogs.tsx`: `resolveInteraction` envelopes submitted via
//! `zcode-agent.sendConversationCommandV4` (see `ZcApp::resolve_interaction`).
//! Permission clicks answer `{optionId}` (the host maps the option kind:
//! allowOnce/allowAlways/fullAccess → allow, everything else → deny,
//! fail-closed); elicitation clicks answer `{action: accept | decline}`.

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px, rgba,
};
use serde_json::json;

use super::widgets::icon_colored;
use super::{PendingInteraction, ZcApp};
use crate::icons::IconName;
use crate::theme::Theme;

impl ZcApp {
    /// The modal overlay for the first pending interaction, if one exists.
    pub fn render_interaction_dialog(
        &mut self,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let pending = self.pending_interactions.first()?.clone();
        Some(self.render_dialog(theme, &pending, cx))
    }

    fn render_dialog(
        &self,
        theme: Theme,
        pending: &PendingInteraction,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (kind_label, icon) = match pending.kind.as_str() {
            "permission" => ("Permission request", IconName::Zap),
            "elicitation" => ("Elicitation", IconName::Bot),
            _ => ("Interaction", IconName::Zap),
        };

        let mut card = div()
            .flex()
            .flex_col()
            .gap_3()
            .w(px(440.))
            .max_w(px(520.))
            .p_4()
            .rounded(px(12.))
            .border_1()
            .border_color(theme.border_hover)
            .bg(theme.card)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(icon_colored(
                        theme,
                        icon,
                        px(16.),
                        theme.trajectory_reasoning,
                    ))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.trajectory_reasoning)
                            .child(kind_label),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_size(px(10.))
                            .text_color(theme.foreground_subtlest)
                            .child(pending.id.clone()),
                    ),
            )
            .child(div().text_size(px(16.)).text_color(theme.foreground).child(
                if pending.title.is_empty() {
                    kind_label.to_string()
                } else {
                    pending.title.clone()
                },
            ));
        if !pending.reason.is_empty() {
            card = card.child(
                div()
                    .text_size(px(13.))
                    .text_color(theme.foreground_subtle)
                    .child(pending.reason.clone()),
            );
        }
        if !pending.options.is_empty() {
            let mut options = div().flex().flex_col().gap_1();
            for (option_id, name) in &pending.options {
                let answer = json!({ "optionId": option_id });
                let pending_for_click = pending.clone();
                options = options.child(
                    div()
                        .id(SharedString::from(format!(
                            "interaction-option-{option_id}"
                        )))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .px_2()
                        .py_1()
                        .rounded(px(6.))
                        .border_1()
                        .border_color(theme.border)
                        .bg(theme.hover)
                        .cursor_pointer()
                        .hover(move |style| style.bg(theme.selected))
                        .on_click(cx.listener(move |this, _event, _window, cx| {
                            this.resolve_interaction(&pending_for_click, answer.clone());
                            cx.notify();
                        }))
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(12.))
                                .text_color(theme.foreground)
                                .child(name.clone()),
                        )
                        .child(
                            div()
                                .font_family("Consolas")
                                .text_size(px(10.))
                                .text_color(theme.foreground_subtlest)
                                .child(option_id.clone()),
                        ),
                );
            }
            card = card.child(options);
        } else if pending.kind == "elicitation" {
            // userInput interactions without host options: accept/decline,
            // mirroring V4InteractionDialogs' action answers.
            let mut actions = div().flex().flex_row().gap_2();
            for (action, label) in [("accept", "Accept"), ("decline", "Decline")] {
                let answer = json!({ "action": action });
                let pending_for_click = pending.clone();
                actions = actions.child(
                    div()
                        .id(SharedString::from(format!("interaction-action-{action}")))
                        .px_3()
                        .py_1()
                        .rounded(px(6.))
                        .border_1()
                        .border_color(theme.border)
                        .bg(theme.hover)
                        .text_size(px(12.))
                        .text_color(theme.foreground)
                        .cursor_pointer()
                        .hover(move |style| style.bg(theme.selected))
                        .on_click(cx.listener(move |this, _event, _window, cx| {
                            this.resolve_interaction(&pending_for_click, answer.clone());
                            cx.notify();
                        }))
                        .child(label),
                );
            }
            card = card.child(actions);
        }

        div()
            .absolute()
            .inset_0()
            .bg(rgba(0x00000099))
            .flex()
            .items_center()
            .justify_center()
            .child(card)
            .into_any_element()
    }
}
