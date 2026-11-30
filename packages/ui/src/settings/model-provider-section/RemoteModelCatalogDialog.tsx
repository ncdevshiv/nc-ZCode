// Auto fetch 弹窗：拉取端点 /models 目录 → 勾选 → 并发实测（延迟/吐字速度）→ 批量导入/移除。
// 状态机与旧版远端资源同步弹窗同构；写路径走 provider-settings 通道的
// addRemoteModels / deletePersonalModels（与单模型编辑同一 store 变更，见 specs/model-catalog-and-tps.md）。
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { CloudDownload, Loader2, RefreshCw, Trash2 } from "lucide-react";
import { normalizeUnknownError } from "@zcode/shared";
import { TID_MODEL_PROVIDER_AUTO_FETCH_DIALOG } from "@zcode/shared";
import type { RemoteModelCatalogEntry } from "@zcode/services";
import { Button } from "@/components/ui/button.js";
import { Modal } from "antd";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import { useServices } from "@/hooks/useServices.js";
import {
  PROBE_CONCURRENCY,
  mapWithConcurrency,
  probeStateFromSettled,
  splitCatalogSelection,
  toProbeView,
  type RemoteModelProbeState,
} from "./remoteModelCatalog.js";
import { RemoteModelCatalogList } from "./RemoteModelCatalogList.js";

type Step = "loading" | "selection" | "applying";

interface RemoteModelCatalogDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  providerId: string;
  providerName?: string;
  /** 批量导入目录条目；由 useModelProviders 提交返回的权威 View。 */
  onAddModels: (modelIds: readonly string[]) => Promise<unknown> | void;
  /** 批量移除已添加模型；由 useModelProviders 提交返回的权威 View。 */
  onRemoveModels: (modelIds: readonly string[]) => Promise<unknown> | void;
}

function BulkSelectionCheckbox({
  selectedCount,
  totalCount,
  onSelectAll,
  onClearAll,
}: {
  selectedCount: number;
  totalCount: number;
  onSelectAll: () => void;
  onClearAll: () => void;
}) {
  const { intl } = useZCodeIntl();
  const inputRef = useRef<HTMLInputElement>(null);
  const disabled = totalCount === 0;
  const checked = totalCount > 0 && selectedCount >= totalCount;
  const indeterminate = totalCount > 0 && selectedCount > 0 && selectedCount < totalCount;
  useEffect(() => {
    if (inputRef.current) {
      inputRef.current.indeterminate = indeterminate;
    }
  }, [indeterminate]);
  return (
    <label
      className={`inline-flex h-6 items-center gap-2 rounded-md px-1 text-ui-base text-foreground-subtle transition-colors ${
        disabled ? "opacity-50" : "cursor-pointer hover:text-foreground"
      }`}
    >
      <input
        ref={inputRef}
        type="checkbox"
        className="size-4"
        checked={checked}
        disabled={disabled}
        aria-checked={indeterminate ? "mixed" : checked ? "true" : "false"}
        onChange={(event) => (event.currentTarget.checked ? onSelectAll() : onClearAll())}
      />
      <span>{intl.formatMessage({ id: "settings.modelProvider.autoFetch.selectAll" })}</span>
    </label>
  );
}

export function RemoteModelCatalogDialog({
  open,
  onOpenChange,
  providerId,
  providerName,
  onAddModels,
  onRemoveModels,
}: RemoteModelCatalogDialogProps) {
  const { intl } = useZCodeIntl();
  const { providerSettingsService } = useServices();
  const [step, setStep] = useState<Step>("loading");
  const [entries, setEntries] = useState<readonly RemoteModelCatalogEntry[]>([]);
  const [baseUrl, setBaseUrl] = useState<string | null>(null);
  const [probeStates, setProbeStates] = useState<Map<string, RemoteModelProbeState>>(new Map());
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [error, setError] = useState<string | null>(null);
  const [syncSummary, setSyncSummary] = useState<string | null>(null);
  const [refetchToken, setRefetchToken] = useState(0);
  const [applying, setApplying] = useState(false);
  const applyInFlightRef = useRef(false);

  useEffect(() => {
    if (!open) {
      return;
    }
    let cancelled = false;
    setStep("loading");
    setEntries([]);
    setBaseUrl(null);
    setProbeStates(new Map());
    setSelectedIds(new Set());
    setError(null);
    setApplying(false);
    applyInFlightRef.current = false;

    void (async () => {
      try {
        const catalog = await providerSettingsService.listRemoteModels({
          providerId,
          // 手动 Refetch 时绕过 host 侧 TTL 缓存；首次打开走缓存（TTL 内不重复打上游）。
          ...(refetchToken > 0 ? { force: true } : {}),
        });
        if (cancelled) return;
        setEntries(catalog.models);
        setBaseUrl(catalog.baseUrl);
        setStep("selection");
        // 目录就绪后立即并发实测（上限 PROBE_CONCURRENCY，超时/失败在 host 侧封顶）；
        // 结果按完成顺序落盘，失败是产品事实，原样展示在对应行。
        await mapWithConcurrency(
          catalog.models,
          PROBE_CONCURRENCY,
          async (entry: RemoteModelCatalogEntry) => {
            // 修复说明：探测状态机有 "running" 相位（probingCount 头部指示器依赖它），
            // 但此前循环从不过渡到 running，指示器永远是 0。进入探测前先置 running。
            if (!cancelled) {
              setProbeStates((current) => {
                const next = new Map(current);
                next.set(entry.modelId, { phase: "running" });
                return next;
              });
            }
            try {
              const result = await providerSettingsService.probeRemoteModel({
                providerId,
                modelId: entry.modelId,
              });
              if (!cancelled) {
                setProbeStates((current) => {
                  const next = new Map(current);
                  next.set(entry.modelId, { phase: "done", view: toProbeView(result) });
                  return next;
                });
              }
              return result;
            } catch (probeError) {
              if (!cancelled) {
                setProbeStates((current) => {
                  const next = new Map(current);
                  next.set(entry.modelId, probeStateFromSettled({ ok: false, error: probeError }));
                  return next;
                });
              }
              throw probeError;
            }
          },
        );
      } catch (loadError) {
        if (cancelled) return;
        setError(normalizeUnknownError(loadError).message);
        setStep("selection");
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [open, providerId, providerSettingsService, refetchToken]);

  const selection = useMemo(
    () => splitCatalogSelection(entries, selectedIds),
    [entries, selectedIds],
  );
  const probingCount = useMemo(
    () => [...probeStates.values()].filter((state) => state.phase === "running").length,
    [probeStates],
  );

  const handleOpenChange = useCallback(
    (nextOpen: boolean) => {
      // 提交中的批量变更不能被关闭打断：旧请求结束时会把新一代目录写回。
      if (!nextOpen && applyInFlightRef.current) {
        return;
      }
      onOpenChange(nextOpen);
    },
    [onOpenChange],
  );

  const toggleModel = useCallback((modelId: string, checked: boolean) => {
    setSelectedIds((current) => {
      const next = new Set(current);
      if (checked) {
        next.add(modelId);
      } else {
        next.delete(modelId);
      }
      return next;
    });
  }, []);

  const applySelection = useCallback(async () => {
    if (applyInFlightRef.current) return;
    const { toAdd, toRemove } = splitCatalogSelection(entries, selectedIds);
    if (toAdd.length === 0 && toRemove.length === 0) return;
    applyInFlightRef.current = true;
    setApplying(true);
    setError(null);
    try {
      if (toRemove.length > 0) {
        await onRemoveModels(toRemove);
      }
      if (toAdd.length > 0) {
        await onAddModels(toAdd);
      }
      // 变更已提交（权威 View 由 hook 层 commit）；重拉目录刷新 alreadyAdded/enabled 标记。
      // force=false 走 host 侧 TTL 缓存，mark_existing 始终按最新 snapshot 重算。
      const catalog = await providerSettingsService.listRemoteModels({ providerId });
      setEntries(catalog.models);
      setBaseUrl(catalog.baseUrl);
      setSelectedIds(new Set());
      setProbeStates((current) => {
        const next = new Map(current);
        for (const entry of catalog.models) {
          if (!next.has(entry.modelId)) {
            next.set(entry.modelId, { phase: "pending" });
          }
        }
        return next;
      });
    } catch (applyError) {
      setError(normalizeUnknownError(applyError).message);
    } finally {
      applyInFlightRef.current = false;
      setApplying(false);
    }
  }, [entries, onAddModels, onRemoveModels, providerId, providerSettingsService, selectedIds]);

  const stepLabel =
    step === "loading"
      ? intl.formatMessage({ id: "settings.modelProvider.autoFetch.loading" })
      : null;

  const syncAll = useCallback(async () => {
    if (applyInFlightRef.current) return;
    applyInFlightRef.current = true;
    setApplying(true);
    setError(null);
    try {
      // Authoritative View is committed via the provider-settings onDidChange subscription.
      const result = await providerSettingsService.syncRemoteModels({ providerId });
      const catalog = await providerSettingsService.listRemoteModels({ providerId, force: true });
      setEntries(catalog.models);
      setBaseUrl(catalog.baseUrl);
      setSelectedIds(new Set());
      setSyncSummary(
        intl.formatMessage(
          { id: "settings.modelProvider.autoFetch.syncSummary" },
          {
            added: String(result.added),
            updated: String(result.updated),
            removed: String(result.removed),
          },
        ),
      );
    } catch (syncError) {
      setError(normalizeUnknownError(syncError).message);
    } finally {
      applyInFlightRef.current = false;
      setApplying(false);
    }
  }, [providerId, providerSettingsService]);

  return (
    <Modal
      open={open}
      // 关闭同样要走 handleOpenChange：提交中的批量变更不能被 ESC/遮罩打断。
      onCancel={() => handleOpenChange(false)}
      title={
        <span className="truncate">
          {intl.formatMessage({ id: "settings.modelProvider.autoFetch.title" })}
          {providerName ? <span className="text-foreground-subtle"> · {providerName}</span> : null}
        </span>
      }
      width="min(42rem, calc(100vw - 2rem))"
      footer={null}
      destroyOnHidden
      classNames={{ title: "truncate" }}
      bodyProps={{
        "data-testid": TID_MODEL_PROVIDER_AUTO_FETCH_DIALOG,
        "data-no-model-drag": "true",
      }}
      styles={{
        body: {
          // 原 DialogContent 固定 h-[min(720px,100dvh-2rem)] flex 列：标题区 + 滚动目录 +
          // 底部操作条。减去 antd 标题栏后让 body 维持近似总高。
          height: "min(620px, calc(100dvh - 10rem))",
          display: "flex",
          flexDirection: "column",
          overflow: "hidden",
        },
      }}
    >
      <div className="flex flex-wrap items-center gap-2 text-ui-sm text-foreground-subtle">
        {baseUrl ? <span className="break-all font-mono">{baseUrl}</span> : null}
        {probingCount > 0 ? (
          <span className="inline-flex items-center gap-1.5">
            <Loader2 className="size-3 animate-spin" aria-hidden="true" />
            {intl.formatMessage(
              { id: "settings.modelProvider.autoFetch.probing" },
              { count: String(probingCount) },
            )}
          </span>
        ) : null}
      </div>

      <div className="mt-3 min-h-0 flex-1 overflow-y-auto">
        {error ? (
          <div className="mb-3 rounded-lg border border-destructive/40 bg-surface px-3 py-2 text-ui-base text-destructive">
            {error}
          </div>
        ) : null}
        {syncSummary ? (
          <div
            className="mb-3 rounded-lg border border-border bg-surface px-3 py-2 text-ui-base text-foreground-subtle"
            role="status"
          >
            {syncSummary}
          </div>
        ) : null}
        {stepLabel ? (
          <div className="flex items-center gap-2 rounded-lg border border-border bg-surface px-3 py-3 text-ui-base text-foreground-subtle">
            <Loader2 className="size-3.5 animate-spin" aria-hidden="true" />
            {stepLabel}
          </div>
        ) : null}
        {step !== "loading" && entries.length === 0 && !error ? (
          <div className="flex items-center gap-2 rounded-lg border border-dashed border-border px-3 py-3 text-ui-base text-foreground-subtle">
            {intl.formatMessage({ id: "settings.modelProvider.autoFetch.empty" })}
          </div>
        ) : null}
        {step !== "loading" && entries.length > 0 ? (
          <RemoteModelCatalogList
            entries={entries}
            probeStates={probeStates}
            selectedIds={selectedIds}
            onToggle={toggleModel}
          />
        ) : null}
      </div>

      <div className="flex flex-col gap-2 border-t border-border pt-3 sm:flex-row sm:items-center sm:justify-between">
        <div className="flex flex-wrap items-center gap-3">
          <div className="text-ui-base text-foreground-subtle">
            {intl.formatMessage(
              { id: "settings.modelProvider.autoFetch.selectionCount" },
              { selected: String(selectedIds.size), total: String(entries.length) },
            )}
          </div>
          {step === "selection" && entries.length > 0 ? (
            <BulkSelectionCheckbox
              selectedCount={selectedIds.size}
              totalCount={entries.length}
              onSelectAll={() => setSelectedIds(new Set(entries.map((entry) => entry.modelId)))}
              onClearAll={() => setSelectedIds(new Set())}
            />
          ) : null}
        </div>
        <div className="flex flex-wrap items-center justify-end gap-2">
          <Button
            type="button"
            variant="secondary"
            size="sm"
            disabled={step !== "selection" || applying}
            onClick={() => void syncAll()}
          >
            <RefreshCw className="size-3.5" aria-hidden="true" />
            {intl.formatMessage({ id: "settings.modelProvider.autoFetch.syncAll" })}
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="sm"
            disabled={step !== "selection" || applying}
            onClick={() => setRefetchToken((token) => token + 1)}
          >
            <RefreshCw className="size-3.5" aria-hidden="true" />
            {intl.formatMessage({ id: "settings.modelProvider.autoFetch.refetch" })}
          </Button>
          {selection.toRemove.length > 0 ? (
            <Button
              type="button"
              variant="destructive"
              size="sm"
              disabled={applying}
              onClick={() => void applySelection()}
            >
              <Trash2 className="size-3.5" aria-hidden="true" />
              {intl.formatMessage({ id: "settings.modelProvider.autoFetch.removeSelected" })}
              {` (${selection.toRemove.length})`}
            </Button>
          ) : null}
          <Button
            type="button"
            size="sm"
            disabled={step !== "selection" || applying || selection.toAdd.length === 0}
            onClick={() => void applySelection()}
          >
            {applying ? <Loader2 className="size-3.5 animate-spin" aria-hidden="true" /> : null}
            <CloudDownload className="size-3.5" aria-hidden="true" />
            {intl.formatMessage({ id: "settings.modelProvider.autoFetch.addSelected" })}
            {selection.toAdd.length > 0 ? ` (${selection.toAdd.length})` : ""}
          </Button>
        </div>
      </div>
    </Modal>
  );
}
