/**
 * antd / @ant-design/x 的 locale 子路径在 nodenext 下被视为 CJS 包，
 * 默认导出在类型层表现为 `{ default: Locale }`；运行时 bundler 又按真实
 * ESM 文件解析。在这里统一做一次互操作，避免各调用点重复断言。
 */
import type { Locale as XLocale } from "@ant-design/x/locale/index.js";
import * as antdEnUSModule from "antd/locale/en_US.js";
import * as antdZhCNModule from "antd/locale/zh_CN.js";
import * as xEnUSModule from "@ant-design/x/locale/en_US.js";
import * as xZhCNModule from "@ant-design/x/locale/zh_CN.js";

function interopDefault<T>(module: { default?: T } | T): T {
  return module && typeof module === "object" && "default" in module
    ? (module as { default: T }).default
    : (module as T);
}

export const zcodeXLocaleZhCN = {
  ...(interopDefault(antdZhCNModule) as object),
  ...(interopDefault(xZhCNModule) as object),
  locale: "zh-cn",
} as XLocale;

export const zcodeXLocaleEnUS = {
  ...(interopDefault(antdEnUSModule) as object),
  ...(interopDefault(xEnUSModule) as object),
  locale: "en-us",
} as XLocale;
