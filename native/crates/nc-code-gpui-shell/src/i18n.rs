//! i18n — Rust port of `packages/ui/src/i18n/IntlProvider.tsx` and the shared
//! `Locale` protocol types (`packages/shared/src/protocol.ts:75-110`).
//!
//! Same model as the React app: a `LocalePreference` ("system" | locale) is
//! resolved against the host system language, `format_message` looks the id up
//! in the locale catalog (falling back to `DEFAULT_LOCALE`, then the id itself)
//! and substitutes `{key}` placeholders. The catalog carries the canonical
//! message ids/values extracted verbatim from `en-US.ts` / `zh-CN.ts` for the
//! strings the GPUI shell renders; messages without a catalog id fall back to
//! the caller's English text exactly like react-intl falls back to the id.

use crate::theme::ThemeMode;

/// Supported locales (`Locale` in `packages/shared/src/protocol.ts:75`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Locale {
    ZhCn,
    EnUs,
}

/// UI language preference (`LocalePreference`, protocol.ts:78).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalePreference {
    System,
    Fixed(Locale),
}

/// Default locale (protocol.ts:110).
pub const DEFAULT_LOCALE: Locale = Locale::ZhCn;

impl Locale {
    pub fn code(self) -> &'static str {
        match self {
            Locale::ZhCn => "zh-CN",
            Locale::EnUs => "en-US",
        }
    }

    pub fn from_code(code: &str) -> Option<Locale> {
        match code.trim() {
            "zh-CN" => Some(Locale::ZhCn),
            "en-US" => Some(Locale::EnUs),
            _ => None,
        }
    }

    /// Locale whose dark/light pairing matches the theme mode — used for the
    /// theme toggle label.
    pub fn theme_mode_label(self, mode: ThemeMode) -> &'static str {
        match (self, mode) {
            (Locale::ZhCn, ThemeMode::Light) => "浅色",
            (Locale::ZhCn, ThemeMode::Dark) => "深色",
            (_, ThemeMode::Light) => "Light",
            (_, ThemeMode::Dark) => "Dark",
        }
    }
}

impl LocalePreference {
    /// Parse a stored preference (`system` | locale code); invalid → None.
    pub fn parse(value: &str) -> Option<LocalePreference> {
        match value.trim() {
            "system" => Some(LocalePreference::System),
            code => Locale::from_code(code).map(LocalePreference::Fixed),
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            LocalePreference::System => "system",
            LocalePreference::Fixed(locale) => locale.code(),
        }
    }
}

/// Resolve the active locale (`localePreference === "system" ? systemLocale :
/// localePreference`, IntlProvider.tsx:266-268).
pub fn resolve_locale(preference: LocalePreference, system_locale: Locale) -> Locale {
    match preference {
        LocalePreference::System => system_locale,
        LocalePreference::Fixed(locale) => locale,
    }
}

/// TS rule (`resolveNavigatorSystemLocale`, IntlProvider.tsx:161-168):
/// language starting with "zh" → zh-CN, otherwise en-US.
pub fn locale_from_language(language: &str) -> Locale {
    let trimmed = language.trim();
    if trimmed.is_empty() {
        return DEFAULT_LOCALE;
    }
    if trimmed.to_lowercase().starts_with("zh") {
        Locale::ZhCn
    } else {
        Locale::EnUs
    }
}

/// Host system UI language (the desktop analog of `navigator.language`).
#[cfg(windows)]
pub fn system_locale() -> Locale {
    use windows::Win32::Globalization::GetUserDefaultLocaleName;
    let mut buffer = [0u16; 85]; // LOCALE_NAME_MAX_LENGTH
    // SAFETY: buffer is a valid writable slice of the documented max length.
    let len = unsafe { GetUserDefaultLocaleName(&mut buffer) };
    if len <= 0 {
        return DEFAULT_LOCALE;
    }
    let name = String::from_utf16_lossy(&buffer[..(len as usize - 1).min(buffer.len())]);
    locale_from_language(&name)
}

#[cfg(not(windows))]
pub fn system_locale() -> Locale {
    std::env::var("LANG")
        .map(|lang| locale_from_language(&lang))
        .unwrap_or(DEFAULT_LOCALE)
}

// ---------------------------------------------------------------------------
// message catalog — ids + values extracted verbatim from the React catalogs
// ---------------------------------------------------------------------------

/// Shell message ids. The `id()` strings are the canonical react-intl ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Msg {
    SidebarTasks,
    NewTask,
    NoTasks,
    Connecting,
    NotConnected,
    Reconnect,
    ThemeLight,
    ThemeDark,
    TerminalTitle,
    SettingsTitle,
    GitStaged,
    GitUnstaged,
    GitRefresh,
    OnboardingStepRole,
    OnboardingStepPreferences,
    OnboardingStepMode,
    OnboardingModeTitle,
    OnboardingModeDescription,
    OnboardingCoding,
    OnboardingCodingDescription,
    OnboardingOfficeMode,
    OnboardingOfficeModeDescription,
    OnboardingHeroTitle,
    OnboardingHeroDescription,
    OnboardingTitle,
    OnboardingDescription,
    OnboardingOffice,
    OnboardingDeveloper,
    OnboardingStudent,
    OnboardingOther,
    OnboardingInfrastructure,
    OnboardingProduct,
    OnboardingDesign,
    OnboardingCreator,
    OnboardingOperations,
    OnboardingMarketing,
    OnboardingFinance,
    OnboardingIndependent,
    OnboardingAccounting,
    OnboardingLegal,
    OnboardingProactive,
    OnboardingPreferences,
    OnboardingPreferencesDescription,
    OnboardingMemory,
    OnboardingSuggestions,
    OnboardingSkip,
    OnboardingStart,
    OnboardingContinue,
    OnboardingSaving,
    OnboardingBack,
    OnboardingError,
    /// Shell-side demonstration of placeholder substitution (same id the
    /// sidebar uses for drag handles).
    ReorderSection,
    GreetingMorningEarly,
    GreetingMorning,
    GreetingNoon,
    GreetingAfternoon,
    GreetingEvening,
    GreetingLateNight,
    PlaceholderNewTask,
    PlaceholderFollowUpAsk,
    TaskUntitled,
}

impl Msg {
    pub fn id(self) -> &'static str {
        match self {
            Msg::SidebarTasks => "workspaceSidebar.workspaces",
            Msg::NewTask => "workspaceSidebar.newConversation",
            Msg::NoTasks => "workspaceSidebar.noConversations",
            Msg::Connecting => "workspaceSidebar.connecting",
            Msg::NotConnected => "workspaceSidebar.notConnected",
            Msg::Reconnect => "workspaceSidebar.reconnect",
            Msg::ThemeLight => "settings.themeMode.light",
            Msg::ThemeDark => "settings.themeMode.dark",
            Msg::TerminalTitle => "terminal.title",
            Msg::SettingsTitle => "settings.title",
            Msg::GitStaged => "git.section.staged",
            Msg::GitUnstaged => "git.section.unstaged",
            Msg::GitRefresh => "git.action.refresh",
            Msg::OnboardingStepRole => "occupationOnboarding.stepRole",
            Msg::OnboardingStepPreferences => "occupationOnboarding.stepPreferences",
            Msg::OnboardingStepMode => "occupationOnboarding.stepMode",
            Msg::OnboardingModeTitle => "occupationOnboarding.modeTitle",
            Msg::OnboardingModeDescription => "occupationOnboarding.modeDescription",
            Msg::OnboardingCoding => "occupationOnboarding.coding",
            Msg::OnboardingCodingDescription => "occupationOnboarding.codingDescription",
            Msg::OnboardingOfficeMode => "occupationOnboarding.officeMode",
            Msg::OnboardingOfficeModeDescription => "occupationOnboarding.officeModeDescription",
            Msg::OnboardingHeroTitle => "occupationOnboarding.heroTitle",
            Msg::OnboardingHeroDescription => "occupationOnboarding.heroDescription",
            Msg::OnboardingTitle => "occupationOnboarding.title",
            Msg::OnboardingDescription => "occupationOnboarding.description",
            Msg::OnboardingOffice => "occupationOnboarding.office",
            Msg::OnboardingDeveloper => "occupationOnboarding.developer",
            Msg::OnboardingStudent => "occupationOnboarding.student",
            Msg::OnboardingOther => "occupationOnboarding.other",
            Msg::OnboardingInfrastructure => "occupationOnboarding.infrastructure",
            Msg::OnboardingProduct => "occupationOnboarding.product",
            Msg::OnboardingDesign => "occupationOnboarding.design",
            Msg::OnboardingCreator => "occupationOnboarding.creator",
            Msg::OnboardingOperations => "occupationOnboarding.operations",
            Msg::OnboardingMarketing => "occupationOnboarding.marketing",
            Msg::OnboardingFinance => "occupationOnboarding.finance",
            Msg::OnboardingIndependent => "occupationOnboarding.independent",
            Msg::OnboardingAccounting => "occupationOnboarding.accounting",
            Msg::OnboardingLegal => "occupationOnboarding.legal",
            Msg::OnboardingProactive => "chat.officeSuggestions.setting",
            Msg::OnboardingPreferences => "occupationOnboarding.preferences",
            Msg::OnboardingPreferencesDescription => "occupationOnboarding.preferencesDescription",
            Msg::OnboardingMemory => "occupationOnboarding.memory",
            Msg::OnboardingSuggestions => "occupationOnboarding.suggestionsHeading",
            Msg::OnboardingSkip => "occupationOnboarding.skip",
            Msg::OnboardingStart => "occupationOnboarding.start",
            Msg::OnboardingContinue => "occupationOnboarding.continue",
            Msg::OnboardingSaving => "occupationOnboarding.saving",
            Msg::OnboardingBack => "occupationOnboarding.back",
            Msg::OnboardingError => "occupationOnboarding.error",
            Msg::ReorderSection => "workspaceSidebar.reorderSection",
            Msg::GreetingMorningEarly => "chat.empty.greeting.morningEarly",
            Msg::GreetingMorning => "chat.empty.greeting.morning",
            Msg::GreetingNoon => "chat.empty.greeting.noon",
            Msg::GreetingAfternoon => "chat.empty.greeting.afternoon",
            Msg::GreetingEvening => "chat.empty.greeting.evening",
            Msg::GreetingLateNight => "chat.empty.greeting.lateNight",
            Msg::PlaceholderNewTask => "chat.placeholder.newTask",
            Msg::PlaceholderFollowUpAsk => "chat.placeholder.followUpAsk",
            Msg::TaskUntitled => "taskList.untitled",
        }
    }
}

/// English values — verbatim from `packages/ui/src/i18n/locales/en-US.ts`.
const EN: &[(Msg, &str)] = &[
    (Msg::SidebarTasks, "Tasks"),
    (Msg::NewTask, "New task"),
    (Msg::NoTasks, "No tasks yet"),
    (Msg::Connecting, "Connecting"),
    (Msg::NotConnected, "Not connected"),
    (Msg::Reconnect, "Reconnect"),
    (Msg::ThemeLight, "Light"),
    (Msg::ThemeDark, "Dark"),
    (Msg::TerminalTitle, "Terminal"),
    (Msg::SettingsTitle, "Settings"),
    (Msg::GitStaged, "Staged"),
    (Msg::GitUnstaged, "Unstaged"),
    (Msg::GitRefresh, "Refresh"),
    (Msg::OnboardingStepRole, "Your work"),
    (Msg::OnboardingStepPreferences, "Preferences"),
    (Msg::OnboardingStepMode, "UI mode"),
    (Msg::OnboardingModeTitle, "Choose your UI mode"),
    (
        Msg::OnboardingModeDescription,
        "How would you like NC-Code to show its work?",
    ),
    (Msg::OnboardingCoding, "Coding mode"),
    (
        Msg::OnboardingCodingDescription,
        "I want to see code, command output, and change details throughout the development process.",
    ),
    (Msg::OnboardingOfficeMode, "Office mode"),
    (
        Msg::OnboardingOfficeModeDescription,
        "I focus on task progress and results, without needing code, command output, or other technical details.",
    ),
    (Msg::OnboardingHeroTitle, "Simple, Fast, Vibe‑Ready!"),
    (
        Msg::OnboardingHeroDescription,
        "Tackle complex goals with multiple agents.\nStay in control, wherever you are.",
    ),
    (Msg::OnboardingTitle, "What do you do?"),
    (
        Msg::OnboardingDescription,
        "Choose the closest match to your everyday work.",
    ),
    (Msg::OnboardingOffice, "Office professional"),
    (Msg::OnboardingDeveloper, "Software / Data / AI"),
    (Msg::OnboardingStudent, "Students / Teaching / Research"),
    (Msg::OnboardingOther, "Other professions"),
    (Msg::OnboardingInfrastructure, "QA / Operations / Security"),
    (Msg::OnboardingProduct, "Product / Project / Solutions"),
    (Msg::OnboardingDesign, "UI / UX / Visual Design"),
    (Msg::OnboardingCreator, "Media / Content Creation"),
    (
        Msg::OnboardingOperations,
        "Operations / Commerce / Customer Service",
    ),
    (Msg::OnboardingMarketing, "Marketing / Brand / PR"),
    (Msg::OnboardingFinance, "Finance / Accounting / Consulting"),
    (
        Msg::OnboardingIndependent,
        "Entrepreneurship / Freelancing / OPC",
    ),
    (Msg::OnboardingAccounting, "Accounting / Audit / Tax"),
    (Msg::OnboardingLegal, "Legal / Administration / HR"),
    (Msg::OnboardingProactive, "Proactive task suggestions"),
    (
        Msg::OnboardingPreferences,
        "Personalize your work assistant",
    ),
    (
        Msg::OnboardingPreferencesDescription,
        "Choose which features to enable.",
    ),
    (Msg::OnboardingMemory, "Enable Workspace Memory"),
    (Msg::OnboardingSuggestions, "Suggested tasks"),
    (Msg::OnboardingSkip, "Skip"),
    (Msg::OnboardingStart, "Get started"),
    (Msg::OnboardingContinue, "Next"),
    (Msg::OnboardingSaving, "Saving…"),
    (Msg::OnboardingBack, "Back"),
    (Msg::OnboardingError, "Failed to save. Please try again."),
    (Msg::ReorderSection, "Move {section} section"),
    (Msg::GreetingMorningEarly, "Morning, ready when you are"),
    (Msg::GreetingMorning, "Morning, how can I help?"),
    (Msg::GreetingNoon, "Noon break?"),
    (
        Msg::GreetingAfternoon,
        "Good afternoon! Leave the rest to me.",
    ),
    (Msg::GreetingEvening, "Evening, nice work today"),
    (
        Msg::GreetingLateNight,
        "It's late—remember to take care of yourself.",
    ),
    (
        Msg::PlaceholderNewTask,
        "Ask NC-Code anything, @ to add context, / for commands or capabilities",
    ),
    (Msg::PlaceholderFollowUpAsk, "Ask for follow-up changes"),
    (Msg::TaskUntitled, "New task"),
];

/// Simplified Chinese values — verbatim from `zh-CN.ts`.
const ZH: &[(Msg, &str)] = &[
    (Msg::SidebarTasks, "任务"),
    (Msg::NewTask, "新建任务"),
    (Msg::NoTasks, "还没有任务"),
    (Msg::Connecting, "连接中"),
    (Msg::NotConnected, "未连接"),
    (Msg::Reconnect, "重新连接"),
    (Msg::ThemeLight, "浅色"),
    (Msg::ThemeDark, "深色"),
    (Msg::TerminalTitle, "终端"),
    (Msg::SettingsTitle, "设置"),
    (Msg::GitStaged, "已暂存"),
    (Msg::GitUnstaged, "未暂存"),
    (Msg::GitRefresh, "刷新"),
    (Msg::OnboardingStepRole, "工作方向"),
    (Msg::OnboardingStepPreferences, "助手偏好"),
    (Msg::OnboardingStepMode, "UI 模式"),
    (Msg::OnboardingModeTitle, "选择适合你的 UI 模式"),
    (
        Msg::OnboardingModeDescription,
        "你希望 NC-Code 如何呈现工作过程？",
    ),
    (Msg::OnboardingCoding, "编程模式"),
    (
        Msg::OnboardingCodingDescription,
        "我需要查看代码、命令输出和修改细节，掌握完整的开发过程。",
    ),
    (Msg::OnboardingOfficeMode, "办公模式"),
    (
        Msg::OnboardingOfficeModeDescription,
        "我更关注任务进度和结果，不需要查看代码、命令行等技术细节。",
    ),
    (Msg::OnboardingHeroTitle, "简单、迅捷、氛围十足！"),
    (
        Msg::OnboardingHeroDescription,
        "多智能体协作完成复杂目标，随时随地尽在掌控。",
    ),
    (Msg::OnboardingTitle, "你的主要工作方向是？"),
    (
        Msg::OnboardingDescription,
        "选择最接近你日常工作的一项，让 NC-Code 更懂你的工作。",
    ),
    (Msg::OnboardingOffice, "白领 / 办公人群"),
    (Msg::OnboardingDeveloper, "软件开发/数据/AI"),
    (Msg::OnboardingStudent, "学生/教师/科研"),
    (Msg::OnboardingOther, "其他职业"),
    (Msg::OnboardingInfrastructure, "测试/运维/安全"),
    (Msg::OnboardingProduct, "产品/项目/解决方案"),
    (Msg::OnboardingDesign, "UI/UX/视觉设计"),
    (Msg::OnboardingCreator, "自媒体/内容创作"),
    (Msg::OnboardingOperations, "运营/电商/客户服务"),
    (Msg::OnboardingMarketing, "市场营销/品牌/公关"),
    (Msg::OnboardingFinance, "金融/财务/咨询"),
    (Msg::OnboardingIndependent, "创业/自由职业/OPC"),
    (Msg::OnboardingAccounting, "财务/审计/税务"),
    (Msg::OnboardingLegal, "法律/行政/人力资源"),
    (Msg::OnboardingProactive, "主动任务推荐"),
    (Msg::OnboardingPreferences, "选择你的工作助手偏好"),
    (Msg::OnboardingPreferencesDescription, "按需开启以下功能。"),
    (Msg::OnboardingMemory, "开启工作区记忆"),
    (Msg::OnboardingSuggestions, "试试这些任务"),
    (Msg::OnboardingSkip, "跳过"),
    (Msg::OnboardingStart, "开始使用"),
    (Msg::OnboardingContinue, "下一步"),
    (Msg::OnboardingSaving, "正在保存…"),
    (Msg::OnboardingBack, "返回"),
    (Msg::OnboardingError, "保存失败，请重试。"),
    (Msg::ReorderSection, "移动{section}分区"),
    (Msg::GreetingMorningEarly, "早上好呀，新的一天开始啦"),
    (Msg::GreetingMorning, "上午好呀，有什么想让我帮忙的吗"),
    (Msg::GreetingNoon, "中午好呀，要不要先休息一下"),
    (Msg::GreetingAfternoon, "下午好呀，接下来交给我吧"),
    (Msg::GreetingEvening, "晚上好呀，今天辛苦啦"),
    (Msg::GreetingLateNight, "夜深啦，别忘了照顾好自己哦"),
    (
        Msg::PlaceholderNewTask,
        "向 NC-Code 提问，使用 @ 添加上下文，使用 / 选择命令或能力",
    ),
    (Msg::PlaceholderFollowUpAsk, "提出后续修改要求"),
    (Msg::TaskUntitled, "新任务"),
];

fn catalog(locale: Locale) -> &'static [(Msg, &'static str)] {
    match locale {
        Locale::EnUs => EN,
        Locale::ZhCn => ZH,
    }
}

/// `formatMessage({id}, values)` (IntlProvider.tsx:113-127): catalog lookup
/// with `DEFAULT_LOCALE` fallback, then `{key}` substitution.
pub fn format_message(locale: Locale, msg: Msg, values: &[(&str, &str)]) -> String {
    let find = |table: &'static [(Msg, &'static str)]| {
        table
            .iter()
            .find(|(candidate, _)| *candidate == msg)
            .map(|(_, value)| value.to_string())
    };
    let mut text = find(catalog(locale))
        .or_else(|| find(catalog(DEFAULT_LOCALE)))
        .unwrap_or_else(|| msg.id().to_string());
    for (key, value) in values {
        text = text.replace(&format!("{{{key}}}"), value);
    }
    text
}

/// The empty-state greeting for the local hour — mirrors
/// `getChatEmptyGreetingMessageId` (ConversationDraftEmptyState.tsx:25-35):
/// 5-9 morningEarly, 9-12 morning, 12-14 noon, 14-18 afternoon, 18-23
/// evening, otherwise lateNight.
pub fn greeting_msg_for_hour(hour: u32) -> Msg {
    match hour {
        5..=8 => Msg::GreetingMorningEarly,
        9..=11 => Msg::GreetingMorning,
        12..=13 => Msg::GreetingNoon,
        14..=17 => Msg::GreetingAfternoon,
        18..=22 => Msg::GreetingEvening,
        _ => Msg::GreetingLateNight,
    }
}

/// The local wall-clock hour (the desktop analog of the browser's clock the
/// greeting bucket uses).
pub fn local_hour() -> u32 {
    #[cfg(windows)]
    let hour = {
        use windows::Win32::System::SystemInformation::GetLocalTime;
        // SAFETY: GetLocalTime has no preconditions.
        let st = unsafe { GetLocalTime() };
        u32::from(st.wHour)
    };
    #[cfg(not(windows))]
    let hour = {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        ((secs / 3_600) % 24) as u32
    };
    hour
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogs_are_complete_and_paired() {
        for (msg, en) in EN {
            let zh = ZH.iter().find(|(candidate, _)| candidate == msg);
            assert!(zh.is_some(), "{msg:?} missing in the zh-CN catalog");
            assert!(!en.trim().is_empty(), "{msg:?} has an empty en value");
            assert!(
                !zh.unwrap().1.trim().is_empty(),
                "{msg:?} has an empty zh value"
            );
        }
        for (msg, _) in ZH {
            assert!(
                EN.iter().any(|(candidate, _)| candidate == msg),
                "{msg:?} missing in the en-US catalog"
            );
        }
        // Canonical react-intl ids are preserved.
        assert_eq!(Msg::SidebarTasks.id(), "workspaceSidebar.workspaces");
        assert_eq!(
            Msg::OnboardingProactive.id(),
            "chat.officeSuggestions.setting"
        );
    }

    #[test]
    fn placeholder_substitution_matches_the_ts_engine() {
        let text = format_message(Locale::EnUs, Msg::ReorderSection, &[("section", "Tasks")]);
        assert_eq!(text, "Move Tasks section");
        let text = format_message(Locale::ZhCn, Msg::ReorderSection, &[("section", "任务")]);
        assert_eq!(text, "移动任务分区");
    }

    #[test]
    fn locale_preference_resolution_follows_the_ts_rule() {
        assert_eq!(
            resolve_locale(LocalePreference::System, Locale::EnUs),
            Locale::EnUs
        );
        assert_eq!(
            resolve_locale(LocalePreference::Fixed(Locale::ZhCn), Locale::EnUs),
            Locale::ZhCn
        );
        assert_eq!(locale_from_language("zh-CN"), Locale::ZhCn);
        assert_eq!(locale_from_language("ZH-tw"), Locale::ZhCn);
        assert_eq!(locale_from_language("en-US"), Locale::EnUs);
        assert_eq!(locale_from_language(""), DEFAULT_LOCALE);
        assert_eq!(
            LocalePreference::parse("system"),
            Some(LocalePreference::System)
        );
        assert_eq!(
            LocalePreference::parse("zh-CN"),
            Some(LocalePreference::Fixed(Locale::ZhCn))
        );
        assert_eq!(LocalePreference::parse("fr-FR"), None);
    }

    #[test]
    fn locale_codes_round_trip() {
        for locale in [Locale::EnUs, Locale::ZhCn] {
            assert_eq!(Locale::from_code(locale.code()), Some(locale));
        }
        assert_eq!(LocalePreference::Fixed(Locale::EnUs).code(), "en-US");
    }
}
