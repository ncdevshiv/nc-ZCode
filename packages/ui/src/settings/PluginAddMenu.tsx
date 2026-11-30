import { Dropdown } from "antd";
import type { MenuProps } from "antd";
import { ChevronDown, Loader2, Plus, Sparkles } from "lucide-react";
import type { CreateTaskRequest } from "@/app-shell/types.js";
import { Button } from "@/components/ui/button.js";
import { usePluginCreator } from "@/hooks/usePluginCreator.js";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";

export function PluginAddMenu({
  onCreateTask,
  onAddMarketplace,
  testId,
}: {
  onCreateTask?: (request?: CreateTaskRequest) => void;
  onAddMarketplace: () => void;
  testId: string;
}) {
  const { intl } = useZCodeIntl();
  const creator = usePluginCreator(onCreateTask);
  const items: MenuProps["items"] = [
    {
      key: "create",
      icon: <Sparkles className="size-4" aria-hidden="true" />,
      label: intl.formatMessage({ id: "pluginCreator.create" }),
      disabled: creator.busy || !creator.available,
      "data-testid": "plugin-create-menu-item",
    },
    {
      key: "marketplace",
      icon: <Plus className="size-4" aria-hidden="true" />,
      label: intl.formatMessage({ id: "pluginCreator.addMarketplace" }),
      "data-testid": "plugin-store-add-source-menu-item",
    },
  ];
  return (
    <Dropdown
      trigger={["click"]}
      // 原 align="end" + side="bottom" → antd 右下弹出。
      placement="bottomRight"
      popupRender={(node) => <div data-testid="plugin-add-menu">{node}</div>}
      menu={{
        items,
        onClick: ({ key }) => {
          if (key === "create") void creator.create();
          else if (key === "marketplace") onAddMarketplace();
        },
      }}
    >
      <Button type="button" variant="default" data-testid={testId}>
        {creator.busy ? <Loader2 className="size-3.5 animate-spin" aria-hidden="true" /> : null}
        {intl.formatMessage({ id: "pluginCreator.add" })}
        <ChevronDown className="size-3.5" aria-hidden="true" />
      </Button>
    </Dropdown>
  );
}
