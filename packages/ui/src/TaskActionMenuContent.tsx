import { TID_V4_TASK_OPEN_IN_SPLIT } from "@zcode/shared";
import type { MenuProps } from "antd";

export interface TaskActionMenuModelProps {
  intl: {
    formatMessage: (desc: { id: string }, values?: Record<string, string>) => string;
  };
  isPinned: boolean;
  fileManagerLabel: string;
  taskSessionFile: { loading: boolean; path: string | null; exists: boolean };
  activeSessionId?: string | null;
  taskNativeSessionLogFile: {
    loading: boolean;
    path: string | null;
    exists: boolean;
  };
  disableTaskActions?: boolean;
  disableTaskTargetActions?: boolean;
  disablePinTaskAction?: boolean;
  disabledReason?: string;
  hideMobileUnsupportedActions?: boolean;
  onTogglePinTask: () => void;
  onStartRenameTask: () => void;
  onArchiveTask: () => void;
  onMarkTaskAsUnread: () => void;
  /** 「在分屏打开」（仅桌面 shell 传入；手机远控不显示该入口）。 */
  onOpenInSplitPane?: () => void;
  /** 当前 session 或 pane 数达上限且目标无已有归属时禁用（保留布局与层级）。 */
  openInSplitPaneDisabled?: boolean;
  onOpenTaskFeedback?: () => void;
  onOpenTaskPathInFileManager: () => void;
  onCopyWorkspacePath: () => void;
  onCopyTaskPath: () => void;
  onCopyTaskLogPath: () => void;
  onCopySessionId?: () => void;
  onViewModelTrajectory?: () => void;
}

/** 任务操作菜单的 antd Menu 模型：items + 按 key 分发的 onClick。
    同一份模型同时供点击下拉（WorkspaceHeaderSections）与右键菜单
    （TaskListItemContextMenu 经 Dropdown trigger="contextMenu"）消费。 */
export function buildTaskActionMenuModel({
  intl,
  isPinned,
  fileManagerLabel,
  taskSessionFile,
  activeSessionId,
  taskNativeSessionLogFile,
  disableTaskActions = false,
  disableTaskTargetActions = false,
  disablePinTaskAction = false,
  disabledReason,
  hideMobileUnsupportedActions = false,
  onTogglePinTask,
  onStartRenameTask,
  onArchiveTask,
  onMarkTaskAsUnread,
  onOpenInSplitPane,
  openInSplitPaneDisabled = false,
  onOpenTaskFeedback,
  onOpenTaskPathInFileManager,
  onCopyWorkspacePath,
  onCopyTaskPath,
  onCopyTaskLogPath,
  onCopySessionId,
  onViewModelTrajectory,
}: TaskActionMenuModelProps): { items: MenuProps["items"]; onClick: MenuProps["onClick"] } {
  const taskTargetActionsDisabled = disableTaskActions || disableTaskTargetActions;
  const targetDisabledReason = taskTargetActionsDisabled ? disabledReason : undefined;
  const actionDisabledReason = disableTaskActions ? disabledReason : undefined;

  const items: MenuProps["items"] = [
    {
      key: "pin",
      label: intl.formatMessage({ id: isPinned ? "taskList.unpin" : "taskList.pin" }),
      disabled: taskTargetActionsDisabled || disablePinTaskAction,
      title: taskTargetActionsDisabled ? disabledReason : undefined,
    },
    {
      key: "rename",
      label: intl.formatMessage({ id: "taskList.rename" }),
      disabled: taskTargetActionsDisabled,
      title: disabledReason,
    },
    {
      key: "archive",
      label: intl.formatMessage({ id: "taskList.archive" }),
      disabled: taskTargetActionsDisabled,
      title: disabledReason,
    },
    {
      key: "mark-unread",
      label: intl.formatMessage({ id: "taskList.markAsUnread" }),
      disabled: taskTargetActionsDisabled,
      title: disabledReason,
    },
    ...(onOpenInSplitPane
      ? [
          {
            key: "open-in-split",
            label: intl.formatMessage({ id: "taskList.openInSplitPane" }),
            disabled: taskTargetActionsDisabled || openInSplitPaneDisabled,
            "data-testid": TID_V4_TASK_OPEN_IN_SPLIT,
          },
        ]
      : []),
    { type: "divider" as const },
    ...(!hideMobileUnsupportedActions
      ? [
          {
            key: "open-in-file-manager",
            label: fileManagerLabel,
            disabled: disableTaskActions,
            title: actionDisabledReason,
          },
        ]
      : []),
    {
      key: "copy-workspace-path",
      label: intl.formatMessage({ id: "appHeader.copyPath" }),
      disabled: disableTaskActions,
      title: actionDisabledReason,
    },
    {
      key: "copy-task-path",
      label: intl.formatMessage({ id: "appHeader.copyTaskPath" }),
      disabled: taskTargetActionsDisabled || taskSessionFile.loading || !taskSessionFile.path,
      title: targetDisabledReason,
    },
    {
      key: "copy-log-path",
      // ZCode Agent 的日志路径可能先按运行时约定得出，当前日期文件尚未落盘。
      // 复制动作只依赖路径字符串，不能把 exists=false 当成不可复制，否则菜单会表现成“不能点”。
      label: intl.formatMessage({ id: "appHeader.copyLogPath" }),
      disabled:
        taskTargetActionsDisabled ||
        taskNativeSessionLogFile.loading ||
        !taskNativeSessionLogFile.path,
      title: targetDisabledReason,
    },
    ...(onCopySessionId
      ? [
          {
            key: "copy-session-id",
            label: intl.formatMessage({ id: "appHeader.copySessionId" }),
            disabled: taskTargetActionsDisabled || !activeSessionId,
            title: targetDisabledReason,
          },
        ]
      : []),
    ...(onViewModelTrajectory
      ? [
          { type: "divider" as const },
          // 调用轨迹查看：从 ~/.zcode/cli 的 model-io 还原该 task 的模型请求/响应/工具调用，
          // 在右侧边栏可视化。只依赖 taskId（即 sessionId），不依赖快照文件是否落盘。
          {
            key: "view-model-trajectory",
            label: intl.formatMessage({ id: "taskList.viewModelTrajectory" }),
            disabled: taskTargetActionsDisabled || !activeSessionId,
            title: targetDisabledReason,
          },
        ]
      : []),
    ...(onOpenTaskFeedback
      ? [
          { type: "divider" as const },
          {
            key: "feedback",
            // 任务菜单之前只有复制日志/路径，用户遇到任务问题时还要手动回到反馈中心。
            // “反馈问题”不是任务管理动作，单独放在菜单底部更符合兜底求助入口的层级。
            label: intl.formatMessage({ id: "taskList.feedback" }),
            disabled: taskTargetActionsDisabled,
          },
        ]
      : []),
  ];

  const onClick: MenuProps["onClick"] = ({ key }) => {
    switch (String(key)) {
      case "pin":
        onTogglePinTask();
        break;
      case "rename":
        onStartRenameTask();
        break;
      case "archive":
        onArchiveTask();
        break;
      case "mark-unread":
        onMarkTaskAsUnread();
        break;
      case "open-in-split":
        onOpenInSplitPane?.();
        break;
      case "open-in-file-manager":
        onOpenTaskPathInFileManager();
        break;
      case "copy-workspace-path":
        onCopyWorkspacePath();
        break;
      case "copy-task-path":
        onCopyTaskPath();
        break;
      case "copy-log-path":
        onCopyTaskLogPath();
        break;
      case "copy-session-id":
        onCopySessionId?.();
        break;
      case "view-model-trajectory":
        onViewModelTrajectory?.();
        break;
      case "feedback":
        onOpenTaskFeedback?.();
        break;
    }
  };

  return { items, onClick };
}
