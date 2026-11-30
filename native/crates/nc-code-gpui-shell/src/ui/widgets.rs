//! Small shared GPUI building blocks: tinted lucide icons, icon buttons and
//! status dots. All colors come from the ported theme tokens.

use gpui::svg;
use gpui::{
    Animation, AnimationExt, AnyElement, App, ClickEvent, InteractiveElement, IntoElement,
    ParentElement, Pixels, Rgba, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::icons::IconName;
use crate::theme::Theme;

/// A lucide icon tinted with the theme's subtle foreground color.
pub fn icon(theme: Theme, name: IconName, size: Pixels) -> AnyElement {
    icon_colored(theme, name, size, theme.foreground_subtle)
}

/// A lucide icon tinted with an explicit color.
pub fn icon_colored(_theme: Theme, name: IconName, size: Pixels, color: Rgba) -> AnyElement {
    svg()
        .path(SharedString::from(format!(
            "icons/{}.svg",
            crate::icons::slug_for(name)
        )))
        .size(size)
        .text_color(color)
        .into_any_element()
}

/// A continuously rotating icon — the running-task indicator the React task
/// list uses (`LoaderIcon ... animate-spin`).
pub fn spinner_icon(name: IconName, size: Pixels, color: Rgba) -> AnyElement {
    svg()
        .path(SharedString::from(format!(
            "icons/{}.svg",
            crate::icons::slug_for(name)
        )))
        .size(size)
        .text_color(color)
        .with_animation(
            SharedString::from(format!("spin-{:?}", name)),
            Animation::new(std::time::Duration::from_millis(1200)).repeat(),
            |svg, delta| {
                svg.with_transformation(gpui::Transformation::rotate(gpui::radians(
                    delta * std::f32::consts::TAU,
                )))
            },
        )
        .into_any_element()
}

/// A 28×28 square icon button with hover feedback.
pub fn icon_button(
    theme: Theme,
    id: &'static str,
    name: IconName,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .w(px(28.))
        .h(px(28.))
        .rounded(px(6.))
        .cursor_pointer()
        .text_color(theme.foreground_subtle)
        .hover(move |style| style.bg(theme.hover).text_color(theme.foreground))
        .on_click(move |event, window, cx| on_click(event, window, cx))
        .child(icon(theme, name, px(16.)))
        .into_any_element()
}

/// Map a task status string to the design-system feedback color.
pub fn status_color(theme: Theme, status: &str) -> Rgba {
    match status.to_ascii_lowercase().as_str() {
        "running" | "active" | "in_progress" | "processing" | "working" => theme.success,
        "queued" | "pending" | "waiting" | "scheduled" => theme.warning,
        "idle" | "paused" => theme.idle_task,
        "error" | "failed" => theme.destructive,
        _ => theme.foreground_subtlest,
    }
}
