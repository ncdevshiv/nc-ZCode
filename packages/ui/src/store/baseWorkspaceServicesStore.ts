import { create } from "zustand";
import type { IServiceAccessor } from "@zcode/services";
import { remoteAgentServiceGeneration } from "@/lib/remoteAgentServiceGeneration.js";
import { createRemoteWorkspaceDisconnectedError } from "@/lib/remoteWorkspaceServiceError.js";

/**
 * 本机 base services 注册表。
 *
 * 之前它寄生在 remoteWorkspaceSessionStore 里（baseServices 字段），但语义上它
 * 与远程会话无关：App 启动时把 renderer 根 services 注册进来，跨 workspace
 * 查询必须始终回到本机 host。拆出独立 store，避免删除远程会话机制时连带
 * 丢失本机 services 的唯一权威来源。
 */
interface BaseWorkspaceServicesState {
  baseServices: IServiceAccessor | null;
  registerBaseServices: (services: IServiceAccessor) => void;
}

export const useBaseWorkspaceServicesStore =
  create<BaseWorkspaceServicesState>()((set) => ({
    baseServices: null,
    registerBaseServices: (services) =>
      set({
        baseServices: services,
      }),
  }));

export function registerBaseWorkspaceServices(
  services: IServiceAccessor,
): void {
  useBaseWorkspaceServicesStore.getState().registerBaseServices(services);
}

export function getRegisteredBaseWorkspaceServices(): IServiceAccessor | null {
  return useBaseWorkspaceServicesStore.getState().baseServices;
}
