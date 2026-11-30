import { useMemo, useState } from "react";
import { ArrowDown, ArrowUp } from "lucide-react";
import type { AppUsageModelUsage } from "@zcode/shared";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import {
  type AppUsageSortDirection,
  type AppUsageSortKey,
  sortModels,
} from "@/settings/usage-stats/appUsageFilter.js";
import {
  formatCompactTokenUsage,
  formatPercent,
  resolveModelLabel,
} from "@/settings/usage-stats/usageStatsUiParts.js";

const COLUMNS: ReadonlyArray<{
  key: AppUsageSortKey | "share";
  labelId: string;
  sortable: boolean;
  align: "left" | "right";
}> = [
  { key: "modelId", labelId: "settings.usage.table.model", sortable: true, align: "left" },
  { key: "inputTokens", labelId: "settings.usage.table.inputTokens", sortable: true, align: "right" },
  { key: "outputTokens", labelId: "settings.usage.table.outputTokens", sortable: true, align: "right" },
  { key: "totalTokens", labelId: "settings.usage.table.totalTokens", sortable: true, align: "right" },
  { key: "requestCount", labelId: "settings.usage.table.requests", sortable: true, align: "right" },
  { key: "share", labelId: "settings.usage.table.share", sortable: false, align: "right" },
];

/** Sortable per-model token table — answers "which model used how many tokens" precisely. */
export function AppUsageModelTable({ models }: { models: readonly AppUsageModelUsage[] }) {
  const { intl, locale } = useZCodeIntl();
  const [sortKey, setSortKey] = useState<AppUsageSortKey>("totalTokens");
  const [direction, setDirection] = useState<AppUsageSortDirection>("desc");
  const sorted = useMemo(() => sortModels(models, sortKey, direction), [models, sortKey, direction]);

  function toggleSort(key: AppUsageSortKey): void {
    if (key === sortKey) {
      setDirection((current) => (current === "asc" ? "desc" : "asc"));
    } else {
      setSortKey(key);
      setDirection(key === "modelId" ? "asc" : "desc");
    }
  }

  if (models.length === 0) {
    return (
      <div className="rounded-xl border border-dashed border-border px-4 py-8 text-center text-ui-base text-foreground-subtle">
        {intl.formatMessage({ id: "settings.usage.table.empty" })}
      </div>
    );
  }

  return (
    <section className="overflow-hidden rounded-xl border border-border">
      <div className="overflow-x-auto">
        <table className="w-full border-collapse text-ui-base">
          <thead>
            <tr className="bg-surface text-foreground-subtle">
              {COLUMNS.map((column) => {
                const sortableKey = column.sortable ? (column.key as AppUsageSortKey) : null;
                const active = sortableKey !== null && sortKey === sortableKey;
                return (
                  <th
                    key={column.key}
                    scope="col"
                    aria-sort={active ? (direction === "asc" ? "ascending" : "descending") : undefined}
                    className={`whitespace-nowrap border-b border-border px-3 py-2 font-medium ${
                      column.align === "right" ? "text-right" : "text-left"
                    }`}
                  >
                    {sortableKey !== null ? (
                      <button
                        type="button"
                        className="inline-flex items-center gap-1 hover:text-foreground"
                        onClick={() => toggleSort(sortableKey)}
                      >
                        {intl.formatMessage({ id: column.labelId })}
                        {active ? (
                          direction === "asc" ? (
                            <ArrowUp className="size-3" aria-hidden="true" />
                          ) : (
                            <ArrowDown className="size-3" aria-hidden="true" />
                          )
                        ) : null}
                      </button>
                    ) : (
                      intl.formatMessage({ id: column.labelId })
                    )}
                  </th>
                );
              })}
            </tr>
          </thead>
          <tbody>
            {sorted.map((model, index) => (
              <tr key={`${model.modelId ?? "__unknown__"}-${index}`} className="border-b border-border last:border-b-0">
                <td className="max-w-64 truncate px-3 py-2 font-mono text-foreground" title={model.modelId ?? undefined}>
                  {resolveModelLabel(intl, model.modelId)}
                </td>
                <td className="px-3 py-2 text-right font-mono tabular-nums">
                  {formatCompactTokenUsage(locale, model.inputTokens)}
                </td>
                <td className="px-3 py-2 text-right font-mono tabular-nums">
                  {formatCompactTokenUsage(locale, model.outputTokens)}
                </td>
                <td className="px-3 py-2 text-right font-mono tabular-nums text-foreground">
                  {formatCompactTokenUsage(locale, model.totalTokens)}
                </td>
                <td className="px-3 py-2 text-right font-mono tabular-nums">
                  {formatCompactTokenUsage(locale, model.requestCount)}
                </td>
                <td className="px-3 py-2 text-right font-mono tabular-nums text-foreground-subtle">
                  {formatPercent(locale, model.share)}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </section>
  );
}
