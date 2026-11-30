import { resolveMarkdownFileLink, type MarkdownFileLinkResolveOptions } from "@/lib/markdownFileLink.js";
import { joinFilePath } from "@/lib/path.js";

export interface InlineCodeFileLink {
  /** 原始行内代码文本（含可选 `:line` 后缀），用作展示与打开回传的 href。 */
  href: string;
  /** 解析后的本地路径（绝对路径或 workspace 内路径）。 */
  path: string;
}

export type ResolveInlineCodeFileLinkOptions = MarkdownFileLinkResolveOptions;

// 行内代码里的文件引用判定是纯启发式：目标是让 `docs/specs/zvec-memory.md`、
// `resources/glm`、`G:\repo\app.py` 这类路径可点击，同时不把普通标识符
// （`recallZvecMemoryHits`）、成员访问（`process.env`）、命令/表达式变成链接。
// 因此：带路径分隔符的 token 直接放行；单段 token 只放行常见扩展名/点文件/约定文件名。
const KNOWN_FILE_EXTENSIONS = new Set([
  // 脚本 / 编程语言
  "ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs", "py", "pyw", "ipynb", "rs", "go",
  "java", "kt", "kts", "scala", "swift", "dart", "c", "h", "cpp", "cc", "cxx", "hpp", "hh",
  "cs", "rb", "php", "pl", "pm", "lua", "r", "jl", "ex", "exs", "erl", "hrl", "hs", "lhs",
  "ml", "mli", "fs", "fsx", "fsi", "clj", "cljs", "cljc", "edn", "groovy", "gradle", "vb",
  "vbs", "zig", "nim", "v", "sol", "proto", "graphql", "gql", "vue", "svelte", "astro",
  "pas", "d", "cr", "elm", "gleam", "wat", "mlir",
  // Web
  "html", "htm", "xhtml", "css", "scss", "sass", "less", "styl", "pcss",
  // 文档
  "md", "mdx", "markdown", "txt", "text", "rst", "adoc", "asciidoc", "tex", "bib", "org",
  // 数据 / 配置
  "json", "json5", "jsonc", "jsonl", "ndjson", "yaml", "yml", "toml", "ini", "cfg", "conf",
  "config", "xml", "plist", "properties", "lock", "editorconfig", "gitignore", "gitattributes",
  "npmrc", "nvmrc", "babelrc", "eslintrc", "prettierrc", "stylelintrc", "dockerignore",
  // Shell
  "sh", "bash", "zsh", "fish", "ksh", "csh", "ps1", "psm1", "psd1", "bat", "cmd",
  // 图片
  "png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "svg", "tif", "tiff", "avif", "heic",
  "heif", "psd", "eps",
  // 音视频
  "mp4", "mov", "webm", "mkv", "avi", "m4v", "flv", "wmv", "mpg", "mpeg", "mp3", "wav",
  "flac", "ogg", "oga", "opus", "m4a", "aac", "aiff", "mid", "midi",
  // Office / 二进制文档
  "pdf", "doc", "docx", "dot", "dotx", "xls", "xlsx", "xlsm", "ppt", "pptx", "pot", "potx",
  "odt", "ods", "odp", "rtf", "csv", "tsv", "parquet", "vsd",
  // 压缩包 / 产物
  "zip", "tar", "gz", "bz2", "xz", "zst", "lz4", "rar", "7z", "jar", "war", "ear", "whl",
  "gem", "vsix", "apk", "aab", "ipa", "dmg", "pkg", "deb", "rpm", "appimage", "exe", "dll",
  "so", "dylib", "bin", "iso", "img", "wasm", "node", "pdb", "class",
  // 其它工程文件
  "sql", "patch", "diff", "sum", "mod", "tf", "tfvars", "hcl", "prisma",
]);

// 常见无扩展名文件（大小写不敏感）；带扩展名的 `Dockerfile` 等走扩展名分支。
const KNOWN_EXTENSIONLESS_FILE_NAMES = new Set([
  "readme", "license", "licence", "makefile", "dockerfile", "gemfile", "rakefile",
  "jenkinsfile", "vagrantfile", "brewfile", "procfile", "codeowners", "changelog",
  "contributing", "security", "notice", "authors", "contributors", "funding",
]);

// 只放行“可能出现在路径里”的字符；空格、引号、括号、通配符、运算符等
// 一律拒绝，避免把命令、代码片段、globs 误判成文件。
const INLINE_CODE_FILE_TOKEN_RE = /^[\p{L}\p{N}_.\-/\\:~]+$/u;
// 2 个以上字母的 `scheme:` 前缀按 URL 处理（mailto:/https:/file: 等）；
// Windows 盘符 `C:` 只有一个字母，不受影响。
const INLINE_CODE_PROTOCOL_RE = /^[a-zA-Z][a-zA-Z\d+.-]+:/;
const INLINE_CODE_DOTFILE_RE = /^\.[\p{L}\p{N}][\p{L}\p{N}_.-]{1,23}$/u;
const INLINE_CODE_LETTER_RE = /\p{L}/u;

function cleanInlineCodeCandidate(candidate: string): string {
  return candidate
    .trim()
    .replace(/[.,;!?，。！？；：、]+$/, "")
    .replace(/:\d+(?::\d+)?$/, "");
}

function looksLikeInlineCodeFilePath(token: string): boolean {
  if (token.includes("/") || token.includes("\\")) {
    // 带分隔符即视为路径（含目录引用，如 `resources/glm`）；目录/文件类型交给打开时 stat。
    return true;
  }
  if (KNOWN_EXTENSIONLESS_FILE_NAMES.has(token.toLowerCase())) {
    return true;
  }
  if (INLINE_CODE_DOTFILE_RE.test(token)) {
    return true;
  }
  const extension = token.match(/\.([A-Za-z0-9]+)$/)?.[1];
  return Boolean(extension && KNOWN_FILE_EXTENSIONS.has(extension.toLowerCase()));
}

export function resolveInlineCodeFileLink(
  workspacePath: string | undefined,
  codeText: string,
  options: ResolveInlineCodeFileLinkOptions = {},
): InlineCodeFileLink | null {
  const candidate = codeText.trim();
  if (!workspacePath || candidate.length < 4 || candidate.length > 300) {
    return null;
  }
  if (/\s/.test(candidate) || INLINE_CODE_PROTOCOL_RE.test(candidate)) {
    return null;
  }
  if (!INLINE_CODE_FILE_TOKEN_RE.test(candidate) || !INLINE_CODE_LETTER_RE.test(candidate)) {
    return null;
  }

  const cleanedCandidate = cleanInlineCodeCandidate(candidate);
  if (!cleanedCandidate || !looksLikeInlineCodeFilePath(cleanedCandidate)) {
    return null;
  }

  // 路径归一化复用 markdown 链接的同一套语义：相对路径拼 workspace、
  // `~` 拼 Home、Windows 盘符/UNC 原样保留；行号后缀在解析期拆掉。
  const directLink = resolveMarkdownFileLink(workspacePath, candidate, options);
  if (directLink) {
    return { href: candidate, path: directLink.path };
  }

  // `~` 是 Home-relative 语义；Home 未注入或 `~user/` 命名空间不支持时失败关闭，
  // 不能继续走 `./` 兜底把字面 `~` 拼进 workspace 路径。
  if (/^~(?:[\\/]|[^\\/]+[\\/])/.test(cleanedCandidate)) {
    return null;
  }

  if (!cleanedCandidate.includes("/") && !cleanedCandidate.includes("\\")) {
    return { href: candidate, path: joinFilePath(workspacePath, cleanedCandidate) };
  }

  const relativeLink = resolveMarkdownFileLink(workspacePath, `./${cleanedCandidate}`, options);
  return relativeLink ? { href: candidate, path: relativeLink.path } : null;
}
