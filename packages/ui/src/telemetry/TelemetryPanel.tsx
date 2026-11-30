/**
 * TelemetryPanel —— host span 链与实时告警面板（plan W4-rest）。
 *
 * 面向诊断：展示最近的 RPC/工具 span（点击→结果链，可选 traceId 过滤）、
 * 失败/慢调用告警与丢弃计数。纯展示 + 轮询 hook，不写任何 host 状态。
 */
import { useMemo, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  CircleSlash,
  Loader2,
  RefreshCw,
  Timer,
} from "lucide-react";
import type {
  V4TelemetryAlert,
  V4TelemetrySpan,
} from "@zcode/shared/zcode-protocol-v4";
import { Button } from "@/components/ui/button.js";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import { useTelemetrySpans } from "@/telemetry/useTelemetrySpans.js";

function formatDuration(ms: number): string {
  if (ms < 1_000) return `${ms} ms`;
  if (ms < 60_000) return `${(ms / 1_000).toFixed(ms < 10_000 ? 2 : 1)} s`;
  const minutes = Math.floor(ms / 60_000);
  const seconds = Math.round((ms % 60_000) / 1_000);
  return `${minutes}m ${seconds}s`;
}

function formatClock(atMs: number): string {
  const date = new Date(atMs);
  if (Number.isNaN(date.getTime())) return String(atMs);
  return date.toLocaleTimeString([], { hour12: false });
}

function OutcomeIcon({ outcome }: { outcome: V4TelemetrySpan["outcome"] }) {
  if (outcome === "error") {
    return (
      <AlertTriangle
        className="size-3.5 shrink-0 text-destructive"
        aria-hidden="true"
      />
    );
  }
  if (outcome === "cancelled") {
    return (
      <CircleSlash
        className="size-3.5 shrink-0 text-foreground-subtle"
        aria-hidden="true"
      />
    );
  }
  return (
    <CheckCircle2
      className="size-3.5 shrink-0 text-emerald-500"
      aria-hidden="true"
    />
  );
}

function SpanRow({
  span,
  maxDurationMs,
}: {
  span: V4TelemetrySpan;
  maxDurationMs: number;
}) {
  const { intl } = useZCodeIntl();
  // 水位条宽度按 ring 内最大时长归一化；0 时长也给最小可见宽度。
  const widthPct =
    maxDurationMs > 0
      ? Math.max(4, Math.round((span.durationMs / maxDurationMs) * 100))
      : 4;
  return (
    <li className="grid grid-cols-[auto_minmax(0,1fr)_auto] items-center gap-2 px-3 py-1.5 text-ui-sm">
      <OutcomeIcon outcome={span.outcome} />
      <div className="min-w-0">
        <div className="flex min-w-0 items-center gap-2">
          <span
            className={`truncate font-mono text-ui-xs ${
              span.kind === "tool"
                ? "text-foreground-subtle"
                : "text-foreground"
            }`}
            title={span.name}
          >
            {span.name}
          </span>
          {span.error ? (
            <span
              className="truncate text-ui-xs text-destructive"
              title={span.error}
            >
              {span.error}
            </span>
          ) : null}
        </div>
        <div className="mt-0.5 h-1 w-full overflow-hidden rounded-full bg-surface-hover">
          <div
            className={`h-full rounded-full ${
              span.outcome === "error"
                ? "bg-destructive/70"
                : span.outcome === "cancelled"
                  ? "bg-foreground-subtle/50"
                  : "bg-emerald-500/60"
            }`}
            style={{ width: `${widthPct}%` }}
          />
        </div>
      </div>
      <div className="shrink-0 text-right text-ui-xs text-foreground-subtle">
        <div className="font-mono">{formatDuration(span.durationMs)}</div>
        <div>{formatClock(span.startedAtMs)}</div>
        <div className="sr-only">
          {intl.formatMessage(
            { id: "telemetry.span.traceId" },
            { traceId: span.traceId },
          )}
        </div>
      </div>
    </li>
  );
}

function AlertRow({ alert }: { alert: V4TelemetryAlert }) {
  return (
    <li className="flex items-start gap-2 px-3 py-1.5 text-ui-sm">
      {alert.severity === "error" ? (
        <AlertTriangle
          className="mt-0.5 size-3.5 shrink-0 text-destructive"
          aria-hidden="true"
        />
      ) : (
        <Timer
          className="mt-0.5 size-3.5 shrink-0 text-amber-500"
          aria-hidden="true"
        />
      )}
      <div className="min-w-0 flex-1">
        <div className="flex min-w-0 items-center gap-2">
          <span
            className="truncate font-mono text-ui-xs text-foreground"
            title={alert.name}
          >
            {alert.name}
          </span>
          <span
            className={`shrink-0 rounded-md px-1.5 py-0.5 text-ui-xs font-medium ${
              alert.severity === "error"
                ? "bg-destructive/10 text-destructive"
                : "bg-amber-500/10 text-amber-600"
            }`}
          >
            {alert.severity}
          </span>
        </div>
        <div className="mt-0.5 break-words text-ui-xs text-foreground-subtle">
          {alert.message}
        </div>
      </div>
      <div className="shrink-0 text-right text-ui-xs text-foreground-subtle">
        <div className="font-mono">{formatDuration(alert.durationMs)}</div>
        <div>{formatClock(alert.atMs)}</div>
      </div>
    </li>
  );
}

export function TelemetryPanel() {
  const { intl } = useZCodeIntl();
  const [traceFilter, setTraceFilter] = useState("");
  const [traceInput, setTraceInput] = useState("");
  const { data, loading, error, refresh } = useTelemetrySpans({
    traceId: traceFilter || null,
  });

  const maxDurationMs = useMemo(
    () =>
      data?.spans.reduce((max, span) => Math.max(max, span.durationMs), 0) ?? 0,
    [data?.spans],
  );

  const applyTraceFilter = () => {
    setTraceFilter(traceInput.trim());
  };

  return (
    <div className="space-y-4" data-testid="telemetry-panel">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h3 className="text-ui-base font-medium text-foreground">
            {intl.formatMessage({ id: "telemetry.title" })}
          </h3>
          <p className="mt-0.5 text-ui-sm text-foreground-subtle">
            {intl.formatMessage({ id: "telemetry.description" })}
          </p>
        </div>
        <div className="flex items-center gap-2">
          <input
            type="text"
            value={traceInput}
            onChange={(event) => setTraceInput(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                event.preventDefault();
                applyTraceFilter();
              }
            }}
            placeholder={intl.formatMessage({
              id: "telemetry.traceFilterPlaceholder",
            })}
            className="h-8 w-56 rounded-lg border border-border bg-surface px-2 font-mono text-ui-xs text-foreground placeholder:text-foreground-subtlest focus:outline-none focus-visible:ring-2 focus-visible:ring-input-border-focused"
            aria-label={intl.formatMessage({
              id: "telemetry.traceFilterLabel",
            })}
          />
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={applyTraceFilter}
          >
            {intl.formatMessage({ id: "telemetry.traceFilterApply" })}
          </Button>
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={() => void refresh()}
            aria-label={intl.formatMessage({ id: "telemetry.refresh" })}
          >
            <RefreshCw
              className={`size-3.5 ${loading ? "animate-spin" : ""}`}
              aria-hidden="true"
            />
            {intl.formatMessage({ id: "telemetry.refresh" })}
          </Button>
        </div>
      </div>

      {error ? (
        <div className="rounded-lg border border-destructive/40 bg-destructive/5 px-3 py-2 text-ui-sm text-destructive">
          {intl.formatMessage({ id: "telemetry.error" }, { error })}
        </div>
      ) : null}

      {!data && loading ? (
        <div className="flex items-center gap-2 rounded-lg border border-border bg-surface px-3 py-3 text-ui-sm text-foreground-subtle">
          <Loader2 className="size-3.5 animate-spin" aria-hidden="true" />
          {intl.formatMessage({ id: "telemetry.loading" })}
        </div>
      ) : null}

      {data ? (
        <>
          <div className="flex flex-wrap items-center gap-x-4 gap-y-1 text-ui-xs text-foreground-subtle">
            <span>
              {intl.formatMessage(
                { id: "telemetry.count" },
                { count: data.count },
              )}
            </span>
            <span>
              {intl.formatMessage(
                { id: "telemetry.dropped" },
                { dropped: data.dropped },
              )}
            </span>
            <span>
              {intl.formatMessage(
                { id: "telemetry.alertsDropped" },
                { dropped: data.alertsDropped + data.alertRingDropped },
              )}
            </span>
            <span
              className={`inline-flex items-center gap-1.5 ${
                data.enabled ? "text-emerald-600" : "text-foreground-subtle"
              }`}
            >
              <span
                className={`inline-block size-1.5 rounded-full ${
                  data.enabled ? "bg-emerald-500" : "bg-foreground-subtlest"
                }`}
                aria-hidden="true"
              />
              {intl.formatMessage({
                id: data.enabled ? "telemetry.enabled" : "telemetry.disabled",
              })}
            </span>
          </div>

          <section className="overflow-hidden rounded-xl border border-border bg-surface">
            <h4 className="border-b border-border px-3 py-2 text-ui-sm font-medium text-foreground">
              {intl.formatMessage({ id: "telemetry.spansTitle" })}
            </h4>
            {data.spans.length === 0 ? (
              <p className="px-3 py-3 text-ui-sm text-foreground-subtle">
                {intl.formatMessage({ id: "telemetry.spansEmpty" })}
              </p>
            ) : (
              <ul className="divide-y divide-border/60">
                {data.spans
                  .slice()
                  .reverse()
                  .map((span) => (
                    <SpanRow
                      key={span.id}
                      span={span}
                      maxDurationMs={maxDurationMs}
                    />
                  ))}
              </ul>
            )}
          </section>

          <section className="overflow-hidden rounded-xl border border-border bg-surface">
            <h4 className="border-b border-border px-3 py-2 text-ui-sm font-medium text-foreground">
              {intl.formatMessage({ id: "telemetry.alertsTitle" })}
            </h4>
            {data.alerts.length === 0 ? (
              <p className="px-3 py-3 text-ui-sm text-foreground-subtle">
                {intl.formatMessage({ id: "telemetry.alertsEmpty" })}
              </p>
            ) : (
              <ul className="divide-y divide-border/60">
                {data.alerts
                  .slice()
                  .reverse()
                  .map((alert, index) => (
                    <AlertRow key={`${alert.atMs}-${index}`} alert={alert} />
                  ))}
              </ul>
            )}
          </section>
        </>
      ) : null}
    </div>
  );
}
