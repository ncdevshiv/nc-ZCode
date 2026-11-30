import type { ZCodeTaskMeta } from "@zcode/shared";
import type { MenuProps } from "antd";
import { TaskGroupColorDot } from "@/workspace-grouped-tasks/colors.js";
import type { TaskGroupMenuItem } from "@/workspace-grouped-tasks/types.js";

export interface GroupedTaskContextMenuModelProps {
  task: ZCodeTaskMeta;
  currentGroupId?: string;
  groups: TaskGroupMenuItem[];
  intl: {
    formatMessage: (desc: { id: string }) => string;
  };
  fileManagerLabel: string;
  taskSessionFile: { loading: boolean; path: string | null };
  taskNativeSessionLogFile: { loading: boolean; path: string | null };
  onMoveTaskToGroup: (task: ZCodeTaskMeta, groupId: string | null) => void;
  onMoveTaskToTop: (task: ZCodeTaskMeta) => void;
  onStartRenameTask: (task: ZCodeTaskMeta) => void;
  onArchiveTask: (task: ZCodeTaskMeta) => void;
  onMarkTaskAsUnread: (task: ZCodeTaskMeta) => void;
  onOpenTaskPathInFileManager: () => void;
  onCopyText: (label: string, text: string | null) => void;
  onOpenTaskFeedback: () => void;
  disabledReason?: string;
}

/** 分组任务右键菜单的 antd Menu 模型：items + 按 key 分发的 onClick。
    由 task-row / group-item 的 Dropdown trigger="contextMenu" 消费。 */
export function buildGroupedTaskContextMenuModel({
  task,
  currentGroupId,
  groups,
  intl,
  fileManagerLabel,
  taskSessionFile,
  taskNativeSessionLogFile,
  onMoveTaskToGroup,
  onMoveTaskToTop,
  onStartRenameTask,
  onArchiveTask,
  onMarkTaskAsUnread,
  onOpenTaskPathInFileManager,
  onCopyText,
  onOpenTaskFeedback,
  disabledReason,
}: GroupedTaskContextMenuModelProps): {
  items: MenuProps["items"];
  onClick: MenuProps["onClick"];
} {
  const disabled = Boolean(disabledReason);
  const items: MenuProps["items"] = [
    {
      key: "move-to-group",
      label: intl.formatMessage({ id: "taskGroup.moveToGroup" }),
      disabled,
      title: disabledReason,
      children: [
        {
          key: "remove-from-group",
          label: intl.formatMessage({ id: "taskGroup.removeFromGroup" }),
          disabled: disabled || !currentGroupId,
          title: disabledReason,
        },
        { type: "divider" as const },
        ...groups.map((group) => ({
          key: `group:${group.id}`,
          label: (
            <span className="flex items-center gap-2">
              <TaskGroupColorDot color={group.color} />
              <span className="truncate">{group.title}</span>
            </span>
          ),
          disabled: disabled || group.id === currentGroupId,
          title: disabledReason,
        })),
      ],
    },
    {
      key: "move-to-top",
      label: intl.formatMessage({ id: "taskGroup.moveToTop" }),
      disabled,
      title: disabledReason,
    },
    { type: "divider" as const },
    {
      key: "rename",
      label: intl.formatMessage({ id: "taskList.rename" }),
      disabled,
      title: disabledReason,
    },
    {
      key: "archive",
      label: intl.formatMessage({ id: "taskList.archive" }),
      disabled,
      title: disabledReason,
    },
    {
      key: "mark-unread",
      label: intl.formatMessage({ id: "taskList.markAsUnread" }),
      disabled,
      title: disabledReason,
    },
    { type: "divider" as const },
    {
      key: "open-in-file-manager",
      label: fileManagerLabel,
      disabled,
      title: disabledReason,
    },
    {
      key: "copy-workspace-path",
      label: intl.formatMessage({ id: "appHeader.copyPath" }),
    },
    {
      key: "copy-task-path",
      label: intl.formatMessage({ id: "appHeader.copyTaskPath" }),
      disabled: taskSessionFile.loading || !taskSessionFile.path,
    },
    {
      key: "copy-log-path",
      label: intl.formatMessage({ id: "appHeader.copyLogPath" }),
      disabled: taskNativeSessionLogFile.loading || !taskNativeSessionLogFile.path,
    },
    {
      key: "copy-session-id",
      label: intl.formatMessage({ id: "appHeader.copySessionId" }),
    },
    { type: "divider" as const },
    {
      key: "feedback",
      label: intl.formatMessage({ id: "taskList.feedback" }),
    },
  ];

  const onClick: MenuProps["onClick"] = ({ key }) => {
    const keyString = String(key);
    if (keyString === "remove-from-group") {
      onMoveTaskToGroup(task, null);
    } else if (keyString.startsWith("group:")) {
      onMoveTaskToGroup(task, keyString.slice("group:".length));
    } else if (keyString === "move-to-top") {
      onMoveTaskToTop(task);
    } else if (keyString === "rename") {
      onStartRenameTask(task);
    } else if (keyString === "archive") {
      onArchiveTask(task);
    } else if (keyString === "mark-unread") {
      onMarkTaskAsUnread(task);
    } else if (keyString === "open-in-file-manager") {
      onOpenTaskPathInFileManager();
    } else if (keyString === "copy-workspace-path") {
      onCopyText(intl.formatMessage({ id: "appHeader.copyPath" }), task.workspacePath);
    } else if (keyString === "copy-task-path") {
      onCopyText(intl.formatMessage({ id: "appHeader.copyTaskPath" }), taskSessionFile.path);
    } else if (keyString === "copy-log-path") {
      onCopyText(
        intl.formatMessage({ id: "appHeader.copyLogPath" }),
        taskNativeSessionLogFile.path,
      );
    } else if (keyString === "copy-session-id") {
      onCopyText(intl.formatMessage({ id: "appHeader.copySessionId" }), task.taskId);
    } else if (keyString === "feedback") {
      onOpenTaskFeedback();
    }
  };

  return { items, onClick };
}
