import type { Event } from "@zcode/rpc";
import { ServiceChannels } from "@zcode/shared";
import {
  type ModelConfigObject,
  type ModelId,
  type ModelSelection,
  type ModelSelectionFacade,
  type ModelSelectionView,
  type ModelSelectionViewInput,
  type ProviderConfigObject,
  type ProviderId,
  type ProviderSettingsFacade,
  type ProviderSettingsCreationResult,
  type ModelConfigResolution,
  type ProviderSettingsView,
  type ResolveModelConfigInput,
  type SavePersonalModelDraftInput,
} from "@zcode/provider";
import { createServiceDescriptor } from "../descriptors.js";
import type { ModelConnectivityResult } from "@zcode/shared";
import { createServiceLogger } from "../logger/serviceLogger.js";

export type {
  ProviderSettingsProviderView,
  ModelSelectionView,
  ModelSelectionViewInput,
  ProviderSettingsView,
} from "@zcode/provider";

export interface IProviderSettingsService {
  readonly onDidChange: Event<ProviderSettingsView>;
  getView(): Promise<ProviderSettingsView>;
  refresh(reason: string): Promise<ProviderSettingsView>;
  createPersonalProvider(
    input?: Parameters<ProviderSettingsFacade["createPersonalProvider"]>[0],
  ): Promise<ProviderSettingsCreationResult>;
  resolveModelConfig(input: ResolveModelConfigInput): Promise<ModelConfigResolution>;
  savePersonalProviderOverlay(
    providerId: ProviderId,
    config: ProviderConfigObject,
    metadata?: Parameters<ProviderSettingsFacade["savePersonalProviderOverlay"]>[2],
  ): Promise<ProviderSettingsView>;
  deletePersonalProvider(providerId: ProviderId): Promise<ProviderSettingsView>;
  reorderPersonalProviders(providerIds: readonly ProviderId[]): Promise<ProviderSettingsView>;
  reorderPersonalModels(
    providerId: ProviderId,
    modelIds: readonly ModelId[],
  ): Promise<ProviderSettingsView>;
  addPersonalModel(
    providerId: ProviderId,
    modelId: ModelId,
    config: ModelConfigObject,
    useRecommendedConfig?: boolean,
  ): Promise<ProviderSettingsView>;
  renamePersonalModel(
    providerId: ProviderId,
    currentModelId: ModelId,
    nextModelId: ModelId,
  ): Promise<ProviderSettingsView>;
  deletePersonalModel(providerId: ProviderId, modelId: ModelId): Promise<ProviderSettingsView>;
  savePersonalModelDraft(input: SavePersonalModelDraftInput): Promise<ProviderSettingsView>;
  setPersonalModelEnabled(
    providerId: ProviderId,
    modelId: ModelId,
    enabled: boolean,
  ): Promise<ProviderSettingsView>;
  /** 测试已经保存并进入目标 Environment Registry 的正式 Model。 */
  testModelConnectivity(
    input: ProviderSettingsConnectivityRequest,
  ): Promise<ModelConnectivityResult>;
  /** Auto fetch：拉取端点 /models 目录（host 侧 TTL 缓存），条目带 alreadyAdded/enabled 标记。 */
  listRemoteModels(input: RemoteModelCatalogInput): Promise<RemoteModelCatalogResult>;
  /** Auto fetch：按 checks 实测单个模型能力（并发上限与超时由 host 控制）。 */
  probeRemoteModel(input: RemoteModelProbeInput): Promise<RemoteModelProbeResult>;
  /** Auto fetch：批量导入目录条目；与 addPersonalModel 同一 store 变更路径（单事务）。 */
  addRemoteModels(input: RemoteModelIdsInput): Promise<ProviderSettingsView>;
  /** Auto fetch：批量移除已添加模型；与 deletePersonalModel 同一 store 变更路径（单事务）。 */
  deletePersonalModels(input: RemoteModelIdsInput): Promise<ProviderSettingsView>;
  /** Auto fetch：全量同步——新增/更新上报模型并移除端点不再上报的非内置模型（单事务）。 */
  syncRemoteModels(input: RemoteModelCatalogInput): Promise<RemoteModelSyncResult>;
}

export const IProviderSettingsService = createServiceDescriptor<IProviderSettingsService>(
  ServiceChannels.ProviderSettings,
);

export interface ProviderSettingsConnectivityTestInput {
  readonly workspacePath: string;
  readonly workspaceIdentity?: string;
  readonly providerId: ProviderId;
  readonly modelId: ModelId;
}

export interface ProviderSettingsConnectivityRequest {
  readonly workspacePath: string;
  readonly workspaceIdentity?: string;
  readonly providerId: ProviderId;
  readonly modelId: ModelId;
}

export type ProviderSettingsConnectivityTester = (
  input: ProviderSettingsConnectivityTestInput,
) => Promise<ModelConnectivityResult>;

/** Auto fetch 目录条目；字段与 native/crates/nc-code-services-provider/src/catalog.rs 输出一致。 */
export interface RemoteModelCatalogEntry {
  readonly modelId: string;
  readonly displayName?: string;
  readonly ownedBy?: string;
  readonly created?: number;
  readonly purpose: readonly string[];
  readonly input: {
    readonly text: boolean;
    readonly image: boolean;
    readonly video: boolean;
    readonly audio: boolean;
    readonly pdf: boolean;
  };
  readonly contextWindow?: number;
  readonly maxOutputTokens?: number;
  readonly supportsToolCall?: boolean;
  readonly reasoningLevels?: readonly string[];
  readonly confidence: "catalog" | "heuristic";
  readonly alreadyAdded: boolean;
  readonly enabled: boolean;
  // ---- ProxyHub /v1/models 富元数据（由 Rust catalog 透传，缺省不写）。 ----
  readonly description?: string;
  readonly contextLengthSource?: string;
  readonly maxOutputSource?: string;
  readonly pricing?: {
    readonly inputCostPerMtok?: number;
    readonly outputCostPerMtok?: number;
    readonly currency?: string;
  };
  readonly pricingSource?: string;
  readonly thinking?: {
    readonly supported?: boolean;
    readonly efforts?: readonly string[];
  };
  readonly supportedParameters?: readonly string[];
  readonly reference?: {
    readonly score?: number;
    readonly drift?: readonly string[];
  };
  readonly providerPrefix?: string;
  readonly capabilities?: {
    readonly vision?: boolean;
    readonly toolCalling?: boolean;
    readonly structuredOutput?: boolean;
    readonly reasoning?: boolean;
    readonly embedding?: boolean;
    readonly streaming?: boolean;
  };
}

export interface RemoteModelCatalogInput {
  readonly providerId: ProviderId;
  readonly force?: boolean;
}

export interface RemoteModelCatalogResult {
  readonly baseUrl: string;
  readonly apiType: string;
  readonly fetchedAt: number;
  readonly total: number;
  readonly models: readonly RemoteModelCatalogEntry[];
}

/** Auto fetch 全量同步的净效果。 */
export interface RemoteModelSyncResult {
  readonly added: number;
  readonly updated: number;
  readonly removed: number;
  readonly removedModelIds: readonly string[];
  readonly view: ProviderSettingsView;
}

export interface RemoteModelProbeInput {
  readonly providerId: ProviderId;
  readonly modelId: ModelId;
  readonly checks?: readonly ("connectivity" | "toolCall" | "reasoning" | "throughput")[];
}

/** probe 的 error 可能是 failure_facts 对象或字符串；UI 按原样展示，不吞错误。 */
export type RemoteModelProbeError = unknown;

export interface RemoteModelProbeConnectivity {
  readonly ok: boolean;
  readonly latencyMs: number;
  readonly generationMs?: number;
  readonly chunks?: number;
  readonly completionTokens?: number;
  readonly textChars?: number;
  readonly error?: RemoteModelProbeError;
}

export interface RemoteModelProbeResult {
  readonly modelId: string;
  readonly connectivity: RemoteModelProbeConnectivity;
  readonly skippedChecks?: readonly string[];
  readonly toolCall?: {
    readonly ok: boolean;
    readonly toolName?: string | null;
    readonly latencyMs?: number;
    readonly error?: RemoteModelProbeError;
  };
  readonly reasoning?: {
    readonly ok: boolean;
    readonly channel?: string | null;
    readonly latencyMs?: number;
    readonly error?: RemoteModelProbeError;
  };
  readonly throughput?: {
    readonly ok: boolean;
    readonly completionTokens: number;
    readonly estimated: boolean;
    readonly elapsedMs: number;
    readonly windowSource: string;
    readonly tokensPerSecond: number;
    readonly streamed?: boolean;
    readonly error?: RemoteModelProbeError;
  };
}

export interface RemoteModelIdsInput {
  readonly providerId: ProviderId;
  readonly modelIds: readonly ModelId[];
}

export interface IModelSelectionService {
  readonly onDidChange: Event<ModelSelectionView>;
  getView(input?: ModelSelectionViewInput): Promise<ModelSelectionView>;
  /** 用户兜底模型（设置 → 模型 页）；undefined 表示未配置。 */
  getFallback(): Promise<ModelSelection | undefined>;
  /** 写入用户兜底模型；null 表示清除。 */
  setFallback(selection: ModelSelection | null): Promise<ModelSelection | undefined>;
}

export interface ModelSelectionConfiguredDefaultSource {
  read(): Promise<ModelSelection | undefined>;
  onDidChange?(listener: () => void): () => void;
}

export const IModelSelectionService = createServiceDescriptor<IModelSelectionService>(
  ServiceChannels.ModelSelection,
);

export function createProviderSettingsService(
  facade: ProviderSettingsFacade,
  ensureReady: () => Promise<void> = async () => {},
  testConnectivity?: ProviderSettingsConnectivityTester,
): IProviderSettingsService {
  return {
    onDidChange: toEvent((listener) => facade.onDidChange(listener)),
    getView: async () => {
      await ensureReady();
      return facade.getView();
    },
    refresh: async (reason) => {
      await ensureReady();
      return facade.refresh(reason);
    },
    createPersonalProvider: async (input) => {
      await ensureReady();
      return facade.createPersonalProvider(input);
    },
    resolveModelConfig: async (input) => {
      await ensureReady();
      return facade.resolveModelConfig(input);
    },
    savePersonalProviderOverlay: async (providerId, config, metadata) => {
      await ensureReady();
      return facade.savePersonalProviderOverlay(providerId, config, metadata);
    },
    deletePersonalProvider: async (providerId) => {
      await ensureReady();
      return facade.deletePersonalProvider(providerId);
    },
    reorderPersonalProviders: async (providerIds) => {
      await ensureReady();
      return facade.reorderPersonalProviders(providerIds);
    },
    reorderPersonalModels: async (providerId, modelIds) => {
      await ensureReady();
      return facade.reorderPersonalModels(providerId, modelIds);
    },
    addPersonalModel: async (providerId, modelId, config, useRecommendedConfig) => {
      await ensureReady();
      return facade.addPersonalModel(providerId, modelId, config, useRecommendedConfig);
    },
    renamePersonalModel: async (providerId, currentModelId, nextModelId) => {
      await ensureReady();
      return facade.renamePersonalModel(providerId, currentModelId, nextModelId);
    },
    deletePersonalModel: async (providerId, modelId) => {
      await ensureReady();
      return facade.deletePersonalModel(providerId, modelId);
    },
    savePersonalModelDraft: async (input) => {
      await ensureReady();
      return facade.savePersonalModelDraft(input);
    },
    setPersonalModelEnabled: async (providerId, modelId, enabled) => {
      await ensureReady();
      return facade.setPersonalModelEnabled(providerId, modelId, enabled);
    },
    testModelConnectivity: async (input) => {
      await ensureReady();
      if (!testConnectivity) {
        throw new Error("当前 Environment 未装配模型连通性测试能力");
      }
      await facade.waitForProviderOperations(input.providerId);
      // 禁用对象仍存在于配置视图，但不进入执行 Registry；不能把未发布误报成配置丢失。
      // 只消费操作完成后的公共资格，不另查 Key、权益，也不替代目标 Environment 最终校验。
      const provider = facade
        .getView()
        .providers.find((item) => item.providerId === input.providerId);
      const model = provider?.models.find((item) => item.modelId === input.modelId);
      const unavailable =
        !provider || !provider.enabled
          ? "provider-unavailable"
          : !model || !model.enabled || model.issues.length > 0
            ? "model-unavailable"
            : !provider.executable
              ? "provider-unavailable"
              : !model.executable
                ? "model-unavailable"
                : undefined;
      if (unavailable) {
        return {
          success: false,
          error: {
            code: unavailable,
            message:
              unavailable === "provider-unavailable"
                ? "This provider is currently unavailable for connectivity testing."
                : "This model is currently unavailable for connectivity testing.",
          },
        };
      }
      return testConnectivity({
        workspacePath: input.workspacePath,
        ...(input.workspaceIdentity ? { workspaceIdentity: input.workspaceIdentity } : {}),
        providerId: input.providerId,
        modelId: input.modelId,
      });
    },
    // 目录/探测能力只由 Rust host channel 提供（nc-code-services-provider）；TS facade
    // 侧没有可复用的目录实现，未装配时如实报错，不做降级假实现。
    listRemoteModels: async () => {
      throw new Error("当前 Environment 未装配模型目录（Auto fetch）能力");
    },
    probeRemoteModel: async () => {
      throw new Error("当前 Environment 未装配模型探测（Auto fetch）能力");
    },
    addRemoteModels: async () => {
      throw new Error("当前 Environment 未装配模型目录导入（Auto fetch）能力");
    },
    deletePersonalModels: async () => {
      throw new Error("当前 Environment 未装配模型批量移除（Auto fetch）能力");
    },
    syncRemoteModels: async () => {
      throw new Error("当前 Environment 未装配模型全量同步（Auto fetch）能力");
    },
  };
}

export function createModelSelectionService(
  facade: ModelSelectionFacade,
  ensureReady: () => Promise<void> = async () => {},
  configuredDefaultSource?: ModelSelectionConfiguredDefaultSource,
): IModelSelectionService & { dispose(): void } {
  const log = createServiceLogger("model-selection");
  let revision = 0;
  let disposed = false;
  const listeners = new Set<(view: ModelSelectionView) => void>();
  const getView = async (input?: ModelSelectionViewInput): Promise<ModelSelectionView> => {
    await ensureReady();
    if (disposed) throw new Error("ModelSelectionService 已 dispose");
    const configuredDefault = await configuredDefaultSource?.read();
    if (disposed) throw new Error("ModelSelectionService 已 dispose");
    const base = facade.getView(configuredDefault);
    if (revision < base.revision) revision = base.revision;
    return facade.getView(configuredDefault, revision, input);
  };
  const emit = (): void => {
    if (disposed) return;
    revision += 1;
    void getView().then(
      (view) => {
        if (disposed) return;
        for (const listener of listeners) listener(view);
      },
      (error: unknown) => {
        // Registry 事件触发的异步 View 重建没有 owner；Host dispose 后它仍会继续
        // 读取已释放的配置仓库，并形成未处理 rejection。dispose 是明确的取消边界；仅在服务
        // 仍存活时记录真实读取失败。
        if (disposed) return;
        log.warn(undefined, `ModelSelection View 刷新失败: ${String(error)}`);
      },
    );
  };
  const disposeFacade = facade.onDidChange(emit);
  const disposeConfiguredDefault = configuredDefaultSource?.onDidChange?.(emit);

  return {
    onDidChange: (listener) => {
      listeners.add(listener);
      return { dispose: () => listeners.delete(listener) };
    },
    getView,
    // 兜底模型的持久化由 Rust host 的 model-selection channel 拥有；TS facade 侧没有
    // 可复用的兜底读写实现，未装配时如实报错（同 listRemoteModels 等能力）。
    getFallback: async () => {
      throw new Error("当前 Environment 未装配兜底模型（fallback）能力");
    },
    setFallback: async () => {
      throw new Error("当前 Environment 未装配兜底模型（fallback）能力");
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      disposeFacade();
      disposeConfiguredDefault?.();
      listeners.clear();
    },
  };
}

function toEvent<T>(subscribe: (listener: (event: T) => void) => () => void): Event<T> {
  return (listener) => {
    const dispose = subscribe(listener);
    return { dispose };
  };
}
