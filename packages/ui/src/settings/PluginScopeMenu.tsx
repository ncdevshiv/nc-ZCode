import { Dropdown } from "antd";
import type { MenuProps } from "antd";
import { ChevronDown, Cloud, Folder, Monitor } from "lucide-react";
import { testId } from "@zcode/shared";
import { Button } from "@/components/ui/button.js";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import { getWorkspaceKey } from "@/lib/workspaceKey.js";
import type { WorkspaceTabState } from "@/store/tabStore.js";

export function getPluginWorkspaceKey(tab: WorkspaceTabState): string {
  return getWorkspaceKey(tab.workspacePath, tab.workspaceIdentity);
}

export function isPluginScopeWorkspaceConnected(tab: WorkspaceTabState): boolean {
  // 持久化 tab 会保留已经断开的远端项目和已失效的本地目录；Scope 若继续展示，
  // 用户会选中一个没有可用 service target 的项目。远端必须有当前 session，本地必须仍可用。
  if (tab.availability === "unavailable-local-directory") {
    return false;
  }
  const isRemote = Boolean(
    tab.workspaceIdentity?.trim() || tab.remoteTarget || tab.remoteSessionId,
  );
  if (!isRemote) {
    return true;
  }
  return Boolean(tab.remoteSessionId);
}

// 原 align="start"|"center"|"end" + side="bottom" → antd bottomLeft/bottom/bottomRight。
const SCOPE_PLACEMENTS = {
  start: "bottomLeft",
  center: "bottom",
  end: "bottomRight",
} as const;

export function PluginScopeMenu({
  align = "start",
  disabled = false,
  includeUser = true,
  selectedScopeKey,
  triggerIconTestId,
  triggerTestId,
  userOptionTestId,
  workspaceOptionTestIdPrefix,
  workspaceOptions,
  workspaceTabs = [],
  onScopeKeyChange,
}: {
  align?: "start" | "center" | "end";
  disabled?: boolean;
  includeUser?: boolean;
  selectedScopeKey: string;
  triggerIconTestId?: string;
  triggerTestId?: string;
  userOptionTestId?: string;
  workspaceOptionTestIdPrefix?: string;
  workspaceOptions?: Array<{ key: string; label: string; remote?: boolean }>;
  workspaceTabs?: WorkspaceTabState[];
  onScopeKeyChange: (scopeKey: string) => void;
}) {
  const { intl } = useZCodeIntl();
  const scopeWorkspaces =
    workspaceOptions ??
    workspaceTabs.filter(isPluginScopeWorkspaceConnected).map((tab) => ({
      key: getPluginWorkspaceKey(tab),
      label: tab.label,
      remote: Boolean(tab.remoteTarget || tab.remoteSessionId),
    }));
  const selectedWorkspace = scopeWorkspaces.find((workspace) => workspace.key === selectedScopeKey);
  const SelectedWorkspaceIcon = selectedWorkspace?.remote ? Cloud : Folder;
  // 用户作用域是本机配置范围，不能使用登录账号或设备用户名代替其语义。
  const userLabel = intl.formatMessage({ id: "settings.plugin.scope.user" });

  // 原 RadioGroup 单选：antd selectable（非 multiple）点击选中后自动关闭，语义一致。
  const items: MenuProps["items"] = [];
  if (includeUser) {
    items.push({
      key: "user",
      label: (
        <span className="flex items-center gap-2">
          <Monitor className="size-4" aria-hidden="true" />
          <span className="truncate text-ui-base font-medium text-foreground">{userLabel}</span>
        </span>
      ),
      "data-testid": userOptionTestId,
    });
  }
  if (scopeWorkspaces.length > 0) {
    if (includeUser) items.push({ type: "divider" });
    items.push({
      type: "group",
      label: intl.formatMessage({ id: "settings.plugin.scope.workspaces" }),
      children: scopeWorkspaces.map((workspace) => {
        const WorkspaceIcon = workspace.remote ? Cloud : Folder;
        return {
          key: workspace.key,
          label: (
            <span className="flex items-start gap-2">
              <WorkspaceIcon className="mt-0.5 size-4" aria-hidden="true" />
              <span className="min-w-0">
                <span className="block truncate text-ui-base font-medium text-foreground">
                  {workspace.label}
                </span>
              </span>
            </span>
          ),
          "data-testid": workspaceOptionTestIdPrefix
            ? testId(workspaceOptionTestIdPrefix, workspace.key)
            : undefined,
        };
      }),
    });
  }

  return (
    <Dropdown
      trigger={["click"]}
      disabled={disabled}
      placement={SCOPE_PLACEMENTS[align]}
      classNames={{ root: "w-64 max-w-[calc(100vw-2rem)]" }}
      menu={{
        selectable: true,
        selectedKeys: [selectedScopeKey],
        items,
        onClick: ({ key }) => onScopeKeyChange(String(key)),
      }}
    >
      <Button
        type="button"
        variant="outline"
        size="default"
        data-testid={triggerTestId}
        data-plugin-scope-trigger="true"
        data-plugin-scope-key={selectedScopeKey}
        className="rounded-full"
      >
        {selectedWorkspace || !includeUser ? (
          <SelectedWorkspaceIcon
            className="size-4"
            aria-hidden="true"
            data-testid={triggerIconTestId}
          />
        ) : (
          <Monitor className="size-4" aria-hidden="true" data-testid={triggerIconTestId} />
        )}
        <span className="max-w-48 truncate">{selectedWorkspace?.label ?? userLabel}</span>
        <ChevronDown className="size-4 text-foreground-subtlest" aria-hidden="true" />
      </Button>
    </Dropdown>
  );
}
