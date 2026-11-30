import { findMarkdownCodeRanges } from "@/lib/assistantDirectiveParser.js";
import {
  resolveAssistantRawFilePath,
  type AssistantFilePathResolveOptions,
} from "@/lib/assistantFileReferences.js";
import { getPathLeaf } from "@/lib/path.js";
import { extractZCodeFileCitationDirectives } from "@/lib/zcodeFileCitation.js";

/**
 * remark 版 zcodeFileCitationRemarkPlugin 的 marked/XMarkdown 对等实现。
 *
 * remark 管线在 mdast text 节点上把 `:::zcode-file-citation{...}` 指令改写成
 * link 节点；marked 没有等价的 AST 改写点，这里在渲染前的字符串层做同样的投影：
 * 闭合指令 → `[文件名](<原始路径>)` 行内链接，由下游 `a` 组件统一走文件打开逻辑。
 * 代码区间内的指令样例保持原文（与 remark 版跳过 code 父节点一致）。
 *
 * 链接目标保留指令里的原始路径（与 remark 版 url=citation.path 一致），
 * 交给 resolveMarkdownFileLink 按 workspace 解析；尖括号目标允许空格等字符，
 * `>` 与换行无法安全表达，放弃该条投影。
 */

function escapeMarkdownLinkLabel(label: string): string {
  return label.replace(/\\/g, "\\\\").replace(/\[/g, "\\[").replace(/\]/g, "\\]");
}

function toMarkdownLinkDestination(path: string): string | null {
  const trimmed = path.trim();
  if (!trimmed || trimmed.includes(">") || /[\r\n]/.test(trimmed)) return null;
  return `<${trimmed}>`;
}

export function projectZCodeFileCitationMarkdown(
  content: string,
  workspacePath: string,
  options: AssistantFilePathResolveOptions = {},
): string {
  if (!content || !content.includes("zcode-file-citation")) return content;

  const codeRanges = findMarkdownCodeRanges(content);
  const directives = extractZCodeFileCitationDirectives(content).filter(
    (directive) =>
      directive.path !== undefined &&
      !codeRanges.some((range) => directive.start >= range[0] && directive.end <= range[1]),
  );
  if (directives.length === 0) return content;

  let output = "";
  let cursor = 0;
  for (const directive of directives) {
    const destination = toMarkdownLinkDestination(directive.path ?? "");
    const resolvedPath = resolveAssistantRawFilePath(workspacePath, directive.path ?? "", options);
    if (destination === null || !resolvedPath) continue;

    const label = getPathLeaf(resolvedPath) || directive.path || "";
    output += content.slice(cursor, directive.start);
    output += `[${escapeMarkdownLinkLabel(label)}](${destination})`;
    cursor = directive.end;
  }

  if (cursor === 0) return content;
  return output + content.slice(cursor);
}
