/* 闲时任务编辑页顶栏动作菜单：Save 右侧「⋯」→ 按状态给 暂停/继续 + 删除。
   与列表卡片菜单同义，供编辑页内直接操作；queued→暂停、paused→继续，终态只留删除。
   样式与定时任务编辑页顶栏菜单同源。 */
import { Dropdown } from "antd";
import type { MenuProps } from "antd";
import { TID_OFFPEAK_CARD_MENU, type ZCodeOffPeakTask } from "@zcode/shared";
import {
  AutomationContinueIcon,
  AutomationMoreHorizontalIcon,
  AutomationPauseActionIcon,
  AutomationTrashIcon,
} from "@/settings/AutomationDesignPrimitives.js";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";

export function OffPeakEditActionsMenu({
  task,
  onPause,
  onContinue,
  onDelete,
}: {
  task: ZCodeOffPeakTask;
  onPause?: (task: ZCodeOffPeakTask) => void;
  onContinue?: (task: ZCodeOffPeakTask) => void;
  onDelete?: (task: ZCodeOffPeakTask) => void;
}) {
  const { intl } = useZCodeIntl();
  const items: MenuProps["items"] = [];
  if (task.status === "queued" && onPause) {
    items.push({
      key: "pause",
      label: (
        <span className="flex items-center gap-1">
          <span className="flex size-5 items-center justify-center">
            <AutomationPauseActionIcon className="size-4" aria-hidden="true" />
          </span>
          {intl.formatMessage({ id: "offPeak.action.pause" })}
        </span>
      ),
    });
  }
  if (task.status === "paused" && onContinue) {
    items.push({
      key: "continue",
      label: (
        <span className="flex items-center gap-1">
          <span className="flex size-5 items-center justify-center">
            <AutomationContinueIcon className="size-4" aria-hidden="true" />
          </span>
          {intl.formatMessage({ id: "offPeak.action.continue" })}
        </span>
      ),
    });
  }
  if (onDelete) {
    items.push({ type: "divider" });
    items.push({
      key: "delete",
      danger: true,
      label: (
        <span className="flex items-center gap-1">
          <AutomationTrashIcon />
          {intl.formatMessage({ id: "common.delete" })}
        </span>
      ),
    });
  }
  return (
    <Dropdown
      trigger={["click"]}
      placement="bottomLeft"
      classNames={{ root: "w-[190px] min-w-[190px]" }}
      menu={{
        items,
        onClick: ({ key }) => {
          if (key === "pause") onPause?.(task);
          else if (key === "continue") onContinue?.(task);
          else if (key === "delete") onDelete?.(task);
        },
      }}
    >
      <button
        type="button"
        data-testid={TID_OFFPEAK_CARD_MENU}
        aria-label={intl.formatMessage({ id: "automations.moreActions" })}
        // antd 展开态在触发器上加 .ant-dropdown-open（替代原 data-state=open）。
        className="flex size-8 items-center justify-center rounded-lg border-0 bg-white/[0.06] text-foreground-subtle shadow-none outline-none transition-colors hover:bg-white/10 hover:text-foreground [&.ant-dropdown-open]:bg-white/10 [&.ant-dropdown-open]:text-foreground focus-visible:ring-0"
      >
        <AutomationMoreHorizontalIcon className="size-4" aria-hidden="true" />
      </button>
    </Dropdown>
  );
}
