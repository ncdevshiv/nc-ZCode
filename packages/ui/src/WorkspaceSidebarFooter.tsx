/* oxlint-disable eslint(max-lines) -- footer 聚合账户、主题、模式和快捷键菜单。 */
import type { Locale, UserInfo } from "@zcode/shared";
import { memo, useCallback, useEffect, useState } from "react";
import {
  DesktopCommandIds,
  TID_LOGIN_MENU_ITEM,
  TID_LOGIN_TRIGGER,
  TID_LOGOUT_BUTTON,
  TID_TASK_SETTINGS_BUTTON,
} from "@zcode/shared";
import { ControlHintTooltip } from "@/ControlHintTooltip.js";
import { Avatar, Dropdown } from "antd";
import type { MenuProps } from "antd";
import { cn } from "@/components/lib/utils.js";
import { Button } from "@/components/ui/button.js";
import {
  PencilRuler,
  Globe,
  Loader2,
  LogInIcon,
  LogOut,
  Maximize,
  Palette,
  Settings,
  User,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import { usePlatform } from "@/hooks/usePlatform.js";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import { useShortcutCommandLabel } from "@/shortcuts/useShortcutBindings.js";
import { useZCodeStore } from "@/store/StoreProvider.js";
import { normalizeInterfaceMode } from "@/lib/interfaceMode.js";
import {
  NC_CODE_PRODUCT_NAME,
  ZCODE_ACCOUNT_SERVICES_AVAILABLE,
} from "@/lib/productCapabilities.js";
import type { Theme } from "@/useTheme.js";
import {
  WorkspaceSidebarFooterPlanBadge,
  useWorkspaceSidebarFooterUsageSummaryMenu,
  useWorkspaceSidebarFooterUsageSummaryState,
} from "@/WorkspaceSidebarFooterUsageSummary.js";

const DESKTOP_ZOOM_MIN_LEVEL = -3;
const DESKTOP_ZOOM_MAX_LEVEL = 5;

function getSidebarProfileName(user?: UserInfo | null): string {
  const displayName = user?.displayName?.trim();
  if (displayName) {
    return displayName;
  }

  const username = user?.username?.trim();
  if (username) {
    return username;
  }

  return NC_CODE_PRODUCT_NAME;
}

function getSidebarProfileBadge(
  user: UserInfo | null | undefined,
  formatMessage: ReturnType<typeof useZCodeIntl>["intl"]["formatMessage"],
): string {
  if (user) {
    return getSidebarProfileName(user);
  }

  if (!ZCODE_ACCOUNT_SERVICES_AVAILABLE) {
    return NC_CODE_PRODUCT_NAME;
  }

  return formatMessage({ id: "sidebar.profile.notLoggedIn" });
}

function getAvatarFallbackText(user: UserInfo | null | undefined): string {
  const source = user?.displayName?.trim() || user?.username?.trim() || "N";
  return source[0]?.toUpperCase() ?? "N";
}

export const WorkspaceSidebarFooter = memo(function WorkspaceSidebarFooterComponent({
  theme,
  localeMenuValue,
  onLocaleChange,
  onThemeChange,
  onSettingsButtonClick,
  onUsageClick,
  onUpgradeClick,
  onLogin,
  onLogout,
  settingsButtonMode = "settings",
  user,
  workspacePath,
  workspaceIdentity,
  workspaceRemoteSessionId,
  activeTaskId,
  isDesktop = false,
  className,
}: {
  theme: Theme;
  localeMenuValue: Locale | "system";
  onLocaleChange: (value: string) => void;
  onThemeChange: (value: string) => void;
  onSettingsButtonClick?: () => void;
  onUsageClick?: () => void;
  onUpgradeClick?: Parameters<
    typeof useWorkspaceSidebarFooterUsageSummaryMenu
  >[0]["onUpgradeClick"];
  onLogin?: () => void;
  onLogout?: () => void;
  settingsButtonMode?: "settings" | "back";
  user?: UserInfo | null;
  workspacePath?: string;
  workspaceIdentity?: string;
  workspaceRemoteSessionId?: string;
  activeTaskId?: string | null;
  isDesktop?: boolean;
  className?: string;
}) {
  const { intl } = useZCodeIntl();
  const platform = usePlatform();
  const interfaceMode = useZCodeStore((state) => state.interfaceMode);
  const setInterfaceMode = useZCodeStore((state) => state.setInterfaceMode);
  const zoomInShortcutLabel = useShortcutCommandLabel("zoomIn");
  const zoomOutShortcutLabel = useShortcutCommandLabel("zoomOut");
  const resetZoomShortcutLabel = useShortcutCommandLabel("resetZoom");
  const isRestoringOAuthSession = useZCodeStore((state) => state.isRestoringOAuthSession);
  const profileBadge = getSidebarProfileBadge(user, intl.formatMessage);
  const avatarFallbackText = getAvatarFallbackText(user);
  const avatarKey = user?.avatarUrl ?? user?.id ?? "guest";
  const showAuthRestoreLoading = !user && isRestoringOAuthSession;
  const usageSummaryState = useWorkspaceSidebarFooterUsageSummaryState({
    enabled: ZCODE_ACCOUNT_SERVICES_AVAILABLE,
    workspaceIdentity,
    workspacePath,
  });
  const profileContent = (
    <>
      <Avatar
        key={avatarKey}
        src={user?.avatarUrl ?? undefined}
        alt={profileBadge}
        className="bg-background text-foreground"
      >
        {user ? (
          avatarFallbackText
        ) : showAuthRestoreLoading ? (
          <>
            {/* OAuth 启动恢复未落定前，footer 之前会直接显示未登录头像，
                用户很容易把“还在校验”误判成“已经退出”。
                这里用 loading 图标明确表达“状态确认中”，等恢复成功或失败后再展示最终状态。 */}
            <Loader2 className="size-4 animate-spin" />
            <span className="sr-only">{intl.formatMessage({ id: "common.loading" })}</span>
          </>
        ) : (
          <User className="size-4" />
        )}
      </Avatar>
      <div className="min-w-0 flex-1 overflow-hidden text-left">
        <div className="flex min-w-0 items-center gap-1.5">
          <span className="min-w-0 truncate text-ui-base font-semibold text-foreground">
            {profileBadge}
          </span>
          {ZCODE_ACCOUNT_SERVICES_AVAILABLE && user ? (
            <WorkspaceSidebarFooterPlanBadge state={usageSummaryState} />
          ) : null}
        </div>
      </div>
    </>
  );
  const settingsButtonLabel =
    settingsButtonMode === "back"
      ? intl.formatMessage({ id: "workspace.backToWorkspace" })
      : intl.formatMessage({ id: "settings.title" });
  const usageButtonClick = onUsageClick ?? onSettingsButtonClick;
  const usageSummaryMenu = useWorkspaceSidebarFooterUsageSummaryMenu({
    state: usageSummaryState,
    onUsageClick: usageButtonClick,
    onUpgradeClick,
  });
  const [profileMenuOpen, setProfileMenuOpen] = useState(false);
  const [desktopZoomLevel, setDesktopZoomLevel] = useState(0);
  const runDesktopZoomCommand = useCallback(
    (command: (typeof DesktopCommandIds)["ZoomIn" | "ZoomOut" | "ResetZoom"]) => {
      void platform.executeDesktopCommand(command);
    },
    [platform],
  );

  useEffect(() => {
    if (!isDesktop) {
      setDesktopZoomLevel(0);
      return;
    }

    let isCancelled = false;
    void platform.getDesktopZoomLevel?.().then((state) => {
      if (!isCancelled && Number.isFinite(state.zoomLevel)) {
        setDesktopZoomLevel(state.zoomLevel);
      }
    });

    const dispose = platform.onDesktopZoomLevelChanged?.((state) => {
      if (Number.isFinite(state.zoomLevel)) {
        setDesktopZoomLevel(state.zoomLevel);
      }
    });

    return () => {
      isCancelled = true;
      dispose?.();
    };
  }, [isDesktop, platform]);

  const canResetDesktopZoom = desktopZoomLevel !== 0;
  const canZoomIn = desktopZoomLevel < DESKTOP_ZOOM_MAX_LEVEL;
  const canZoomOut = desktopZoomLevel > DESKTOP_ZOOM_MIN_LEVEL;

  const renderShortcutLabel = (text: string, shortcut: string) => (
    <span className="flex w-full items-center justify-between gap-6">
      <span>{text}</span>
      <span className="text-ui-xs tracking-widest text-foreground-subtlest">{shortcut}</span>
    </span>
  );
  const profileMenuItems: MenuProps["items"] = [
    {
      key: "locale",
      icon: <Globe className="size-4" />,
      label: intl.formatMessage({ id: "settings.locale" }),
      children: [
        {
          key: "locale-system",
          label: intl.formatMessage({ id: "sidebar.settings.systemDefault" }),
        },
        {
          key: "locale-en-US",
          label: intl.formatMessage({ id: "sidebar.settings.locale.en-US" }),
        },
        {
          key: "locale-zh-CN",
          label: intl.formatMessage({ id: "sidebar.settings.locale.zh-CN" }),
        },
      ],
    },
    {
      key: "theme",
      icon: <Palette className="size-4" />,
      label: intl.formatMessage({ id: "settings.themeMode" }),
      children: [
        {
          key: "theme-system",
          label: intl.formatMessage({ id: "sidebar.settings.systemDefault" }),
        },
        {
          key: "theme-zai-dark",
          label: intl.formatMessage({ id: "sidebar.settings.theme.zai-dark" }),
        },
        {
          key: "theme-zai-light",
          label: intl.formatMessage({ id: "sidebar.settings.theme.zai-light" }),
        },
      ],
    },
    {
      key: "interface-mode",
      icon: <PencilRuler className="size-4" />,
      label: intl.formatMessage({ id: "settings.interfaceMode" }),
      children: [
        {
          key: "mode-coding",
          label: intl.formatMessage({ id: "settings.interfaceMode.coding" }),
        },
        {
          key: "mode-office",
          label: intl.formatMessage({ id: "settings.interfaceMode.office" }),
        },
      ],
    },
    // 快捷键设置：缩放子菜单 label 读生效表，设置页改绑后即时跟随
    // 收口重复缩放子菜单时误留了语言之后的那份，导致菜单顺序变成
    // 语言→缩放→主题；账户菜单分组顺序固定为 语言→主题→界面模式→缩放→用量→登录/登出，
    // 这里把唯一一份（读生效表）挪回用量摘要之前，不要再补第二份缩放子菜单。
    ...(isDesktop
      ? [
          {
            key: "zoom",
            icon: <ZoomIn className="size-4" />,
            label: intl.formatMessage({ id: "sidebar.settings.interfaceZoom" }),
            children: [
              {
                key: "zoom-in",
                icon: <ZoomIn className="size-4" />,
                label: renderShortcutLabel(
                  intl.formatMessage({ id: "titleBar.menu.view.zoomIn" }),
                  zoomInShortcutLabel,
                ),
                disabled: !canZoomIn,
              },
              {
                key: "zoom-out",
                icon: <ZoomOut className="size-4" />,
                label: renderShortcutLabel(
                  intl.formatMessage({ id: "titleBar.menu.view.zoomOut" }),
                  zoomOutShortcutLabel,
                ),
                disabled: !canZoomOut,
              },
              {
                key: "reset-zoom",
                icon: <Maximize className="size-4" />,
                label: renderShortcutLabel(
                  intl.formatMessage({ id: "titleBar.menu.view.actualSize" }),
                  resetZoomShortcutLabel,
                ),
                disabled: !canResetDesktopZoom,
              },
            ],
          },
        ]
      : []),
    // 升级入口状态不再以菜单开关为生命周期边界。
    ...(ZCODE_ACCOUNT_SERVICES_AVAILABLE ? (usageSummaryMenu.items ?? []) : []),
    ...(ZCODE_ACCOUNT_SERVICES_AVAILABLE && onLogin && !user
      ? [
          { type: "divider" as const },
          {
            key: "login",
            icon: <LogInIcon className="size-4" />,
            label: intl.formatMessage({ id: "app.login" }),
            "data-testid": TID_LOGIN_MENU_ITEM,
          },
        ]
      : []),
    ...(onLogout
      ? [
          { type: "divider" as const },
          {
            key: "logout",
            icon: <LogOut className="size-4" />,
            label: intl.formatMessage({ id: "app.logout" }),
            "data-testid": TID_LOGOUT_BUTTON,
          },
        ]
      : []),
  ];

  return (
    // footer 被 Settings 复用，页面专属边距由调用方传入，避免修改共享默认样式。
    <footer className={cn("flex shrink-0 flex-col gap-2.5 px-4 pt-2 pb-4", className)}>
      <div className="flex min-w-0 gap-2">
        {/* 菜单内容保持挂载（antd autoDestroy 默认 false），避免每次点击头像菜单都重建 footer 内部状态。*/}
        <Dropdown
          trigger={["click"]}
          placement="bottomLeft"
          open={profileMenuOpen}
          onOpenChange={setProfileMenuOpen}
          classNames={{ root: "w-max min-w-50" }}
          menu={{
            // 三个子菜单各持一组单选项：selectedKeys 取并集，点击仍自动关闭（非 multiple）。
            selectable: true,
            selectedKeys: [`locale-${localeMenuValue}`, `theme-${theme}`, `mode-${interfaceMode}`],
            items: profileMenuItems,
            onClick: ({ key }) => {
              const value = String(key);
              if (value.startsWith("locale-")) {
                onLocaleChange(value.slice("locale-".length));
              } else if (value.startsWith("theme-")) {
                onThemeChange(value.slice("theme-".length));
              } else if (value.startsWith("mode-")) {
                setInterfaceMode(normalizeInterfaceMode(value.slice("mode-".length)));
              } else if (value === "zoom-in") {
                runDesktopZoomCommand(DesktopCommandIds.ZoomIn);
              } else if (value === "zoom-out") {
                runDesktopZoomCommand(DesktopCommandIds.ZoomOut);
              } else if (value === "reset-zoom") {
                runDesktopZoomCommand(DesktopCommandIds.ResetZoom);
              } else if (value === "login") {
                onLogin?.();
              } else if (value === "logout") {
                onLogout?.();
              } else {
                usageSummaryMenu.handleSelect(value);
              }
            },
          }}
        >
          {/* 头像和 Login 之前直接绑定到登录动作，导致用户无法从这里打开偏好设置。
            现在把这一块改成统一的设置菜单入口，登录/退出留在菜单项里，交互职责更清晰。 */}
          <Button
            type="button"
            variant="ghost"
            size={"lg"}
            className="min-w-0 flex-1 justify-start gap-2 overflow-hidden rounded-tl-2xl rounded-bl-2xl border-0 pl-0"
            data-testid={TID_LOGIN_TRIGGER}
            aria-label={profileBadge}
          >
            {/* Button 默认 shrink-0 且带 whitespace-nowrap，超长用户名会把 footer 撑出 sidebar。
              这里让触发按钮和文本列都允许收缩，并只在用户名自身做单行截断。 */}
            {profileContent}
          </Button>
        </Dropdown>
        <div className="flex shrink-0 items-center gap-1.5">
          <ControlHintTooltip title={settingsButtonLabel}>
            <Button
              type="button"
              variant="ghost"
              size="icon-lg"
              data-testid={TID_TASK_SETTINGS_BUTTON}
              aria-label={settingsButtonLabel}
              disabled={!onSettingsButtonClick}
              onClick={onSettingsButtonClick}
            >
              <Settings className="size-4" />
            </Button>
          </ControlHintTooltip>
        </div>
      </div>
    </footer>
  );
});
