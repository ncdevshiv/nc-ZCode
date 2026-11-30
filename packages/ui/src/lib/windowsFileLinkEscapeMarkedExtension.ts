import type { MarkedExtension, Token, Tokens } from "marked";

/**
 * windowsFileLinkEscapeRemarkPlugin 的 marked 对等实现。
 *
 * remark 版在 mdast 上把被 CommonMark 标点转义吃掉的 Windows 路径还原；
 * marked 侧用 walkTokens 拿到带 raw 原文的 link/image/def token 做同样的还原。
 * 只有「raw 按 CommonMark 反转义后恰好等于 token.href」才写回，避免误改普通 URL。
 */

// 盘符绝对路径与 UNC（与 remark 版同一门禁）。
const windowsDestinationPattern = /^(?:[a-zA-Z]:[\\/]|\\)/u;
// CommonMark：`\X` 只在 X 是 ASCII 标点时产出 X。
const punctuationEscapePattern = /\\([!-/:-@[-`{-~])/gu;

function unescapeCommonMarkPunctuation(raw: string): string {
  return raw.replace(punctuationEscapePattern, "$1");
}

function extractRawDestination(raw: string, type: string): string | null {
  if (type === "def") {
    const marker = raw.indexOf("]:");
    return marker < 0 ? null : raw.slice(marker + 2).trim();
  }
  if (!raw.endsWith(")")) return null;
  const marker = raw.lastIndexOf("](");
  return marker < 0 ? null : raw.slice(marker + 2, -1).trim();
}

function recoverRawHref(token: Token): void {
  const candidate = token as Tokens.Link | Tokens.Image | Tokens.Def;
  const href = candidate.href;
  const raw = typeof candidate.raw === "string" ? candidate.raw : "";
  if (typeof href !== "string" || !raw || !windowsDestinationPattern.test(href)) return;
  if (candidate.title !== null && candidate.title !== undefined) return;

  const destination = extractRawDestination(raw, token.type);
  if (destination === null || !destination || destination.startsWith("<") || destination === href) {
    return;
  }
  if (unescapeCommonMarkPunctuation(destination) !== href) return;

  candidate.href = destination;
}

export const windowsFileLinkEscapeMarkedExtension: MarkedExtension = {
  walkTokens(token: Token) {
    if (token.type === "link" || token.type === "image" || token.type === "def") {
      recoverRawHref(token);
    }
  },
};
