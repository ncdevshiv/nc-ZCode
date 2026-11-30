import { Check, FilterX } from "lucide-react";
import { useMemo } from "react";
import type { AppUsageSnapshot } from "@zcode/shared";
import { Button } from "@/components/ui/button.js";
import { Select } from "antd";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import type { AppUsageFilterState } from "@/settings/usage-stats/appUsageFilter.js";
import { countActiveFilters, listSnapshotModels } from "@/settings/usage-stats/appUsageFilter.js";
import { resolveModelLabel } from "@/settings/usage-stats/usageStatsUiParts.js";

/**
 * App Usage 筛选栏：模型下拉 + 清除按钮。
 * 时间范围仍由现有 AppUsageRangeTabs 负责；项目筛选在协议提供 per-workspace
 * 切片前隐藏，避免展示一个假的“全部项目”。
 */
export function AppUsageFilterBar({
  snapshot,
  filter,
  onChange,
}: {
  /** 加载中/失败时可能为 null；此时筛选栏仍渲染但下拉为空。 */
  snapshot: AppUsageSnapshot | null;
  filter: AppUsageFilterState;
  onChange: (next: AppUsageFilterState) => void;
}) {
  const { intl } = useZCodeIntl();
  const models = useMemo(() => (snapshot ? listSnapshotModels(snapshot) : []), [snapshot]);
  const activeCount = countActiveFilters(filter);

  return (
    <div className="flex flex-wrap items-center gap-2">
      <Select
        size="middle"
        className="w-56 min-w-0"
        value={filter.modelId ?? "__all__"}
        onChange={(value) => onChange({ ...filter, modelId: value === "__all__" ? null : value })}
        options={[
          {
            value: "__all__",
            label: intl.formatMessage({ id: "settings.usage.filter.modelAll" }),
          },
          ...models.map((model) => {
            const modelValue = model.modelId ?? "__unknown__";
            return {
              value: modelValue,
              label: (
                <span className="flex items-center gap-2">
                  {filter.modelId === modelValue ? <Check className="size-3.5" /> : null}
                  {resolveModelLabel(intl, model.modelId)}
                </span>
              ),
            };
          }),
        ]}
      />
      {activeCount > 0 ? (
        <>
          <span className="text-ui-sm text-foreground-subtle">
            {intl.formatMessage(
              { id: "settings.usage.filter.activeCount" },
              { count: activeCount },
            )}
          </span>
          <Button
            type="button"
            variant="ghost"
            size="sm"
            className="h-8 rounded-md px-2"
            onClick={() => onChange({ modelId: null, projectKey: null })}
          >
            <FilterX className="size-3.5" />
            {intl.formatMessage({ id: "settings.usage.filter.clear" })}
          </Button>
        </>
      ) : null}
    </div>
  );
}
