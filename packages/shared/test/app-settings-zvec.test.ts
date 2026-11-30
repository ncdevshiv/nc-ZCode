// 运行：node --import tsx --test packages/shared/test/app-settings-zvec.test.ts
// 覆盖应用设置文档的 zvec* 键（specs/zvec-vector-store.md §5）：
// 默认值、补丁可选性，以及与 protocol.ts AppSettings 的字段对齐。
import test from "node:test";
import assert from "node:assert/strict";
import {
  appSettingsPatchSchema,
  appSettingsSchema,
} from "../src/validationAppSettings.js";

test("zvec settings default to enabled with workspace+session auto-index", () => {
  const settings = appSettingsSchema.parse({});
  assert.equal(settings.zvecEnabled, true);
  assert.equal(settings.zvecEmbeddingModel, "embeddinggemma-300m");
  assert.equal(settings.zvecAutoIndexWorkspaceFiles, true);
  assert.equal(settings.zvecAutoIndexSessions, true);
});

test("zvec patch accepts partial updates", () => {
  const patch = appSettingsPatchSchema.parse({ zvecEnabled: false });
  assert.equal(patch.zvecEnabled, false);
  assert.equal(patch.zvecAutoIndexSessions, undefined);
});

test("zvec patch rejects an empty embedding model id", () => {
  const result = appSettingsPatchSchema.safeParse({ zvecEmbeddingModel: "   " });
  assert.equal(result.success, false);
});
