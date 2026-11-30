// 运行：cd packages/ui && node --import tsx --test test/dynamicWorkflowModeSetting.test.ts
// 覆盖设置行的两个纯函数（不渲染 React）：快照 → 视图（值 + 默认标签）与选择 → 落盘补丁。
import test from "node:test";
import assert from "node:assert/strict";
import {
  buildDynamicWorkflowModePatch,
  resolveDynamicWorkflowModeSettingView,
} from "../src/settings/DynamicWorkflowModeSetting.js";
import { createDynamicWorkflowClientConfig } from "@zcode/shared";
import type { DynamicWorkflowAvailabilitySnapshot } from "../src/store/dynamicWorkflowAvailabilityStore.js";

function snapshot(
  status: "loading" | "ready",
  config: ReturnType<typeof createDynamicWorkflowClientConfig> | null,
): DynamicWorkflowAvailabilitySnapshot {
  return { status, enabled: config?.enabled === true, config };
}

test("view is null while loading, on failure, and for legacy hosts without offeredMode", () => {
  assert.equal(resolveDynamicWorkflowModeSettingView(snapshot("loading", null)), null);
  assert.equal(resolveDynamicWorkflowModeSettingView(snapshot("ready", null)), null);
  // A host that does not recognize user choice omits offeredMode → hide the row.
  const legacy = { mode: "onDemand", enabled: true, source: "remote" } as never;
  assert.equal(resolveDynamicWorkflowModeSettingView(snapshot("ready", legacy)), null);
});

test("view exposes the effective value and the offered default once ready", () => {
  // offeredMode disabled, but the user chose alwaysOn → value=alwaysOn, default tag on 关闭.
  const config = {
    ...createDynamicWorkflowClientConfig("disabled", "default"),
    mode: "alwaysOn",
    enabled: true,
    userMode: "alwaysOn",
  } as ReturnType<typeof createDynamicWorkflowClientConfig>;
  const view = resolveDynamicWorkflowModeSettingView(snapshot("ready", config));
  assert.deepEqual(view, { value: "alwaysOn", offeredMode: "disabled" });
});

test("selecting back the offered mode deletes the choice (empty-string sentinel)", () => {
  assert.deepEqual(buildDynamicWorkflowModePatch("disabled", "disabled"), {
    dynamicWorkflowMode: "",
  });
  assert.deepEqual(buildDynamicWorkflowModePatch("onDemand", "disabled"), {
    dynamicWorkflowMode: "onDemand",
  });
  assert.deepEqual(buildDynamicWorkflowModePatch("alwaysOn", "alwaysOn"), {
    dynamicWorkflowMode: "",
  });
});
