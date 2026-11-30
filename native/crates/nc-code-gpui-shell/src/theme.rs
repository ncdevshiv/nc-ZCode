//! Zai Light / Zai Dark theme tokens, ported from
//! `packages/ui/src/theme/builtInThemeTokens.ts` — the active light/dark
//! experiences per `DESIGN.md`.
//!
//! `color-mix(in oklab, X p%, transparent)` values are represented as `X` with
//! alpha `p/100`; `var(--color-neutral-800)`-style references are resolved to
//! the Tailwind neutral palette values used by `styles.css`.

use gpui::Rgba;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeMode {
    Light,
    Dark,
}

/// The subset of `--color-*` tokens the GPUI shell consumes. Values mirror
/// `zaiLightTokenOverrides` / `zaiDarkTokenOverrides` (falling back to
/// `defaultLightTokens` / `defaultDarkTokens` where Zai does not override).
#[derive(Clone, Copy)]
pub struct Theme {
    pub background: Rgba,
    pub sidebar: Rgba,
    pub panel: Rgba,
    pub card: Rgba,
    pub border: Rgba,
    pub border_hover: Rgba,
    pub hover: Rgba,
    pub selected: Rgba,
    pub input: Rgba,
    pub foreground: Rgba,
    pub foreground_subtle: Rgba,
    pub foreground_subtlest: Rgba,
    pub foreground_inverse: Rgba,
    pub brand: Rgba,
    pub accent: Rgba,
    pub success: Rgba,
    pub warning: Rgba,
    pub destructive: Rgba,
    pub destructive_foreground: Rgba,
    pub idle_task: Rgba,
    /// Diff viewer tokens (`--color-diff-added` / `--color-diff-removed` and
    /// their foregrounds), plus the same hues at 15% alpha for row tints.
    pub diff_added: Rgba,
    pub diff_added_foreground: Rgba,
    pub diff_removed: Rgba,
    pub diff_removed_foreground: Rgba,
    pub diff_added_tint: Rgba,
    pub diff_removed_tint: Rgba,
    /// Trajectory role colors — ported tokens for the trajectory pane milestone.
    #[allow(dead_code)]
    pub trajectory_user: Rgba,
    #[allow(dead_code)]
    pub trajectory_assistant: Rgba,
    #[allow(dead_code)]
    pub trajectory_reasoning: Rgba,
    #[allow(dead_code)]
    pub trajectory_tool: Rgba,
}

impl Theme {
    pub fn for_mode(mode: ThemeMode) -> Theme {
        match mode {
            ThemeMode::Light => Theme {
                background: rgba(0xf8f8f8ff),
                sidebar: rgba(0xf0f0f0ff),
                panel: rgba(0xffffffff),
                card: rgba(0xffffffff),
                border: rgba(0x0d0d0d1a),       // rgba(13,13,13,0.1)
                border_hover: rgba(0x0d0d0d26), // rgba(13,13,13,0.15)
                hover: rgba(0x0d0d0d0d),        // rgba(13,13,13,0.05)
                selected: rgba(0x0d0d0d0d),
                input: rgba(0xffffffff),
                // var(--color-neutral-800) = #262626, 60% / 40% alpha mixes.
                foreground: rgba(0x262626ff),
                foreground_subtle: rgba(0x26262699),
                foreground_subtlest: rgba(0x26262666),
                foreground_inverse: rgba(0xffffffff),
                brand: rgba(0x000000ff),
                accent: rgba(0xebf4ffff),
                success: rgba(0x1e8a3eff),
                warning: rgba(0xe07b00ff),
                destructive: rgba(0xe03131ff),
                destructive_foreground: rgba(0xffffffff),
                idle_task: rgba(0x9e77edff),
                diff_added: rgba(0x1e8a3eff),
                diff_added_foreground: rgba(0xffffffff),
                diff_removed: rgba(0xe03131ff),
                diff_removed_foreground: rgba(0xffffffff),
                diff_added_tint: rgba(0x1e8a3e26),
                diff_removed_tint: rgba(0xe0313126),
                trajectory_user: rgba(0x2563ebff),
                trajectory_assistant: rgba(0x0f766eff),
                trajectory_reasoning: rgba(0x7c3aedff),
                trajectory_tool: rgba(0xd97706ff),
            },
            ThemeMode::Dark => Theme {
                background: rgba(0x161616ff),
                sidebar: rgba(0x161616ff),
                panel: rgba(0x202020ff),
                card: rgba(0x2b2b2bff),
                border: rgba(0xffffff1a),       // rgba(255,255,255,0.1)
                border_hover: rgba(0xffffff26), // rgba(255,255,255,0.15)
                hover: rgba(0xffffff0d),        // rgba(255,255,255,0.05)
                selected: rgba(0xffffff1a),
                input: rgba(0x2b2b2bff),
                // var(--color-neutral-300) = #d4d4d4, 60% / 30% alpha mixes.
                foreground: rgba(0xd4d4d4ff),
                foreground_subtle: rgba(0xd4d4d499),
                foreground_subtlest: rgba(0xd4d4d44d),
                foreground_inverse: rgba(0x000000ff),
                brand: rgba(0xffffffff),
                accent: rgba(0x001d3dff),
                success: rgba(0x46bf72ff),
                warning: rgba(0xff8a30ff),
                destructive: rgba(0xff5c5cff),
                destructive_foreground: rgba(0xffffffff),
                idle_task: rgba(0x7b5ce5ff),
                diff_added: rgba(0x46bf72ff),
                diff_added_foreground: rgba(0x000000ff),
                diff_removed: rgba(0xff5c5cff),
                diff_removed_foreground: rgba(0xffffffff),
                diff_added_tint: rgba(0x46bf7226),
                diff_removed_tint: rgba(0xff5c5c26),
                trajectory_user: rgba(0x60a5faff),
                trajectory_assistant: rgba(0x2dd4bfff),
                trajectory_reasoning: rgba(0xa78bfaff),
                trajectory_tool: rgba(0xf59e0bff),
            },
        }
    }
}

use gpui::rgba;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zai_palettes_match_the_ts_token_port() {
        let light = Theme::for_mode(ThemeMode::Light);
        let dark = Theme::for_mode(ThemeMode::Dark);
        // --color-background: #f8f8f8 (Zai light) / #161616 (Zai dark).
        assert_eq!(light.background, rgba(0xf8f8f8ff));
        assert_eq!(dark.background, rgba(0x161616ff));
        // --color-sidebar: #f0f0f0 / #161616.
        assert_eq!(light.sidebar, rgba(0xf0f0f0ff));
        assert_eq!(dark.sidebar, rgba(0x161616ff));
        // --color-foreground: neutral-800 #262626 / neutral-300 #d4d4d4.
        assert_eq!(light.foreground, rgba(0x262626ff));
        assert_eq!(dark.foreground, rgba(0xd4d4d4ff));
        // --color-brand: #000000 (light) / #ffffff (dark).
        assert_eq!(light.brand, rgba(0x000000ff));
        assert_eq!(dark.brand, rgba(0xffffffff));
        // --color-border: rgba(13,13,13,.1) / rgba(255,255,255,.1).
        assert_eq!(light.border, rgba(0x0d0d0d1a));
        assert_eq!(dark.border, rgba(0xffffff1a));
        // --color-diff-added/removed: #1e8a3e/#e03131 (light), #46bf72/#ff5c5c (dark).
        assert_eq!(light.diff_added, rgba(0x1e8a3eff));
        assert_eq!(light.diff_removed, rgba(0xe03131ff));
        assert_eq!(dark.diff_added, rgba(0x46bf72ff));
        assert_eq!(dark.diff_removed, rgba(0xff5c5cff));
        assert_ne!(light.background, dark.background);
    }
}
