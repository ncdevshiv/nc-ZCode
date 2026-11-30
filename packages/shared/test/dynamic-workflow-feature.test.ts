// 运行：node --import tsx --test packages/shared/test/dynamic-workflow-feature.test.ts
// 覆盖动态工作流灰度折叠规则（docs/dynamic-workflow/launch.md）：
// 取值域归一化、offeredMode 读取、用户选择覆盖服务端默认、远端/覆盖/缺省的优先级。
import test from "node:test";
import assert from "node:assert/strict";
import {
  DEFAULT_DYNAMIC_WORKFLOW_MODE,
  DYNAMIC_WORKFLOW_MODES,
  ZCODE_DYNAMIC_WORKFLOW_MODE_ENV,
  applyDynamicWorkflowUserMode,
  createDynamicWorkflowClientConfig,
  isDynamicWorkflowModeEnabled,
  normalizeDynamicWorkflowMode,
  readDynamicWorkflowOfferedMode,
  resolveDynamicWorkflowClientConfig,
} from "../src/dynamic-workflow-feature.js";

test("mode domain and normalization", () => {
  assert.deepEqual([...DYNAMIC_WORKFLOW_MODES], ["disabled", "onDemand", "alwaysOn"]);
  assert.equal(DEFAULT_DYNAMIC_WORKFLOW_MODE, "disabled");
  assert.equal(ZCODE_DYNAMIC_WORKFLOW_MODE_ENV, "ZCODE_DYNAMIC_WORKFLOW_MODE");
  assert.equal(normalizeDynamicWorkflowMode("alwaysOn"), "alwaysOn");
  assert.equal(normalizeDynamicWorkflowMode(" onDemand "), "onDemand");
  assert.equal(normalizeDynamicWorkflowMode("bogus"), undefined);
  assert.equal(normalizeDynamicWorkflowMode(""), undefined);
  assert.equal(normalizeDynamicWorkflowMode(null), undefined);
  assert.equal(normalizeDynamicWorkflowMode(42), undefined);
});

test("enabled folds to not-disabled", () => {
  assert.equal(isDynamicWorkflowModeEnabled("disabled"), false);
  assert.equal(isDynamicWorkflowModeEnabled("onDemand"), true);
  assert.equal(isDynamicWorkflowModeEnabled("alwaysOn"), true);
});

test("createDynamicWorkflowClientConfig builds an offer snapshot", () => {
  const config = createDynamicWorkflowClientConfig("onDemand", "remote");
  assert.equal(config.mode, "onDemand");
  assert.equal(config.enabled, true);
  assert.equal(config.offeredMode, "onDemand");
  assert.equal(config.source, "remote");
  assert.equal(config.userMode, undefined);
});

test("readDynamicWorkflowOfferedMode returns undefined for legacy hosts", () => {
  // A snapshot from a host that does not recognize user choice omits offeredMode.
  const legacy = { mode: "onDemand", enabled: true, source: "remote" } as never;
  assert.equal(readDynamicWorkflowOfferedMode(legacy), undefined);
  const offered = createDynamicWorkflowClientConfig("disabled", "default");
  assert.equal(readDynamicWorkflowOfferedMode(offered), "disabled");
});

test("user choice overrides even a disabled offer and preserves offeredMode", () => {
  const offer = createDynamicWorkflowClientConfig("disabled", "default");
  const config = applyDynamicWorkflowUserMode(offer, "alwaysOn");
  assert.equal(config.mode, "alwaysOn");
  assert.equal(config.enabled, true);
  assert.equal(config.userMode, "alwaysOn");
  assert.equal(config.offeredMode, "disabled");
});

test("missing or invalid user mode follows the offer", () => {
  const offer = createDynamicWorkflowClientConfig("onDemand", "remote");
  for (const userMode of [undefined, null, "bogus", ""]) {
    const config = applyDynamicWorkflowUserMode(offer, userMode);
    assert.equal(config.mode, "onDemand");
    assert.equal(config.enabled, true);
    assert.equal(config.userMode, undefined);
  }
});

test("re-applying the user mode is idempotent (offer is latched from offeredMode)", () => {
  const offer = createDynamicWorkflowClientConfig("alwaysOn", "override");
  const once = applyDynamicWorkflowUserMode(offer, "disabled");
  const twice = applyDynamicWorkflowUserMode(once, "disabled");
  assert.deepEqual(once, twice);
  assert.equal(twice.mode, "disabled");
  assert.equal(twice.offeredMode, "alwaysOn");
});

test("resolve folds override > remote > default, then applies the user choice", () => {
  const override = resolveDynamicWorkflowClientConfig({
    remote: { mode: "alwaysOn" },
    env: { [ZCODE_DYNAMIC_WORKFLOW_MODE_ENV]: "onDemand" },
  });
  assert.equal(override.offeredMode, "onDemand");
  assert.equal(override.source, "override");

  const remote = resolveDynamicWorkflowClientConfig({ remote: { mode: "alwaysOn" } });
  assert.equal(remote.offeredMode, "alwaysOn");
  assert.equal(remote.source, "remote");

  for (const remote of [{}, { mode: "bogus" }, null, undefined]) {
    const fallback = resolveDynamicWorkflowClientConfig({ remote });
    assert.equal(fallback.offeredMode, "disabled");
    assert.equal(fallback.enabled, false);
    assert.equal(fallback.source, "default");
  }
});

test("resolve applies the user choice over the resolved offer", () => {
  const config = resolveDynamicWorkflowClientConfig({
    remote: { mode: "alwaysOn" },
    userMode: "disabled",
  });
  assert.equal(config.offeredMode, "alwaysOn");
  assert.equal(config.mode, "disabled");
  assert.equal(config.enabled, false);
  assert.equal(config.userMode, "disabled");
});
