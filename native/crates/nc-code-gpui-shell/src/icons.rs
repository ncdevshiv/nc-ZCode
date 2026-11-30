//! Lucide icon path data (ISC license, https://lucide.dev) — the same icon set
//! the React front end renders through `lucide-react`. Each constant is a full
//! standalone `<svg>` document so GPUI's `svg()` element can tint it with the
//! current text color (`stroke="currentColor"`).

/// Wrap lucide path markup into a standalone SVG document with the default
/// 24×24 viewBox and `currentColor` stroke, exactly like `lucide-react`.
macro_rules! lucide {
    ($paths:expr) => {
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"#,
            $paths,
            "</svg>"
        )
    };
}

pub const PLUS: &str = lucide!(r#"<path d="M5 12h14"/><path d="M12 5v14"/>"#);
pub const MINUS: &str = lucide!(r#"<path d="M5 12h14"/>"#);
pub const MAXIMIZE: &str = lucide!(
    r#"<path d="M8 3H5a2 2 0 0 0-2 2v3"/><path d="M21 8V5a2 2 0 0 0-2-2h-3"/><path d="M3 16v3a2 2 0 0 0 2 2h3"/><path d="M16 21h3a2 2 0 0 0 2-2v-3"/>"#
);
pub const REFRESH: &str = lucide!(
    r#"<path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M3 21v-5h5"/>"#
);
pub const SEARCH: &str = lucide!(r#"<circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/>"#);
pub const SETTINGS: &str = lucide!(
    r#"<path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/>"#
);
pub const SUN: &str = lucide!(
    r#"<circle cx="12" cy="12" r="4"/><path d="M12 2v2"/><path d="M12 20v2"/><path d="m4.93 4.93 1.41 1.41"/><path d="m17.66 17.66 1.41 1.41"/><path d="M2 12h2"/><path d="M20 12h2"/><path d="m6.34 17.66-1.41 1.41"/><path d="m19.07 4.93-1.41 1.41"/>"#
);
pub const MOON: &str = lucide!(r#"<path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"/>"#);
pub const X: &str = lucide!(r#"<path d="M18 6 6 18"/><path d="m6 6 12 12"/>"#);
pub const ARROW_UP: &str = lucide!(r#"<path d="m5 12 7-7 7 7"/><path d="M12 19V5"/>"#);
pub const PENCIL: &str =
    lucide!(r#"<path d="M17 3a2.85 2.83 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5Z"/><path d="m15 5 4 4"/>"#);
pub const TRASH: &str = lucide!(
    r#"<path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/><line x1="10" x2="10" y1="11" y2="17"/><line x1="14" x2="14" y1="11" y2="17"/>"#
);
pub const PIN: &str = lucide!(
    r#"<line x1="12" x2="12" y1="17" y2="22"/><path d="M5 17h14v-1.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V6h1a2 2 0 0 0 0-4H8a2 2 0 0 0 0 4h1v4.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24Z"/>"#
);
pub const ARCHIVE: &str = lucide!(
    r#"<rect width="20" height="5" x="2" y="3" rx="1"/><path d="M4 8v11a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8"/><path d="M10 12h4"/>"#
);
pub const CHEVRON_RIGHT: &str = lucide!(r#"<path d="m9 18 6-6-6-6"/>"#);
pub const CHEVRON_DOWN: &str = lucide!(r#"<path d="m6 9 6 6 6-6"/>"#);
pub const COPY: &str = lucide!(
    r#"<rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>"#
);
pub const CHECK: &str = lucide!(r#"<path d="M20 6 9 17l-5-5"/>"#);
pub const TERMINAL: &str =
    lucide!(r#"<polyline points="4 17 10 11 4 5"/><line x1="12" x2="20" y1="19" y2="19"/>"#);
pub const GIT_BRANCH: &str = lucide!(
    r#"<line x1="6" x2="6" y1="3" y2="15"/><circle cx="18" cy="6" r="3"/><circle cx="6" cy="18" r="3"/><path d="M18 9a9 9 0 0 1-9 9"/>"#
);
pub const BOT: &str = lucide!(
    r#"<path d="M12 8V4H8"/><rect width="16" height="12" x="4" y="8" rx="2"/><path d="M2 14h2"/><path d="M20 14h2"/><path d="M15 13v2"/><path d="M9 13v2"/>"#
);
pub const USER: &str = lucide!(
    r#"<path d="M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2"/><circle cx="12" cy="7" r="4"/>"#
);
pub const LOADER: &str = lucide!(r#"<path d="M21 12a9 9 0 1 1-6.219-8.56"/>"#);
pub const CLOCK: &str =
    lucide!(r#"<circle cx="12" cy="12" r="10"/><polyline points="12 6 12 12 16 14"/>"#);
pub const ZAP: &str = lucide!(
    r#"<path d="M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z"/>"#
);
pub const ELLIPSIS: &str = lucide!(
    r#"<circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/><circle cx="5" cy="12" r="1"/>"#
);
pub const FILE_TEXT: &str = lucide!(
    r#"<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/><path d="M10 9H8"/><path d="M16 13H8"/><path d="M16 17H8"/>"#
);
pub const FOLDER: &str = lucide!(
    r#"<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/>"#
);
pub const MESSAGE_SQUARE: &str =
    lucide!(r#"<path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/>"#);
pub const PANEL_LEFT: &str =
    lucide!(r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18"/>"#);

/// The icon names used by the shell, mapped to their path data. Mirrors the
/// lucide imports in `packages/ui` (subset for the current port milestone).
/// Variants ahead of the current components are kept as the port inventory
/// (see docs/gpui-port-parity.md) and light up as components are ported.
#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IconName {
    Plus,
    Minus,
    Maximize,
    Refresh,
    Search,
    Settings,
    Sun,
    Moon,
    X,
    ArrowUp,
    Pencil,
    Trash,
    Pin,
    Archive,
    ChevronRight,
    ChevronDown,
    Copy,
    Check,
    Terminal,
    GitBranch,
    Bot,
    User,
    Loader,
    Clock,
    Zap,
    Ellipsis,
    FileText,
    Folder,
    MessageSquare,
    PanelLeft,
}

/// The icon's asset slug (`icons/<slug>.svg`) — gpui resolves `svg().path()`
/// through the `AssetSource`, so the shell embeds every icon under this key.
pub fn slug_for(name: IconName) -> &'static str {
    match name {
        IconName::Plus => "plus",
        IconName::Minus => "minus",
        IconName::Maximize => "maximize",
        IconName::Refresh => "refresh",
        IconName::Search => "search",
        IconName::Settings => "settings",
        IconName::Sun => "sun",
        IconName::Moon => "moon",
        IconName::X => "x",
        IconName::ArrowUp => "arrow-up",
        IconName::Pencil => "pencil",
        IconName::Trash => "trash",
        IconName::Pin => "pin",
        IconName::Archive => "archive",
        IconName::ChevronRight => "chevron-right",
        IconName::ChevronDown => "chevron-down",
        IconName::Copy => "copy",
        IconName::Check => "check",
        IconName::Terminal => "terminal",
        IconName::GitBranch => "git-branch",
        IconName::Bot => "bot",
        IconName::User => "user",
        IconName::Loader => "loader",
        IconName::Clock => "clock",
        IconName::Zap => "zap",
        IconName::Ellipsis => "ellipsis",
        IconName::FileText => "file-text",
        IconName::Folder => "folder",
        IconName::MessageSquare => "message-square",
        IconName::PanelLeft => "panel-left",
    }
}

/// The shell's asset source: serves every lucide icon as a virtual
/// `icons/<slug>.svg` file so gpui's `svg()` elements can resolve them.
pub struct IconAssets;

impl gpui::AssetSource for IconAssets {
    fn load(&self, path: &str) -> gpui::Result<Option<std::borrow::Cow<'static, [u8]>>> {
        let Some(slug) = path
            .strip_prefix("icons/")
            .and_then(|rest| rest.strip_suffix(".svg"))
        else {
            return Ok(None);
        };
        let name = match slug {
            "plus" => IconName::Plus,
            "minus" => IconName::Minus,
            "maximize" => IconName::Maximize,
            "refresh" => IconName::Refresh,
            "search" => IconName::Search,
            "settings" => IconName::Settings,
            "sun" => IconName::Sun,
            "moon" => IconName::Moon,
            "x" => IconName::X,
            "arrow-up" => IconName::ArrowUp,
            "pencil" => IconName::Pencil,
            "trash" => IconName::Trash,
            "pin" => IconName::Pin,
            "archive" => IconName::Archive,
            "chevron-right" => IconName::ChevronRight,
            "chevron-down" => IconName::ChevronDown,
            "copy" => IconName::Copy,
            "check" => IconName::Check,
            "terminal" => IconName::Terminal,
            "git-branch" => IconName::GitBranch,
            "bot" => IconName::Bot,
            "user" => IconName::User,
            "loader" => IconName::Loader,
            "clock" => IconName::Clock,
            "zap" => IconName::Zap,
            "ellipsis" => IconName::Ellipsis,
            "file-text" => IconName::FileText,
            "folder" => IconName::Folder,
            "message-square" => IconName::MessageSquare,
            "panel-left" => IconName::PanelLeft,
            _ => return Ok(None),
        };
        Ok(Some(std::borrow::Cow::Borrowed(path_for(name).as_bytes())))
    }

    fn list(&self, _path: &str) -> gpui::Result<Vec<gpui::SharedString>> {
        Ok(Vec::new())
    }
}

pub fn path_for(name: IconName) -> &'static str {
    match name {
        IconName::Plus => PLUS,
        IconName::Minus => MINUS,
        IconName::Maximize => MAXIMIZE,
        IconName::Refresh => REFRESH,
        IconName::Search => SEARCH,
        IconName::Settings => SETTINGS,
        IconName::Sun => SUN,
        IconName::Moon => MOON,
        IconName::X => X,
        IconName::ArrowUp => ARROW_UP,
        IconName::Pencil => PENCIL,
        IconName::Trash => TRASH,
        IconName::Pin => PIN,
        IconName::Archive => ARCHIVE,
        IconName::ChevronRight => CHEVRON_RIGHT,
        IconName::ChevronDown => CHEVRON_DOWN,
        IconName::Copy => COPY,
        IconName::Check => CHECK,
        IconName::Terminal => TERMINAL,
        IconName::GitBranch => GIT_BRANCH,
        IconName::Bot => BOT,
        IconName::User => USER,
        IconName::Loader => LOADER,
        IconName::Clock => CLOCK,
        IconName::Zap => ZAP,
        IconName::Ellipsis => ELLIPSIS,
        IconName::FileText => FILE_TEXT,
        IconName::Folder => FOLDER,
        IconName::MessageSquare => MESSAGE_SQUARE,
        IconName::PanelLeft => PANEL_LEFT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_a_complete_standalone_svg() {
        const ALL: &[(&str, &str)] = &[
            ("PLUS", PLUS),
            ("MINUS", MINUS),
            ("MAXIMIZE", MAXIMIZE),
            ("REFRESH", REFRESH),
            ("SEARCH", SEARCH),
            ("SETTINGS", SETTINGS),
            ("SUN", SUN),
            ("MOON", MOON),
            ("X", X),
            ("ARROW_UP", ARROW_UP),
            ("PENCIL", PENCIL),
            ("TRASH", TRASH),
            ("PIN", PIN),
            ("ARCHIVE", ARCHIVE),
            ("CHEVRON_RIGHT", CHEVRON_RIGHT),
            ("CHEVRON_DOWN", CHEVRON_DOWN),
            ("COPY", COPY),
            ("CHECK", CHECK),
            ("TERMINAL", TERMINAL),
            ("GIT_BRANCH", GIT_BRANCH),
            ("BOT", BOT),
            ("USER", USER),
            ("LOADER", LOADER),
            ("CLOCK", CLOCK),
            ("ZAP", ZAP),
            ("ELLIPSIS", ELLIPSIS),
            ("FILE_TEXT", FILE_TEXT),
            ("FOLDER", FOLDER),
            ("MESSAGE_SQUARE", MESSAGE_SQUARE),
            ("PANEL_LEFT", PANEL_LEFT),
        ];
        for (name, svg) in ALL {
            assert!(
                svg.starts_with(r#"<svg xmlns="http://www.w3.org/2000/svg""#),
                "{name}"
            );
            assert!(svg.ends_with("</svg>"), "{name}");
            assert!(svg.contains("viewBox=\"0 0 24 24\""), "{name}");
            assert!(svg.contains("stroke=\"currentColor\""), "{name}");
        }
    }
}
