// 运行：cd packages/ui && node --import tsx --test test/modelFallbackPicker.test.ts
// 覆盖兜底模型选择器（设置 → 模型）的纯函数：Select option value 的编码/解码。
// 不渲染 React。编码为 {providerId, modelId} 对象，解码经 modelSelectionSchema 校验——
// 结构非法的落盘值返回 undefined，驱动 UI 的 invalidValue 提示而非静默接受。
import test from "node:test";
import assert from "node:assert/strict";
import {
  decodeModelFallbackValue,
  encodeModelFallbackValue,
} from "../src/settings/model-provider-section/ModelFallbackPicker.js";

test("encode uses the {providerId, modelId} object wire format", () => {
  assert.equal(
    encodeModelFallbackValue({ providerId: "personal:1", modelId: "m1" }),
    JSON.stringify({ providerId: "personal:1", modelId: "m1" }),
  );
});

test("decode round-trips an encoded selection", () => {
  const selection = { providerId: "personal:1", modelId: "m1" };
  const decoded = decodeModelFallbackValue(encodeModelFallbackValue(selection));
  assert.deepEqual(decoded, selection);
});

test("decode drops options (picker tracks provider+model identity only)", () => {
  // 落盘只保留 providerId/modelId；reasoningLevel 由执行入口在请求期补齐，
  // 因此兜底选择器读写不携带档位（编码也只编码这两项）。
  const decoded = decodeModelFallbackValue(
    encodeModelFallbackValue({
      providerId: "p",
      modelId: "m",
      options: { reasoningLevel: "high" },
    }),
  );
  assert.deepEqual(decoded, { providerId: "p", modelId: "m" });
});

test("decode returns undefined for structurally invalid objects", () => {
  // 空 providerId 违反 min(1)。
  assert.equal(
    decodeModelFallbackValue(JSON.stringify({ providerId: "", modelId: "m" })),
    undefined,
  );
  // strict schema：多余字段被拒。
  assert.equal(
    decodeModelFallbackValue(
      JSON.stringify({ providerId: "p", modelId: "m", bogus: true }),
    ),
    undefined,
  );
  // 合法 JSON 但不是对象（数组）被拒。
  assert.equal(decodeModelFallbackValue(JSON.stringify(["p", "m"])), undefined);
});

test("decode throws on non-JSON (never produced by encode)", () => {
  // decode 只作用于 encode 的产物；非 JSON 输入会抛出（JSON.parse 不在 safeParse 内），
  // 组件不会走到这里，这里只是钉住该契约。
  assert.throws(() => decodeModelFallbackValue("not-json"), SyntaxError);
});
