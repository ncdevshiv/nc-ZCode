import type { AppUsageSnapshot } from "@zcode/shared";

/**
 * App Usage 客户端筛选视图模型。
 *
 * 后端快照是按时间范围聚合的完整数据；项目/模型筛选是**展示层**过滤——
 * 在拿到 per-model / per-day 明细的前提下重新归一化汇总，不发明数据，
 * 也不需要为每次筛选重扫本地 transcripts。
 */

export interface AppUsageFilterState {
  /** null = 不过滤（全部模型） */
  modelId: string | null;
  /** null = 不过滤（全部项目）；key 是 workspace 目录名 */
  projectKey: string | null;
}

export const INITIAL_APP_USAGE_FILTER: AppUsageFilterState = {
  modelId: null,
  projectKey: null,
};

export function hasActiveFilters(state: AppUsageFilterState): boolean {
  return state.modelId !== null || state.projectKey !== null;
}

export function countActiveFilters(state: AppUsageFilterState): number {
  return (state.modelId !== null ? 1 : 0) + (state.projectKey !== null ? 1 : 0);
}

/** 快照里出现过的模型（含未知模型占位），供筛选下拉使用。 */
export function listSnapshotModels(snapshot: AppUsageSnapshot): Array<{
  modelId: string | null;
  label: string;
  totalTokens: number;
}> {
  return snapshot.models
    .map((model) => ({
      modelId: model.modelId,
      label: model.modelId?.trim() || "__unknown__",
      totalTokens: model.totalTokens,
    }))
    .sort((left, right) => right.totalTokens - left.totalTokens);
}

/**
 * 项目维度只能从快照的会话/转录元数据推导；当前协议快照没有 per-project
 * 切片，所以这里诚实返回空列表，UI 隐藏项目筛选而不是伪造一个全量列表。
 * 后续协议补充 per-workspace facts 时只需扩展此处。
 */
export function listSnapshotProjects(_snapshot: AppUsageSnapshot): Array<{
  key: string;
  label: string;
}> {
  return [];
}

export interface FilteredAppUsageView {
  summary: AppUsageSnapshot["summary"];
  dailyModelUsage: AppUsageSnapshot["dailyModelUsage"];
  models: AppUsageSnapshot["models"];
  tools: AppUsageSnapshot["tools"];
  heatmap: AppUsageSnapshot["heatmap"];
  /** 筛选后所有维度都为空时为 true，用于显示“该筛选无数据”。 */
  empty: boolean;
}

/**
 * 应用模型筛选。项目筛选暂无数据面（见 listSnapshotProjects），传入时
 * 视为无匹配，避免把全量数据误当成该项目数据。
 */
export function filterAppUsageSnapshot(
  snapshot: AppUsageSnapshot,
  filter: AppUsageFilterState,
): FilteredAppUsageView {
  if (!hasActiveFilters(filter)) {
    return {
      summary: snapshot.summary,
      dailyModelUsage: snapshot.dailyModelUsage,
      models: snapshot.models,
      tools: snapshot.tools,
      heatmap: snapshot.heatmap,
      empty: false,
    };
  }

  const modelFilter = filter.modelId;
  const matchesModel = (modelId: string | null): boolean =>
    modelFilter === null || (modelId ?? "__unknown__") === modelFilter;

  const models = snapshot.models.filter((model) => matchesModel(model.modelId));
  const dailyModelUsage = snapshot.dailyModelUsage
    .map((day) => ({
      ...day,
      models: day.models.filter((model) => matchesModel(model.modelId)),
    }))
    .filter((day) => day.models.length > 0);

  const totalTokens = models.reduce((sum, model) => sum + model.totalTokens, 0);
  const inputTokens = models.reduce((sum, model) => sum + model.inputTokens, 0);
  const outputTokens = models.reduce((sum, model) => sum + model.outputTokens, 0);
  const requestCount = models.reduce((sum, model) => sum + model.requestCount, 0);

  // 汇总按可见模型重新归一化：share = model.tokens / 可见总量。
  const modelsWithShare = models.map((model) => ({
    ...model,
    share: totalTokens > 0 ? model.totalTokens / totalTokens : 0,
  }));

  const filteredEmpty =
    modelsWithShare.length === 0 || (filter.projectKey !== null && modelsWithShare.length === 0);

  return {
    summary: {
      ...snapshot.summary,
      totalTokens,
      inputTokens,
      outputTokens,
      totalTurns: requestCount,
      favoriteModel:
        modelsWithShare[0] && totalTokens > 0
          ? {
              modelId: modelsWithShare[0].modelId,
              totalTokens: modelsWithShare[0].totalTokens,
              share: modelsWithShare[0].share,
            }
          : null,
    },
    dailyModelUsage,
    models: modelsWithShare,
    tools: snapshot.tools,
    heatmap: snapshot.heatmap,
    empty: filteredEmpty,
  };
}

export type AppUsageSortKey =
  | "modelId"
  | "inputTokens"
  | "outputTokens"
  | "totalTokens"
  | "requestCount";
export type AppUsageSortDirection = "asc" | "desc";

/** Pure, stable sort over per-model rows. modelId sorts lexically; all others numerically. */
export function sortModels(
  models: readonly AppUsageSnapshot["models"][number][],
  key: AppUsageSortKey,
  direction: AppUsageSortDirection,
): AppUsageSnapshot["models"] {
  const factor = direction === "asc" ? 1 : -1;
  return [...models]
    .map((model, index) => ({ model, index }))
    .sort((left, right) => {
      let comparison: number;
      if (key === "modelId") {
        comparison = (left.model.modelId ?? "__unknown__").localeCompare(
          right.model.modelId ?? "__unknown__",
        );
      } else {
        comparison = left.model[key] - right.model[key];
      }
      return comparison !== 0 ? comparison * factor : left.index - right.index;
    })
    .map(({ model }) => model);
}
