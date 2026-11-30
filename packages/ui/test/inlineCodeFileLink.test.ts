// Run: cd packages/ui && node --import tsx --test test/inlineCodeFileLink.test.ts
// 纯逻辑覆盖：行内代码里的文件引用启发式（可点击文件链接）。
import test from "node:test";
import assert from "node:assert/strict";

import { resolveInlineCodeFileLink } from "../src/lib/inlineCodeFileLink.js";

const WORKSPACE = "/test-ws";

test("resolves workspace-relative paths with extension", () => {
  assert.deepEqual(resolveInlineCodeFileLink(WORKSPACE, "docs/specs/zvec-memory.md"), {
    href: "docs/specs/zvec-memory.md",
    path: "/test-ws/docs/specs/zvec-memory.md",
  });
  assert.deepEqual(resolveInlineCodeFileLink(WORKSPACE, "./src/app.ts"), {
    href: "./src/app.ts",
    path: "/test-ws/src/app.ts",
  });
});

test("resolves directory references without extension", () => {
  assert.deepEqual(resolveInlineCodeFileLink(WORKSPACE, "resources/glm"), {
    href: "resources/glm",
    path: "/test-ws/resources/glm",
  });
});

test("resolves bare filenames with known extension", () => {
  assert.deepEqual(resolveInlineCodeFileLink(WORKSPACE, "package.json"), {
    href: "package.json",
    path: "/test-ws/package.json",
  });
  assert.deepEqual(resolveInlineCodeFileLink(WORKSPACE, "README.md"), {
    href: "README.md",
    path: "/test-ws/README.md",
  });
});

test("resolves dotfiles and known extensionless names", () => {
  assert.deepEqual(resolveInlineCodeFileLink(WORKSPACE, ".gitignore"), {
    href: ".gitignore",
    path: "/test-ws/.gitignore",
  });
  assert.deepEqual(resolveInlineCodeFileLink(WORKSPACE, "Makefile"), {
    href: "Makefile",
    path: "/test-ws/Makefile",
  });
});

test("keeps line suffix in href but strips it from path", () => {
  assert.deepEqual(resolveInlineCodeFileLink(WORKSPACE, "src/app.ts:12"), {
    href: "src/app.ts:12",
    path: "/test-ws/src/app.ts",
  });
  assert.deepEqual(resolveInlineCodeFileLink(WORKSPACE, "src/app.ts:12:8"), {
    href: "src/app.ts:12:8",
    path: "/test-ws/src/app.ts",
  });
});

test("resolves windows absolute paths", () => {
  assert.deepEqual(resolveInlineCodeFileLink(WORKSPACE, "G:\\repo\\app.py"), {
    href: "G:\\repo\\app.py",
    path: "G:/repo/app.py",
  });
});

test("resolves unicode file names", () => {
  assert.deepEqual(resolveInlineCodeFileLink(WORKSPACE, "文档/说明.md"), {
    href: "文档/说明.md",
    path: "/test-ws/文档/说明.md",
  });
});

test("rejects identifiers, member access and commands", () => {
  assert.equal(resolveInlineCodeFileLink(WORKSPACE, "recallZvecMemoryHits"), null);
  assert.equal(resolveInlineCodeFileLink(WORKSPACE, "stageAgentBundle"), null);
  assert.equal(resolveInlineCodeFileLink(WORKSPACE, "process.env"), null);
  assert.equal(resolveInlineCodeFileLink(WORKSPACE, "props.children"), null);
  assert.equal(resolveInlineCodeFileLink(WORKSPACE, "console.log"), null);
  assert.equal(resolveInlineCodeFileLink(WORKSPACE, "resolveActiveEmbeddingConfig()"), null);
  assert.equal(resolveInlineCodeFileLink(WORKSPACE, "npm run build"), null);
});

test("rejects urls, globs, numbers and versions", () => {
  assert.equal(resolveInlineCodeFileLink(WORKSPACE, "https://example.com/a.md"), null);
  assert.equal(resolveInlineCodeFileLink(WORKSPACE, "mailto:a@b.com"), null);
  assert.equal(resolveInlineCodeFileLink(WORKSPACE, "./src/**/*"), null);
  assert.equal(resolveInlineCodeFileLink(WORKSPACE, "44/44"), null);
  assert.equal(resolveInlineCodeFileLink(WORKSPACE, "v1.2.3"), null);
  assert.equal(resolveInlineCodeFileLink(WORKSPACE, "1.2.3"), null);
  assert.equal(resolveInlineCodeFileLink(WORKSPACE, "a"), null);
  assert.equal(resolveInlineCodeFileLink(WORKSPACE, ""), null);
  assert.equal(resolveInlineCodeFileLink(WORKSPACE, "  "), null);
});

test("fails closed without workspace or home context", () => {
  assert.equal(resolveInlineCodeFileLink(undefined, "docs/specs/zvec-memory.md"), null);
  // `~/...` 依赖 Home 注入；缺失时必须拒绝，不能落进 workspace-relative 兜底。
  assert.equal(resolveInlineCodeFileLink(WORKSPACE, "~/.zshrc"), null);
});
