// Auto fetch 目录列表：模型条目 + 置信度/上下文徽标 + 实测状态（延迟/吐字速度/失败原因）。
// 纯展示组件；目录数据、探测状态与选择状态由 RemoteModelCatalogDialog 提供。
import { memo } from "react";
import type { RemoteModelCatalogEntry } from "@zcode/services";
import { TID_MODEL_PROVIDER_AUTO_FETCH_ROW, testId } from "@zcode/shared";
import { Badge } from "@/components/ui/badge.js";
import { Checkbox } from "@/components/ui/checkbox.js";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import { StatusDot } from "@/settings/StatusDot.js";
import {
  confidenceLabelKey,
  formatContextWindow,
  formatLatencyMs,
  formatTokensPerSecond,
  type RemoteModelProbeState,
} from "./remoteModelCatalog.js";

function CatalogProbeCell({ state }: { state: RemoteModelProbeState | undefined }) {
  const { intl, locale } = useZCodeIntl();
  if (state === undefined || state.phase === "pending") {
    return (
      <span className="text-ui-sm text-foreground-subtlest">
        {intl.formatMessage({ id: "settings.modelProvider.autoFetch.probe.pending" })}
      </span>
    );
  }
  if (state.phase === "running") {
    return (
      <span className="inline-flex items-center gap-1.5 text-ui-sm text-foreground-subtle">
        <StatusDot tone="subtle" spinning />
        {intl.formatMessage({ id: "settings.modelProvider.autoFetch.probe.running" })}
      </span>
    );
  }
  const { view } = state;
  if (view.status === "failed") {
    return (
      <span
        className="inline-flex items-center gap-1.5 text-ui-sm text-destructive"
        title={view.errorText ?? undefined}
      >
        <StatusDot tone="red" />
        <span className="max-w-56 truncate">{view.errorText}</span>
      </span>
    );
  }
  const latency =
    view.latencyMs != null
      ? intl.formatMessage(
          { id: "settings.modelProvider.autoFetch.probe.latency" },
          { ms: formatLatencyMs(view.latencyMs, locale) },
        )
      : null;
  const tps =
    view.tokensPerSecond != null
      ? intl.formatMessage(
          { id: "settings.modelProvider.autoFetch.probe.tps" },
          { tps: formatTokensPerSecond(view.tokensPerSecond, locale) },
        )
      : null;
  return (
    <span className="inline-flex items-center gap-1.5 text-ui-sm text-foreground-subtle">
      <StatusDot tone="green" />
      <span className="font-mono">{latency}</span>
      {latency != null && tps != null ? <span aria-hidden="true">·</span> : null}
      <span className="font-mono">{tps}</span>
    </span>
  );
}

function CatalogModelRow({
  entry,
  probeState,
  selected,
  onToggle,
}: {
  entry: RemoteModelCatalogEntry;
  probeState: RemoteModelProbeState | undefined;
  selected: boolean;
  onToggle: (modelId: string, checked: boolean) => void;
}) {
  const { intl, locale } = useZCodeIntl();
  const contextLabel = formatContextWindow(entry.contextWindow, locale);
  return (
    <div
      data-testid={testId(TID_MODEL_PROVIDER_AUTO_FETCH_ROW, entry.modelId)}
      className="flex items-start gap-3 border-b border-border px-3 py-2 last:border-b-0"
    >
      <Checkbox
        className="mt-1"
        checked={selected}
        aria-label={entry.modelId}
        onCheckedChange={(checked) => onToggle(entry.modelId, checked === true)}
      />
      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-center gap-2">
          <span className="break-all font-mono text-ui-base text-foreground">{entry.modelId}</span>
          {entry.displayName && entry.displayName !== entry.modelId ? (
            <span className="truncate text-ui-sm text-foreground-subtle">{entry.displayName}</span>
          ) : null}
          {entry.alreadyAdded ? (
            <Badge variant="secondary">
              {intl.formatMessage({ id: "settings.modelProvider.autoFetch.alreadyAdded" })}
            </Badge>
          ) : null}
        </div>
        <div className="mt-1 flex flex-wrap items-center gap-1.5">
          <Badge variant="outline">
            {intl.formatMessage({ id: confidenceLabelKey(entry.confidence) })}
          </Badge>
          {contextLabel ? (
            <Badge variant="ghost">
              {intl.formatMessage(
                { id: "settings.modelProvider.autoFetch.contextWindow" },
                { context: contextLabel },
              )}
            </Badge>
          ) : null}
          {entry.supportsToolCall === true ? (
            <Badge variant="ghost">
              {intl.formatMessage({ id: "settings.modelProvider.autoFetch.toolCall" })}
            </Badge>
          ) : null}
          {entry.reasoningLevels && entry.reasoningLevels.length > 0 ? (
            <Badge variant="ghost">
              {intl.formatMessage({ id: "settings.modelProvider.autoFetch.reasoning" })}
            </Badge>
          ) : null}
          {entry.contextLengthSource || entry.maxOutputSource ? (
            <span className="font-mono text-ui-2xs text-foreground-subtlest" title="context/output provenance">
              {entry.contextLengthSource ?? entry.maxOutputSource}
            </span>
          ) : null}
          {entry.pricing?.inputCostPerMtok !== undefined || entry.pricing?.outputCostPerMtok !== undefined ? (
            <span className="font-mono text-ui-2xs text-foreground-subtlest" title="USD per 1M tokens (in/out)">
              ${entry.pricing?.inputCostPerMtok ?? 0}/${entry.pricing?.outputCostPerMtok ?? 0}/M
            </span>
          ) : null}
          {entry.thinking?.supported ? (
            <span className="font-mono text-ui-2xs text-foreground-subtlest" title="thinking efforts">
              {entry.thinking.efforts?.join("/") ?? "thinking"}
            </span>
          ) : null}
          {entry.providerPrefix ? (
            <span className="font-mono text-ui-2xs text-foreground-subtlest" title="provider prefix">
              {entry.providerPrefix}:
            </span>
          ) : null}
        </div>
      </div>
      <div className="shrink-0 pt-0.5 text-right">
        <CatalogProbeCell state={probeState} />
      </div>
    </div>
  );
}

export const RemoteModelCatalogList = memo(function RemoteModelCatalogList({
  entries,
  probeStates,
  selectedIds,
  onToggle,
}: {
  entries: readonly RemoteModelCatalogEntry[];
  probeStates: ReadonlyMap<string, RemoteModelProbeState>;
  selectedIds: ReadonlySet<string>;
  onToggle: (modelId: string, checked: boolean) => void;
}) {
  return (
    <div className="overflow-hidden rounded-lg border border-border">
      {entries.map((entry) => (
        <CatalogModelRow
          key={entry.modelId}
          entry={entry}
          probeState={probeStates.get(entry.modelId)}
          selected={selectedIds.has(entry.modelId)}
          onToggle={onToggle}
        />
      ))}
    </div>
  );
});
