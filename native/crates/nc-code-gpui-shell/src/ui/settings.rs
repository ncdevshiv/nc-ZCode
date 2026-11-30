//! The settings dock: the durable `AppSettings` from the `setting` channel.
//! Booleans are toggled for real through `setting.update`; objects/arrays
//! expand to their pretty JSON. Nothing is invented — rows come from the
//! fetched settings object itself.

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use serde_json::Value;

use super::ZcApp;
use super::widgets::icon_colored;
use crate::icons::IconName;
use crate::theme::Theme;
use crate::theme_engine::MAX_THEME_JSON_CHARS;

const MAX_SETTING_JSON_CHARS: usize = 2_000;

use std::time::Duration;

use gpui::{Animation, AnimationExt};

impl ZcApp {
    pub fn render_settings_pane(
        &mut self,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let loading = self.settings_loading;
        let settings = self.settings.clone();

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
                IconName::Settings,
                px(14.),
                theme.foreground_subtle,
            ))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(theme.foreground_subtle)
                    .child(self.t(crate::i18n::Msg::SettingsTitle)),
            )
            .child(div().flex_1());
        header = header.child(
            div()
                .id("settings-refresh")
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
                    this.request_settings();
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
                .id("settings-close")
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
                    this.toggle_settings();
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
            .id("settings-body")
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .px_3()
            .py_2()
            .flex()
            .flex_col()
            .gap_1();
        body = body.child(self.render_theme_section(theme, window, cx));
        match &settings {
            Some(settings) => {
                let mut keys: Vec<&String> = settings
                    .as_object()
                    .map(|map| map.keys().collect())
                    .unwrap_or_default();
                keys.sort();
                for key in keys {
                    let value = settings.get(key).cloned().unwrap_or(Value::Null);
                    body = body.child(self.render_setting_row(theme, key, &value, cx));
                }
            }
            None => {
                body = body.child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme.foreground_subtlest)
                        .child(if loading {
                            "Loading settings…"
                        } else {
                            "Open the settings pane to read the durable AppSettings."
                        }),
                );
            }
        }

        div()
            .flex()
            .flex_col()
            .h(px(300.))
            .flex_none()
            .border_t_1()
            .border_color(theme.border)
            .bg(theme.sidebar)
            .child(header)
            .child(body)
            .into_any_element()
    }

    fn render_setting_row(
        &mut self,
        theme: Theme,
        key: &str,
        value: &Value,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let row_id = SharedString::from(format!("setting-{key}"));
        match value {
            Value::Bool(flag) => {
                let toggle_key = key.to_string();
                let new_value = !flag;
                div()
                    .id(row_id)
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_1()
                    .py_1()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme.hover))
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.set_boolean_setting(toggle_key.clone(), new_value);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(theme.foreground)
                            .child(key.to_string()),
                    )
                    .child(
                        div()
                            .px_2()
                            .py_1()
                            .rounded_full()
                            .text_size(px(10.))
                            .bg(if *flag {
                                theme.diff_added_tint
                            } else {
                                theme.hover
                            })
                            .text_color(if *flag {
                                theme.success
                            } else {
                                theme.foreground_subtlest
                            })
                            .child(if *flag { "on" } else { "off" }),
                    )
                    .into_any_element()
            }
            Value::Object(_) | Value::Array(_) => {
                let expanded = self.settings_expanded.contains(key);
                let chevron = if expanded {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                };
                let expand_key = key.to_string();
                let mut row = div()
                    .id(row_id)
                    .flex()
                    .flex_col()
                    .rounded(px(6.))
                    .border_1()
                    .border_color(theme.border)
                    .overflow_hidden();
                let header = div()
                    .id(SharedString::from(format!("setting-header-{key}")))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_1()
                    .py_1()
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme.hover))
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        if !this.settings_expanded.remove(&expand_key) {
                            this.settings_expanded.insert(expand_key.clone());
                        }
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(theme.foreground)
                            .child(key.to_string()),
                    )
                    .child(icon_colored(
                        theme,
                        chevron,
                        px(11.),
                        theme.foreground_subtlest,
                    ));
                row = row.child(header);
                if expanded {
                    row = row.child(
                        div()
                            .px_2()
                            .py_1()
                            .border_t_1()
                            .border_color(theme.border)
                            .font_family("Consolas")
                            .text_size(px(11.))
                            .text_color(theme.foreground_subtle)
                            .child(format_setting_value(value)),
                    );
                }
                row.into_any_element()
            }
            other => {
                let _ = row_id;
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_1()
                    .py_1()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(theme.foreground)
                            .child(key.to_string()),
                    )
                    .child(
                        div()
                            .max_w(px(420.))
                            .truncate()
                            .font_family("Consolas")
                            .text_size(px(11.))
                            .text_color(theme.foreground_subtle)
                            .child(format_setting_value(other)),
                    )
                    .into_any_element()
            }
        }
    }

    /// The runtime theme-engine section: catalogue + activate, export JSON,
    /// and a paste-field import. Drives `ZcApp::theme()` for real.
    fn render_theme_section(
        &mut self,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active_id = self.active_theme_id.clone();
        let mut section = div().flex().flex_col().gap_1().pb_1();
        section = section.child(
            div()
                .text_size(px(10.))
                .text_color(theme.foreground_subtlest)
                .child("THEMES"),
        );

        // Catalogue rows: the hand-ported exact-token default first, then the
        // installed definitions (built-in palettes + imported JSON).
        let mut rows: Vec<(String, String, String)> = vec![(
            "zai".to_string(),
            "Zai (token-exact default)".to_string(),
            "builtin".to_string(),
        )];
        for definition in &self.installed_themes {
            rows.push((
                definition.id.clone(),
                definition.name.clone(),
                definition.source.clone(),
            ));
        }
        for (id, name, source) in rows {
            let is_active = id == active_id;
            let id_for_click = id;
            section = section.child(
                div()
                    .id(SharedString::from(format!("theme-{}", id_for_click)))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_1()
                    .py_1()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme.hover))
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.activate_theme(&id_for_click);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(if is_active {
                                theme.foreground
                            } else {
                                theme.foreground_subtle
                            })
                            .child(name),
                    )
                    .child(
                        div()
                            .px_1()
                            .rounded(px(3.))
                            .bg(theme.hover)
                            .text_size(px(9.))
                            .text_color(theme.foreground_subtlest)
                            .child(source),
                    )
                    .child(
                        div()
                            .text_size(px(10.))
                            .text_color(if is_active {
                                theme.success
                            } else {
                                theme.foreground_subtlest
                            })
                            .child(if is_active { "active" } else { "activate" }),
                    ),
            );
        }

        // Export: the active definition as pretty JSON.
        let export_expanded = self.settings_expanded.contains("theme-export");
        let mut export_block = div()
            .flex()
            .flex_col()
            .rounded(px(6.))
            .border_1()
            .border_color(theme.border)
            .overflow_hidden();
        export_block = export_block.child(
            div()
                .id("theme-export")
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .px_1()
                .py_1()
                .cursor_pointer()
                .hover(move |style| style.bg(theme.hover))
                .on_click(cx.listener(|this, _event, _window, cx| {
                    if !this.settings_expanded.remove("theme-export") {
                        this.settings_expanded.insert("theme-export".to_string());
                    }
                    cx.notify();
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(12.))
                        .text_color(theme.foreground_subtle)
                        .child(format!("Export '{}' JSON", active_id)),
                )
                .child(icon_colored(
                    theme,
                    if export_expanded {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    },
                    px(11.),
                    theme.foreground_subtlest,
                )),
        );
        if export_expanded {
            let json_text = self
                .export_theme_json(&active_id)
                .unwrap_or_else(|| "{}".to_string());
            export_block = export_block.child(
                div()
                    .px_2()
                    .py_1()
                    .border_t_1()
                    .border_color(theme.border)
                    .font_family("Consolas")
                    .text_size(px(10.))
                    .text_color(theme.foreground_subtle)
                    .child(cap_theme_json(json_text)),
            );
        }
        section = section.child(export_block);

        // Import: paste a theme definition JSON and press Import.
        let import_focused = self.theme_import_focus.is_focused(window);
        let import_draft = self.theme_import_draft.clone();
        let import_focus = self.theme_import_focus.clone();
        let mut import_line = div().flex().flex_row().items_center().min_h(px(18.));
        if import_draft.is_empty() {
            import_line = import_line.child(
                div()
                    .text_size(px(11.))
                    .text_color(theme.foreground_subtlest)
                    .child("Paste a theme definition JSON, then Import…"),
            );
        } else {
            import_line = import_line.child(
                div()
                    .text_size(px(11.))
                    .font_family("Consolas")
                    .text_color(theme.foreground)
                    .child(import_draft),
            );
        }
        if import_focused {
            import_line = import_line.child(
                div()
                    .w(px(2.))
                    .h(px(14.))
                    .ml(px(1.))
                    .rounded(px(1.))
                    .bg(theme.foreground)
                    .flex_none()
                    .with_animation(
                        "theme-import-caret",
                        Animation::new(Duration::from_millis(900)).repeat(),
                        |el, delta| el.opacity(if delta < 0.5 { 1.0 } else { 0.0 }),
                    ),
            );
        }
        section = section.child(
            div()
                .id("theme-import")
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .px_2()
                .py_1()
                .bg(theme.input)
                .border_1()
                .border_color(if import_focused {
                    theme.border_hover
                } else {
                    theme.border
                })
                .rounded(px(6.))
                .track_focus(&import_focus)
                .on_click(cx.listener(|this, _event, window, _cx| {
                    window.focus(&this.theme_import_focus.clone());
                }))
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _window, cx| {
                    this.theme_import_key(event, cx);
                }))
                .child(div().flex_1().min_w_0().child(import_line))
                .child(
                    div()
                        .id("theme-import-submit")
                        .px_2()
                        .py_1()
                        .rounded(px(4.))
                        .bg(theme.hover)
                        .text_size(px(10.))
                        .text_color(theme.foreground)
                        .cursor_pointer()
                        .hover(move |style| style.bg(theme.selected))
                        .on_click(cx.listener(|this, _event, _window, cx| {
                            this.submit_theme_import();
                            cx.notify();
                        }))
                        .child("Import"),
                ),
        );
        section.into_any_element()
    }

    /// Key handling for the focused theme-import paste field.
    pub fn theme_import_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let modifiers = &event.keystroke.modifiers;
        match key {
            "enter" => self.submit_theme_import(),
            "backspace" => {
                self.theme_import_draft.pop();
            }
            "space" => self.theme_import_draft.push(' '),
            "escape" => {}
            _ if modifiers.control || modifiers.alt => {}
            _ => {
                if key.len() == 1 {
                    let ch = key.chars().next().expect("single-char key");
                    self.theme_import_draft.push(ch);
                }
            }
        }
        cx.notify();
    }

    /// Import the pasted JSON; on success the imported theme activates.
    pub fn submit_theme_import(&mut self) {
        let draft = std::mem::take(&mut self.theme_import_draft);
        if draft.trim().is_empty() {
            return;
        }
        match self.install_theme_json(&draft) {
            Ok(id) => {
                self.activate_theme(&id);
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
    }
}

/// Pretty-print a setting value, capped for the dock.
fn format_setting_value(value: &Value) -> String {
    let text = match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        Value::Null => "null".to_string(),
        other => serde_json::to_string_pretty(other).unwrap_or_else(|_| other.to_string()),
    };
    if text.len() <= MAX_SETTING_JSON_CHARS {
        return text;
    }
    let mut end = MAX_SETTING_JSON_CHARS;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!(
        "{}\n… truncated ({} chars total)",
        &text[..end],
        text.chars().count()
    )
}

/// Cap an exported theme JSON for the dock display.
fn cap_theme_json(text: String) -> String {
    if text.len() <= MAX_THEME_JSON_CHARS {
        return text;
    }
    let mut end = MAX_THEME_JSON_CHARS;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!(
        "{}\n… truncated ({} chars total)",
        &text[..end],
        text.chars().count()
    )
}
