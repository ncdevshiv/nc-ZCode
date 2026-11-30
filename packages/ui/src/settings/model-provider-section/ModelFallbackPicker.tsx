"use client";

import { useCallback, useEffect, useMemo, useState } from "react";
import { modelSelectionSchema, type ModelSelection } from "@zcode/shared/model-selection";
import type { IModelSelectionService, ModelSelectionView } from "@zcode/services";
import { Select } from "antd";
import type { useZCodeIntl } from "@/i18n/IntlProvider.js";

/**
 * 兜底模型选择器（设置 → 模型）。
 *
 * 这条路径不是加速卡降级：主模型在“请求阶段”失败（供应商报错 / 网络不可达）时，
 * 同一轮会用这里选中的模型重试一次，因此必须允许用户显式指定、清空，并即时看到结果。
 */
const MODEL_FALLBACK_NONE_VALUE = "__model_fallback_none__";

type ModelSelectionProviderView = ModelSelectionView["providers"][number];

interface ModelFallbackOption {
  readonly value: string;
  readonly label: string;
  readonly stale: boolean;
}

export function encodeModelFallbackValue(selection: ModelSelection): string {
  // 与 decodeModelFallbackValue 用的 modelSelectionSchema（对象）对齐：编码成对象而非数组，
  // 否则 decode(encode(x)) 永远得到 undefined，兜底模型永远无法保存（参照实现此处不匹配）。
  // 该字符串仅作为 Select 的内部 value，从不展示给用户，故不影响视觉。
  return JSON.stringify({ providerId: selection.providerId, modelId: selection.modelId });
}

export function decodeModelFallbackValue(value: string): ModelSelection | undefined {
  const parsed = modelSelectionSchema.safeParse(JSON.parse(value) as unknown);
  return parsed.success ? parsed.data : undefined;
}

export function ModelFallbackPicker({
  intl,
  service,
}: {
  intl: ReturnType<typeof useZCodeIntl>["intl"];
  service: IModelSelectionService;
}) {
  const [fallback, setFallback] = useState<ModelSelection | undefined>(undefined);
  const [providers, setProviders] = useState<readonly ModelSelectionProviderView[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [saving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState<string | undefined>(undefined);
  const [loadError, setLoadError] = useState<string | undefined>(undefined);

  useEffect(() => {
    let disposed = false;
    const load = async () => {
      const [view, current] = await Promise.all([service.getView(), service.getFallback()]);
      if (disposed) return;
      setProviders(view.providers);
      setFallback(current);
      setLoadError(undefined);
      setLoaded(true);
    };
    void load().catch((error: unknown) => {
      if (disposed) return;
      setLoadError(error instanceof Error ? error.message : String(error));
      setLoaded(true);
    });
    // 兜底模型与默认模型共用同一次 ModelSelectionView 发布：写入成功后这里会收到
    // 新 revision，重新读取即可显示落盘结果，不额外维护一份本地乐观状态。
    const subscription = service.onDidChange(() => {
      void load().catch((error: unknown) => {
        if (disposed) return;
        setLoadError(error instanceof Error ? error.message : String(error));
      });
    });
    return () => {
      disposed = true;
      subscription.dispose();
    };
  }, [service]);

  const options = useMemo<readonly ModelFallbackOption[]>(() => {
    const listed: ModelFallbackOption[] = [];
    for (const provider of providers) {
      for (const model of provider.models) {
        const selection = {
          providerId: provider.providerId,
          modelId: model.modelId,
        } as ModelSelection;
        listed.push({
          value: encodeModelFallbackValue(selection),
          label: provider.providerName
            ? `${provider.providerName} / ${model.modelId}`
            : `${provider.providerId} / ${model.modelId}`,
          stale: false,
        });
      }
    }
    if (!fallback) return listed;
    // 已落盘的兜底模型可能已经从 Provider 配置里删除。不能让它凭空消失：
    // 那样 Select 会显示成“未选择”，用户却仍在用该模型兜底。
    const stillListed = listed.some(
      (option) => option.value === encodeModelFallbackValue(fallback),
    );
    return stillListed
      ? listed
      : [
          {
            value: encodeModelFallbackValue(fallback),
            label: `${fallback.providerId} / ${fallback.modelId}`,
            stale: true,
          },
          ...listed,
        ];
  }, [providers, fallback]);

  const currentValue = fallback ? encodeModelFallbackValue(fallback) : MODEL_FALLBACK_NONE_VALUE;

  const handleValueChange = useCallback(
    (value: string) => {
      if (saving) return;
      const next = value === MODEL_FALLBACK_NONE_VALUE ? null : decodeModelFallbackValue(value);
      if (next === undefined) {
        setLoadError(intl.formatMessage({ id: "settings.modelFallback.invalidValue" }));
        return;
      }
      setSaving(true);
      setSaveError(undefined);
      void service
        .setFallback(next)
        .then((applied) => {
          setFallback(applied);
        })
        .catch((error: unknown) => {
          setSaveError(
            intl.formatMessage(
              { id: "settings.modelFallback.saveFailed" },
              { error: error instanceof Error ? error.message : String(error) },
            ),
          );
        })
        .finally(() => {
          setSaving(false);
        });
    },
    [intl, saving, service],
  );

  const noneLabel = intl.formatMessage({ id: "settings.modelFallback.none" });
  const staleSelected =
    currentValue !== MODEL_FALLBACK_NONE_VALUE &&
    options.some((option) => option.value === currentValue && option.stale);

  return (
    <section className="mb-4 rounded-xl border border-border bg-surface p-4">
      <p className="text-ui-base font-medium text-foreground">
        {intl.formatMessage({ id: "settings.modelFallback.title" })}
      </p>
      <p className="mt-1 text-ui-sm text-foreground-subtle">
        {intl.formatMessage({ id: "settings.modelFallback.description" })}
      </p>
      <div className="mt-3 flex items-center gap-2">
        <Select
          size="middle"
          className="w-full max-w-md"
          disabled={saving || !loaded || options.length === 0}
          aria-label={intl.formatMessage({ id: "settings.modelFallback.label" })}
          placeholder={intl.formatMessage({
            id: loaded ? "settings.modelFallback.noModelAvailable" : "common.loading",
          })}
          value={currentValue}
          onChange={(next) => handleValueChange(next)}
          options={[
            { value: MODEL_FALLBACK_NONE_VALUE, label: noneLabel },
            ...options.map((option) => ({
              value: option.value,
              label: option.label,
              disabled: option.stale,
            })),
          ]}
        />
      </div>
      {staleSelected ? (
        <p className="mt-2 text-ui-sm text-foreground-subtle">
          {intl.formatMessage({ id: "settings.modelFallback.stale" })}
        </p>
      ) : null}
      {loadError ? (
        <p role="alert" className="mt-2 text-ui-sm text-destructive">
          {loadError}
        </p>
      ) : null}
      {saveError ? (
        <p role="alert" className="mt-2 text-ui-sm text-destructive">
          {saveError}
        </p>
      ) : null}
    </section>
  );
}
