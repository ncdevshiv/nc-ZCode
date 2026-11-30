import { Dropdown } from "antd";
import type { MenuProps } from "antd";
import { Settings2Icon } from "lucide-react";
import { Button } from "@/components/ui/button.js";
import { Switch } from "@/components/ui/switch.js";
import type { IntlShape } from "@/ModelTrajectoryPaneParts.js";
import {
  TRAJECTORY_EXPANSION_KINDS,
  type TrajectoryExpansionCommands,
} from "@/ModelTrajectoryExpansion.js";
import type { TrajectoryVisualRole } from "@/ModelTrajectoryRoleStyles.js";

export function ModelTrajectoryExpansionMenu({
  commands,
  onToggle,
  intl,
}: {
  commands: TrajectoryExpansionCommands;
  onToggle: (kind: TrajectoryVisualRole) => void;
  intl: IntlShape;
}) {
  const label = intl.formatMessage({ id: "modelTrajectory.customExpansion" });
  // 原实现 onSelect + preventDefault 让开关菜单保持展开；antd Dropdown 仅在
  // selectable && multiple 时点击不关闭，因此映射为多选菜单，expanded 即 selected。
  const items: MenuProps["items"] = TRAJECTORY_EXPANSION_KINDS.map((kind) => ({
    key: kind,
    "data-trajectory-expansion-kind": kind,
    label: expansionKindLabel(kind, intl),
    extra: (
      <Switch
        size="sm"
        checked={commands[kind].expanded}
        className="pointer-events-none"
        aria-hidden="true"
        tabIndex={-1}
      />
    ),
  }));

  return (
    <Dropdown
      trigger={["click"]}
      placement="bottomRight"
      classNames={{ root: "w-52" }}
      menu={{
        selectable: true,
        multiple: true,
        selectedKeys: TRAJECTORY_EXPANSION_KINDS.filter((kind) => commands[kind].expanded),
        items,
        onClick: ({ key }) => onToggle(key as TrajectoryVisualRole),
      }}
    >
      <Button
        data-trajectory-custom-expansion=""
        type="button"
        variant="ghost"
        size="icon-sm"
        className="shrink-0 text-foreground"
        aria-label={label}
        title={label}
      >
        <Settings2Icon className="size-3.5" />
      </Button>
    </Dropdown>
  );
}

function expansionKindLabel(kind: TrajectoryVisualRole, intl: IntlShape): string {
  switch (kind) {
    case "system":
    case "user":
    case "assistant":
      return intl.formatMessage({ id: `modelTrajectory.role.${kind}` });
    case "reasoning":
      return intl.formatMessage({ id: "modelTrajectory.reasoning" });
    case "tool-call":
      return intl.formatMessage({ id: "modelTrajectory.toolCall" });
    case "tool-result":
      return intl.formatMessage({ id: "modelTrajectory.role.tool" });
  }
}
