//! The onboarding screen: first-run questionnaire rendered when
//! `onboarding-record.shouldOnboard` answers true. Submission goes through
//! `appendRecord` + `syncSettingsFromRecord` on the `onboarding-record`
//! channel; the device id is persisted in the `credential` store.

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};

use super::ZcApp;
use crate::theme::Theme;

/// The occupation list, mirroring the service's closed set
/// (`nc-code-services-config/src/onboarding.rs` `OCCUPATIONS`).
pub const OCCUPATIONS: [&str; 14] = [
    "office",
    "developer",
    "independent",
    "infrastructure",
    "product",
    "design",
    "student",
    "creator",
    "operations",
    "marketing",
    "finance",
    "accounting",
    "legal",
    "other",
];

impl ZcApp {
    pub fn render_onboarding(&mut self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let mut root = div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .w(px(640.))
                    .p_6()
                    .child(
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
                                    .w(px(28.))
                                    .h(px(28.))
                                    .rounded(px(8.))
                                    .bg(theme.brand)
                                    .text_color(theme.foreground_inverse)
                                    .text_size(px(15.))
                                    .child("Z"),
                            )
                            .child(div().text_size(px(18.)).child("Welcome to ZCode")),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(theme.foreground_subtle)
                            .child(
                                "Answer three quick questions to personalize your workspace. \
                                 Answers are stored on this device.",
                            ),
                    ),
            );

        // Occupation grid.
        let mut occupation_section = div().flex().flex_col().gap_2();
        occupation_section = occupation_section.child(
            div()
                .text_size(px(13.))
                .text_color(theme.foreground)
                .child(self.t(crate::i18n::Msg::OnboardingTitle)),
        );
        let mut grid = div().flex().flex_row().flex_wrap().gap_2();
        for occupation in OCCUPATIONS {
            let occupation = occupation.to_string();
            let selected = self.onboarding_occupation.as_deref() == Some(occupation.as_str());
            let label = occupation_label(&occupation)
                .map(|msg| self.t(msg))
                .unwrap_or_else(|| occupation.clone());
            let chip = div()
                .id(SharedString::from(format!("occupation-{occupation}")))
                .px_3()
                .py_1()
                .rounded_full()
                .border_1()
                .cursor_pointer()
                .text_size(px(12.));
            let chip = if selected {
                chip.bg(theme.brand)
                    .border_color(theme.brand)
                    .text_color(theme.foreground_inverse)
            } else {
                chip.bg(theme.card)
                    .border_color(theme.border)
                    .text_color(theme.foreground_subtle)
                    .hover(move |style| style.bg(theme.hover).text_color(theme.foreground))
            };
            let value = occupation.clone();
            grid = grid.child(
                chip.on_click(cx.listener(move |this, _event, _window, cx| {
                    this.set_onboarding_occupation(value.clone());
                    cx.notify();
                }))
                .child(label),
            );
        }
        occupation_section = occupation_section.child(grid);
        root = root.child(occupation_section);

        // Interface mode.
        let mut mode_section = div().flex().flex_col().gap_2();
        mode_section = mode_section.child(
            div()
                .text_size(px(13.))
                .text_color(theme.foreground)
                .child(self.t(crate::i18n::Msg::OnboardingModeTitle)),
        );
        let mut modes = div().flex().flex_row().gap_2();
        for mode in ["coding", "office"] {
            let mode = mode.to_string();
            let selected = self.onboarding_interface_mode == mode;
            let label = if mode == "coding" {
                self.t(crate::i18n::Msg::OnboardingCoding)
            } else {
                self.t(crate::i18n::Msg::OnboardingOfficeMode)
            };
            let chip = div()
                .id(SharedString::from(format!("mode-{mode}")))
                .px_3()
                .py_1()
                .rounded_full()
                .border_1()
                .cursor_pointer()
                .text_size(px(12.));
            let chip = if selected {
                chip.bg(theme.brand)
                    .border_color(theme.brand)
                    .text_color(theme.foreground_inverse)
            } else {
                chip.bg(theme.card)
                    .border_color(theme.border)
                    .text_color(theme.foreground_subtle)
                    .hover(move |style| style.bg(theme.hover).text_color(theme.foreground))
            };
            let value = mode.clone();
            modes = modes.child(
                chip.on_click(cx.listener(move |this, _event, _window, cx| {
                    this.set_onboarding_interface_mode(value.clone());
                    cx.notify();
                }))
                .child(label),
            );
        }
        mode_section = mode_section.child(modes);
        root = root.child(mode_section);

        // Preference toggles.
        let mut preference_section = div().flex().flex_col().gap_2();
        preference_section = preference_section.child(
            div()
                .text_size(px(13.))
                .text_color(theme.foreground)
                .child(self.t(crate::i18n::Msg::OnboardingPreferences)),
        );
        preference_section = preference_section.child(preference_row(
            theme,
            "onboarding-memory",
            &self.t(crate::i18n::Msg::OnboardingMemory),
            "Remember facts across sessions",
            self.onboarding_memory,
            cx.listener(|this, _event, _window, cx| {
                this.set_onboarding_memory(!this.onboarding_memory);
                cx.notify();
            }),
        ));
        preference_section = preference_section.child(preference_row(
            theme,
            "onboarding-proactive",
            &self.t(crate::i18n::Msg::OnboardingProactive),
            "Let ZCode suggest next steps",
            self.onboarding_proactive,
            cx.listener(|this, _event, _window, cx| {
                this.set_onboarding_proactive(!this.onboarding_proactive);
                cx.notify();
            }),
        ));
        root = root.child(preference_section);

        // Done button.
        let ready = self.onboarding_occupation.is_some() && self.device_mid.is_some();
        let mut done = div()
            .id("onboarding-done")
            .flex()
            .items_center()
            .justify_center()
            .w(px(160.))
            .h(px(36.))
            .rounded(px(8.))
            .text_size(px(13.))
            .cursor_pointer();
        done = if ready {
            done.bg(theme.brand)
                .text_color(theme.foreground_inverse)
                .hover(|style| style.opacity(0.9))
        } else {
            done.bg(theme.hover).text_color(theme.foreground_subtlest)
        };
        root = root.child(
            done.on_click(cx.listener(|this, _event, _window, cx| {
                this.complete_onboarding();
                cx.notify();
            }))
            .child(self.t(crate::i18n::Msg::OnboardingStart)),
        );

        root.into_any_element()
    }
}

fn preference_row(
    theme: Theme,
    id: &'static str,
    label: &str,
    detail: &str,
    enabled: bool,
    on_toggle: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .px_2()
        .py_2()
        .rounded(px(8.))
        .border_1()
        .border_color(theme.border)
        .bg(theme.card)
        .cursor_pointer()
        .hover(move |style| style.bg(theme.hover))
        .on_click(on_toggle)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme.foreground)
                        .child(label.to_string()),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(theme.foreground_subtlest)
                        .child(detail.to_string()),
                ),
        )
        .child(
            div()
                .px_2()
                .py_1()
                .rounded_full()
                .text_size(px(10.))
                .bg(if enabled {
                    theme.diff_added_tint
                } else {
                    theme.hover
                })
                .text_color(if enabled {
                    theme.success
                } else {
                    theme.foreground_subtlest
                })
                .child(if enabled { "on" } else { "off" }),
        )
        .into_any_element()
}

/// Map an occupation key to its catalog message (display only; the submitted
/// value stays the service's key).
fn occupation_label(key: &str) -> Option<crate::i18n::Msg> {
    Some(match key {
        "office" => crate::i18n::Msg::OnboardingOffice,
        "developer" => crate::i18n::Msg::OnboardingDeveloper,
        "student" => crate::i18n::Msg::OnboardingStudent,
        "other" => crate::i18n::Msg::OnboardingOther,
        "infrastructure" => crate::i18n::Msg::OnboardingInfrastructure,
        "product" => crate::i18n::Msg::OnboardingProduct,
        "design" => crate::i18n::Msg::OnboardingDesign,
        "creator" => crate::i18n::Msg::OnboardingCreator,
        "operations" => crate::i18n::Msg::OnboardingOperations,
        "marketing" => crate::i18n::Msg::OnboardingMarketing,
        "finance" => crate::i18n::Msg::OnboardingFinance,
        "accounting" => crate::i18n::Msg::OnboardingAccounting,
        "legal" => crate::i18n::Msg::OnboardingLegal,
        "independent" => crate::i18n::Msg::OnboardingIndependent,
        _ => return None,
    })
}

/// Current UTC time in the ISO-8601 shape the onboarding record expects
/// (`2026-11-21T00:00:00.000Z`).
pub(crate) fn iso_now() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0);
    let secs = now / 1000;
    let millis = now % 1000;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_now_formats_the_record_shape() {
        let iso = iso_now();
        // Shape: 2026-11-21T00:00:00.000Z
        assert_eq!(iso.len(), 24, "{iso}");
        assert!(iso.ends_with('Z'), "{iso}");
        assert_eq!(&iso[4..5], "-");
        assert_eq!(&iso[10..11], "T");
        assert_eq!(&iso[23..24], "Z");
    }

    #[test]
    fn occupation_list_matches_the_service_set() {
        assert_eq!(OCCUPATIONS.len(), 14);
        assert!(OCCUPATIONS.contains(&"developer"));
        assert!(OCCUPATIONS.contains(&"other"));
    }
}
