import { useEffect, useState } from "react";
import {
  TID_WORKFLOW_MOVE_DIALOG,
  TID_WORKFLOW_MOVE_DIALOG_SUBMIT,
  TID_WORKFLOW_MOVE_DIALOG_TARGET,
} from "@zcode/shared";
import { Modal } from "antd";
import { Button } from "@/components/ui/button.js";
import { Select } from "antd";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import {
  findAutomationWorkspaceOptionByKey,
  reconcileAutomationWorkspaceSelectionKey,
  resolveAutomationWorkspaceSelectionKey,
  type AutomationWorkspaceOption,
} from "@/settings/automationWorkspaceOptions.js";

interface SavedWorkflowMoveDialogProps {
  open: boolean;
  /** 被移动的工作流名（用作对话描述）；null 时不渲染标题上下文。 */
  entryName: string | null;
  /** 目标项目候选（「移到项目…」的落点，同「运行于」候选）。 */
  targets: readonly AutomationWorkspaceOption[];
  defaultTargetKey?: string | null;
  busy?: boolean;
  onOpenChange: (open: boolean) => void;
  onSubmit: (target: AutomationWorkspaceOption) => void;
}

/**
 * 「移到项目」窗：全局工作流搬回某个本地项目。
 * 一个项目选择器 + 提交；没有本地项目时禁用提交并提示。结构 / 样式沿用实参窗。
 */
export function SavedWorkflowMoveDialog({
  open,
  entryName,
  targets,
  defaultTargetKey,
  busy = false,
  onOpenChange,
  onSubmit,
}: SavedWorkflowMoveDialogProps) {
  const { intl } = useZCodeIntl();
  const [targetKey, setTargetKey] = useState<string | null>(null);

  // 候选变化时保留仍有效的选择，否则回落到默认项目、首个候选或 null。
  useEffect(() => {
    const defaultOption = defaultTargetKey
      ? findAutomationWorkspaceOptionByKey(targets, defaultTargetKey)
      : undefined;
    setTargetKey((current) =>
      reconcileAutomationWorkspaceSelectionKey(targets, current, defaultOption),
    );
  }, [targets, defaultTargetKey]);

  const noTargets = targets.length === 0;

  const handleSubmit = () => {
    if (noTargets || busy) return;
    const target = findAutomationWorkspaceOptionByKey(targets, targetKey);
    if (!target) return;
    onSubmit(target);
  };

  return (
    <Modal
      open={open}
      onCancel={() => onOpenChange(false)}
      title={intl.formatMessage({ id: "workflows.hub.moveDialog.title" })}
      width={480}
      destroyOnHidden
      bodyProps={{ "data-testid": TID_WORKFLOW_MOVE_DIALOG }}
      footer={
        <div className="flex justify-end gap-2">
          <Button type="button" variant="outline" size="lg" onClick={() => onOpenChange(false)}>
            {intl.formatMessage({ id: "workflows.hub.launch.cancel" })}
          </Button>
          <Button
            type="submit"
            form="workflow-move-form"
            size="lg"
            data-testid={TID_WORKFLOW_MOVE_DIALOG_SUBMIT}
            disabled={noTargets || busy}
          >
            {intl.formatMessage({ id: "workflows.hub.moveDialog.submit" })}
          </Button>
        </div>
      }
    >
      {entryName ? (
        <p className="mb-4 text-ui-base text-foreground-subtle">
          {intl.formatMessage({ id: "workflows.hub.launch.title" }, { name: entryName })}
        </p>
      ) : null}
      <form
        id="workflow-move-form"
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault();
          handleSubmit();
        }}
      >
        <div className="flex flex-col gap-1.5">
          <span className="text-ui-base font-medium text-foreground">
            {intl.formatMessage({ id: "workflows.hub.detail.projectColumn" })}
          </span>
          {noTargets ? (
            <p className="text-ui-sm text-foreground-subtle">
              {intl.formatMessage({ id: "workflows.hub.moveDialog.noLocalProject" })}
            </p>
          ) : (
            <Select
              data-testid={TID_WORKFLOW_MOVE_DIALOG_TARGET}
              value={targetKey ?? undefined}
              onChange={setTargetKey}
              options={targets.map((option) => {
                const key = resolveAutomationWorkspaceSelectionKey(option);
                return { value: key, label: option.label };
              })}
            />
          )}
        </div>
      </form>
    </Modal>
  );
}
