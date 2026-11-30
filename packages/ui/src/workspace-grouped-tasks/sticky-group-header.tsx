import type { ZCodeGroupedTaskViewNode, ZCodeTaskGroupColor } from "@zcode/services";
import { ChevronDownIcon, ChevronRightIcon, MessageCirclePlus } from "lucide-react";
import { cn } from "@/components/lib/utils.js";
import { Button } from "@/components/ui/button.js";
import { Dropdown } from "antd";
import { ControlHintTooltip } from "@/ControlHintTooltip.js";
import { CRON_DEFAULT_GROUP_ID, OFF_PEAK_DEFAULT_GROUP_ID } from "@zcode/shared";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import { getTaskGroupDisplayTitle } from "@/workspace-grouped-tasks/group-title.js";
import {
  TASK_GROUP_COLORS,
  TaskGroupColorDot,
  TaskGroupColorMark,
} from "@/workspace-grouped-tasks/shared.js";

type StickyGroupNode = Extract<ZCodeGroupedTaskViewNode, { type: "group" }>;

export function StickyGroupHeader({
  node,
  collapsed,
  tooltipsDisabled,
  onCreateTask,
  onToggleCollapsed,
  onUpdateGroupColor,
  onUngroupGroup,
}: {
  node: StickyGroupNode;
  collapsed: boolean;
  tooltipsDisabled?: boolean;
  onCreateTask: () => void;
  onToggleCollapsed: (groupId: string) => void;
  onUpdateGroupColor: (groupId: string, color: ZCodeTaskGroupColor) => void;
  onUngroupGroup: (groupId: string) => void;
}) {
  const { intl } = useZCodeIntl();
  const taskCount = node.tasks.length;
  // 系统分组（cron / 闲时）标题按语言环境本地化展示，与 GroupItem 保持一致。
  const displayTitle = getTaskGroupDisplayTitle(node.group, {
    cron: intl.formatMessage({ id: "taskGroup.cronGroupName" }),
    offPeak: intl.formatMessage({ id: "offPeak.sidebar.groupTitle" }),
  });
  // sticky header 的右键菜单要和 GroupItem 一样裁剪系统分组的“解散”项，
  // 否则 cron/闲时组滚动吸顶时可被误解散。系统分组一律不提供解散入口。
  const isSystemGroup =
    node.group.id === CRON_DEFAULT_GROUP_ID || node.group.id === OFF_PEAK_DEFAULT_GROUP_ID;
  const handleToggle = () => onToggleCollapsed(node.group.id);
  const handleGroupColorChange = (color: string) => {
    onUpdateGroupColor(node.group.id, color as ZCodeTaskGroupColor);
  };
  const newTaskButton = (
    <Button
      type="button"
      variant="ghost"
      size="icon-sm"
      className="size-6 shrink-0 text-foreground-subtle hover:bg-hover hover:text-foreground"
      aria-label={intl.formatMessage({ id: "taskGroup.newTask" })}
      onClick={(event) => {
        event.stopPropagation();
        onCreateTask();
      }}
      onMouseDown={(event) => event.stopPropagation()}
      onPointerDown={(event) => event.stopPropagation()}
      onTouchStart={(event) => event.stopPropagation()}
    >
      <MessageCirclePlus aria-hidden="true" className="size-3.5" />
    </Button>
  );
  const newTaskAction = tooltipsDisabled ? (
    newTaskButton
  ) : (
    <ControlHintTooltip title={intl.formatMessage({ id: "taskGroup.newTask" })}>
      {newTaskButton}
    </ControlHintTooltip>
  );

  return (
    <div className="px-2 pb-1">
      <Dropdown
        trigger={["contextMenu"]}
        classNames={{ root: "w-44" }}
        menu={{
          items: [
            { key: "new-task", label: intl.formatMessage({ id: "taskGroup.newTask" }) },
            { type: "divider" },
            {
              key: "change-color",
              label: intl.formatMessage({ id: "taskGroup.changeColor" }),
              children: TASK_GROUP_COLORS.map((color) => ({
                key: `color:${color}`,
                label: (
                  <span className="flex items-center gap-2">
                    <TaskGroupColorDot color={color} />
                    <span>{intl.formatMessage({ id: `taskGroup.color.${color}` })}</span>
                  </span>
                ),
              })),
            },
            ...(isSystemGroup
              ? []
              : [
                  { type: "divider" as const },
                  {
                    key: "ungroup",
                    label: intl.formatMessage({ id: "taskGroup.ungroup" }),
                  },
                ]),
          ],
          onClick: ({ key }) => {
            const keyString = String(key);
            if (keyString === "new-task") {
              onCreateTask();
            } else if (keyString === "ungroup") {
              onUngroupGroup(node.group.id);
            } else if (keyString.startsWith("color:")) {
              handleGroupColorChange(keyString.slice("color:".length));
            }
          },
        }}
      >
        <div
          role="button"
          tabIndex={0}
          aria-expanded={!collapsed}
          className={cn(
            "flex h-8 items-center gap-1 rounded-lg border border-border bg-background pl-1.5 pr-1 text-ui-base text-foreground shadow-sm",
            "cursor-pointer transition-[border-color,box-shadow] hover:border-border-hover",
          )}
          onClick={handleToggle}
          onKeyDown={(event) => {
            if (event.key !== "Enter" && event.key !== " ") {
              return;
            }
            event.preventDefault();
            handleToggle();
          }}
        >
          {/* 原 RadioGroup 单选：antd selectable（非 multiple）点击后自动关闭。 */}
          <Dropdown
            trigger={["click"]}
            placement="bottomLeft"
            classNames={{ root: "w-40 min-w-40" }}
            // 菜单内点击/按下不冒泡到分组 header（原 Content 上的 stopPropagation）。
            popupRender={(node) => (
              <div onClick={(e) => e.stopPropagation()} onPointerDown={(e) => e.stopPropagation()}>
                {node}
              </div>
            )}
            menu={{
              selectable: true,
              selectedKeys: [node.group.color],
              items: [
                {
                  type: "group",
                  label: intl.formatMessage({ id: "taskGroup.color" }),
                  children: TASK_GROUP_COLORS.map((color) => ({
                    key: color,
                    label: (
                      <span className="flex items-center gap-2">
                        <TaskGroupColorDot color={color} />
                        <span>{intl.formatMessage({ id: `taskGroup.color.${color}` })}</span>
                      </span>
                    ),
                  })),
                },
              ],
              onClick: ({ key }) => handleGroupColorChange(String(key)),
            }}
          >
            <button
              type="button"
              className="flex size-5 shrink-0 items-center justify-center rounded-full hover:bg-hover focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-input-border-focused"
              aria-label={intl.formatMessage({ id: "taskGroup.color" })}
              onClick={(event) => event.stopPropagation()}
              onMouseDown={(event) => event.stopPropagation()}
              onPointerDown={(event) => event.stopPropagation()}
              onTouchStart={(event) => event.stopPropagation()}
            >
              <TaskGroupColorMark color={node.group.color} />
            </button>
          </Dropdown>
          <div className="flex min-w-0 flex-1 items-center gap-1">
            <span
              className="min-w-0 max-w-full truncate rounded-sm px-1 text-left text-foreground"
              title={displayTitle}
            >
              {displayTitle}
            </span>
            {collapsed ? (
              <ChevronRightIcon
                aria-hidden="true"
                className="size-3.5 shrink-0 text-foreground-subtlest"
              />
            ) : (
              <ChevronDownIcon
                aria-hidden="true"
                className="size-3.5 shrink-0 text-foreground-subtlest"
              />
            )}
          </div>
          <span className="inline-flex min-w-5 shrink-0 items-center justify-center rounded-full bg-tag/50 px-1.5 py-0.5 text-ui-sm font-medium leading-none text-foreground-subtle">
            {taskCount}
          </span>
          {newTaskAction}
        </div>
      </Dropdown>
    </div>
  );
}
