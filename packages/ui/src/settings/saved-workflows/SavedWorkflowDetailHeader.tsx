import {
  TID_WORKFLOW_DETAIL_MENU,
  TID_WORKFLOW_DETAIL_RUN,
  TID_WORKFLOW_ACTION_DELETE,
  TID_WORKFLOW_ACTION_MOVE,
  testId,
  type ZCodeSavedWorkflowEntry,
} from "@zcode/shared";
import { Button } from "@/components/ui/button.js";
import { Dropdown } from "antd";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import {
  AutomationMoreHorizontalIcon,
  AutomationRunNowIcon,
  AutomationTrashIcon,
} from "@/settings/AutomationDesignPrimitives.js";

interface SavedWorkflowDetailHeaderProps {
  name: string;
  description: string;
  entry: ZCodeSavedWorkflowEntry | undefined;
  busy: boolean;
  onRun: () => void;
  onRevise: () => void;
  onCopyPath: () => void;
  /** 作用域动作：项目档「提升为全局」（AI 概括）/ 全局档「移到项目…」；仅在传入时出现。 */
  onMove?: () => void;
  onDelete: () => void;
}

/**
 * 详情页头行：标题 + 说明 + 右上「运行」与 ⋯ 菜单。从详情页拆出以守住 max-lines（≤400）。
 */
export function SavedWorkflowDetailHeader({
  name,
  description,
  entry,
  busy,
  onRun,
  onRevise,
  onCopyPath,
  onMove,
  onDelete,
}: SavedWorkflowDetailHeaderProps) {
  const { intl } = useZCodeIntl();
  return (
    <div className="flex items-start justify-between gap-4">
      <div className="flex min-w-0 flex-col gap-1.5">
        <h1 className="text-ui-xl font-semibold text-foreground">{name}</h1>
        {description ? <p className="text-ui-base text-foreground-subtle">{description}</p> : null}
      </div>
      <div className="flex shrink-0 items-center gap-2">
        <Button
          type="button"
          size="lg"
          data-icon="inline-start"
          data-testid={TID_WORKFLOW_DETAIL_RUN}
          disabled={busy || !entry}
          onClick={onRun}
        >
          <AutomationRunNowIcon className="size-4" aria-hidden="true" />
          {intl.formatMessage({ id: "workflows.hub.detail.run" })}
        </Button>
        <Dropdown
          trigger={["click"]}
          placement="bottomRight"
          menu={{
            items: [
              {
                key: "revise",
                label: intl.formatMessage({ id: "workflows.hub.card.revise" }),
              },
              {
                key: "copy-path",
                label: intl.formatMessage({ id: "workflows.hub.card.copyPath" }),
              },
              ...(onMove
                ? [
                    {
                      key: "move",
                      label: intl.formatMessage({
                        id:
                          entry?.scope === "global"
                            ? "workflows.hub.card.moveToProject"
                            : "workflows.hub.card.promoteToGlobal",
                      }),
                      "data-testid": testId(TID_WORKFLOW_ACTION_MOVE, name),
                    },
                  ]
                : []),
              { type: "divider" as const },
              {
                key: "delete",
                danger: true,
                label: (
                  <span className="inline-flex items-center gap-2">
                    <AutomationTrashIcon />
                    {intl.formatMessage({ id: "workflows.hub.card.delete" })}
                  </span>
                ),
                "data-testid": testId(TID_WORKFLOW_ACTION_DELETE, name),
              },
            ],
            onClick: ({ key }) => {
              if (key === "revise") onRevise();
              else if (key === "copy-path") onCopyPath();
              else if (key === "move") onMove?.();
              else if (key === "delete") onDelete();
            },
          }}
        >
          <Button
            type="button"
            variant="outline"
            size="icon-lg"
            aria-label={intl.formatMessage({ id: "workflows.hub.card.menu" })}
            data-testid={TID_WORKFLOW_DETAIL_MENU}
            disabled={busy}
          >
            <AutomationMoreHorizontalIcon className="size-4" aria-hidden="true" />
          </Button>
        </Dropdown>
      </div>
    </div>
  );
}
