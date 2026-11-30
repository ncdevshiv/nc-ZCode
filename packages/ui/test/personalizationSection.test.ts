// 运行：cd packages/ui && node --import tsx --test test/personalizationSection.test.ts
// 覆盖个性化编辑器的纯函数（不渲染 React）：UTF-8 字节计数与 KB 格式化，
// 以及驱动「超限阻断保存」门的边界（overLimit = countUtf8Bytes(draft) > USER_INSTRUCTIONS_MAX_BYTES）。
import test from "node:test";
import assert from "node:assert/strict";
import {
  countUtf8Bytes,
  formatKb,
} from "../src/settings/PersonalizationSection.js";
import { USER_INSTRUCTIONS_MAX_BYTES } from "@zcode/shared";

test("countUtf8Bytes counts ASCII, multi-byte and emoji correctly", () => {
  assert.equal(countUtf8Bytes(""), 0);
  assert.equal(countUtf8Bytes("abc"), 3);
  // é is 2 bytes in UTF-8; 中文 is 3 bytes each; 😀 is 4 bytes.
  assert.equal(countUtf8Bytes("é"), 2);
  assert.equal(countUtf8Bytes("中文"), 6);
  assert.equal(countUtf8Bytes("😀"), 4);
  assert.equal(countUtf8Bytes("a中😀"), 1 + 3 + 4);
});

test("formatKb rounds up to whole KB", () => {
  assert.equal(formatKb(0), "0 KB");
  assert.equal(formatKb(1), "1 KB");
  assert.equal(formatKb(1024), "1 KB");
  assert.equal(formatKb(1025), "2 KB");
  assert.equal(formatKb(100 * 1024), "100 KB");
});

test("over-limit gate blocks exactly past the shared 100 KB cap", () => {
  const overLimit = (draft: string) => countUtf8Bytes(draft) > USER_INSTRUCTIONS_MAX_BYTES;
  const atLimit = "a".repeat(USER_INSTRUCTIONS_MAX_BYTES);
  const pastLimit = `${atLimit}a`;
  // Exactly at the cap is allowed; one byte past is blocked.
  assert.equal(overLimit(atLimit), false);
  assert.equal(overLimit(pastLimit), true);
  // Multi-byte content hits the cap sooner than its character count suggests.
  const emoji = "😀".repeat(Math.floor(USER_INSTRUCTIONS_MAX_BYTES / 4));
  assert.equal(overLimit(emoji), false);
  assert.equal(overLimit(`${emoji}😀`), true);
});
