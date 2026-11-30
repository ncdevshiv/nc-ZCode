import { Dropdown } from "antd";
import type { MenuProps } from "antd";
import {
  DesktopCommandIds,
  TID_WORKSPACE_HELP_MENU_RESOURCE_MANAGER,
  TID_WORKSPACE_HELP_MENU_TRIGGER,
} from "@zcode/shared";
import {
  ActivityIcon,
  BookOpenIcon,
  CircleHelpIcon,
  LightbulbIcon,
  InfoIcon,
  MessageSquareIcon,
  UsersIcon,
  RefreshCwIcon,
} from "lucide-react";
import { Badge } from "@/components/ui/badge.js";
import { Button } from "@/components/ui/button.js";
import { cn } from "@/components/lib/utils.js";
import { ControlHintTooltip } from "@/ControlHintTooltip.js";
import { useFeedbackStore } from "@/feedback/feedbackStore.js";
import { useDesktopUpdateMenu } from "@/hooks/useDesktopUpdateMenu.js";
import { usePlatform } from "@/hooks/usePlatform.js";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import { createHelpMenuActionHandlers } from "@/lib/helpMenuActions.js";

export function WorkspaceHelpMenuButton({
  className,
  isDesktop = false,
}: {
  className?: string;
  /**
   * 是否桌面端。由挂载处注入而不是在组件内嗅探：Web 的 IPlatformService 桩同样实现了
   * executeDesktopCommand（no-op），拿它判定会让 Web 端出现一个点了没反应的「资源管理器」。
   */
  isDesktop?: boolean;
}) {
  const { intl } = useZCodeIntl();
  const platform = usePlatform();
  const updateMenu = useDesktopUpdateMenu(isDesktop);
  const openFeedbackSubmit = useFeedbackStore((state) => state.openSubmit);
  const openFeatureRequest = useFeedbackStore((state) => state.openFeatureRequest);
  const helpMenuLabel = intl.formatMessage({ id: "workspaceHeader.help.menu" });
  const helpMenuActions = createHelpMenuActionHandlers({
    platform,
    intl,
    openSubmit: openFeedbackSubmit,
  });
  const handleOpenCommunity = () => {
    void platform.openCommunity();
  };
  const handleOpenResourceManager = () => {
    void platform.executeDesktopCommand(DesktopCommandIds.OpenResourceManager);
  };

  const handleShowAbout = () => {
    void platform.executeDesktopCommand(DesktopCommandIds.ShowAbout);
  };

  const items: MenuProps["items"] = [
    {
      key: "docs",
      icon: <BookOpenIcon className="size-4" />,
      label: intl.formatMessage({ id: "workspaceHeader.help.docs" }),
    },
    {
      key: "community",
      icon: <UsersIcon className="size-4" />,
      label: intl.formatMessage({ id: "workspaceHeader.help.community" }),
    },
    {
      key: "issueReport",
      icon: <MessageSquareIcon className="size-4" />,
      label: intl.formatMessage({ id: "workspaceHeader.help.issueReport" }),
    },
    {
      key: "productRequest",
      icon: <LightbulbIcon className="size-4" />,
      label: intl.formatMessage({ id: "workspaceHeader.help.productRequest" }),
    },
    // Windows/Linux 没有原生菜单栏，自绘标题栏箭头菜单也已下线，
    // 资源管理器只能从这里进；Web 端没有该窗口，不渲染。
    ...(isDesktop
      ? [
          { type: "divider" as const },
          {
            key: "resourceManager",
            icon: <ActivityIcon className="size-4" />,
            label: intl.formatMessage({ id: "titleBar.menu.help.resourceManager" }),
            "data-testid": TID_WORKSPACE_HELP_MENU_RESOURCE_MANAGER,
          },
          ...(updateMenu.visible
            ? [
                {
                  key: "checkUpdates",
                  icon: <RefreshCwIcon className="size-4" />,
                  disabled: updateMenu.disabled,
                  label:
                    updateMenu.labelId === "desktopMenu.help.restartToUpdate" ? (
                      <span className="inline-flex items-center gap-1.5">
                        <span className="whitespace-nowrap">
                          {intl.formatMessage({ id: "desktopMenu.help.restartUpdateAction" })}
                        </span>
                        <Badge
                          variant="secondary"
                          className="h-4 px-1.5 py-0 bg-success/10 text-success"
                        >
                          {updateMenu.labelValues?.version}
                        </Badge>
                      </span>
                    ) : (
                      intl.formatMessage({ id: updateMenu.labelId }, updateMenu.labelValues)
                    ),
                },
              ]
            : []),
          {
            key: "about",
            icon: <InfoIcon className="size-4" />,
            label: intl.formatMessage({ id: "titleBar.menu.help.about" }),
          },
        ]
      : []),
  ];
  const itemActions: Record<string, () => void> = {
    docs: helpMenuActions.openProductDocs,
    community: handleOpenCommunity,
    issueReport: helpMenuActions.openIssueReport,
    productRequest: openFeatureRequest,
    resourceManager: handleOpenResourceManager,
    checkUpdates: () => updateMenu.checkForUpdates(),
    about: handleShowAbout,
  };

  return (
    <Dropdown
      trigger={["click"]}
      // 原 align="end" + side="bottom" → antd 右下弹出。
      placement="bottomRight"
      menu={{
        items,
        onClick: ({ key }) => itemActions[String(key)]?.(),
      }}
    >
      {/* ControlHintTooltip 不转发 ref/触发器属性，Dropdown 需要能接收 ref 的 DOM 子节点；
          用 inline-flex span 承接触发器属性，气泡仍锚定按钮本身。 */}
      <span className="inline-flex">
        <ControlHintTooltip title={helpMenuLabel} side="bottom">
          <Button
            type="button"
            variant="ghost"
            size="icon-md"
            // Settings 页会把帮助按钮绝对定位在 Electron 顶部拖拽区上方。
            // 只依赖外层容器 no-drag 时，真实 trigger 仍可能被标题栏 drag 区吞掉点击。
            className={cn(
              "text-foreground hover:bg-hover hover:text-foreground [app-region:no-drag]",
              className,
            )}
            aria-label={helpMenuLabel}
            data-testid={TID_WORKSPACE_HELP_MENU_TRIGGER}
          >
            <CircleHelpIcon className="size-4" />
          </Button>
        </ControlHintTooltip>
      </span>
    </Dropdown>
  );
}
