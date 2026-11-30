/**
 * 有界环形缓冲核心：所有 client 诊断 probe 共用的唯一实现。
 *
 * 背景：生产构建下 renderer 日志整体关闭（见 ui/logger.ts），现场/e2e 排查靠 window
 * 上的有界环形缓冲留存证据。此前 ack / interaction-desync / interaction-gap /
 * ui-interaction / session-store 各自复制一份「lazy `??=` + 超限 splice 最旧」逻辑；
 * 这里抽成唯一来源（DRY），新增 probe 一律走它，杜绝各处上限/裁剪口径漂移。
 *
 * 性能契约：push 是常数级（一次对象入数组 + 超限时一次 splice），无 JSON 序列化、
 * 无 React 重渲染、无布局读取；超限丢弃最旧，绝不无界增长。
 */

/**
 * 向 `getWindow()` 返回的宿主上 `key` 指向的数组追加 `entry`，并把长度约束在 `max` 内。
 *
 * - 宿主或 `window` 不存在（Node/测试）时静默返回，调用方无需自行判空。
 * - 数组惰性创建（`??=`），首次写入才分配。
 * - 超限丢弃**最旧**（数组头部），保证最新证据始终在尾部。
 */
export function pushToRing<T>(
  getWindow: () => unknown,
  key: string,
  entry: T,
  max: number,
): void {
  let host: unknown;
  try {
    host = getWindow();
  } catch {
    return;
  }
  if (!host || typeof host !== "object") return;
  const record = host as Record<string, unknown>;
  const existing = record[key];
  const buffer = Array.isArray(existing) ? (existing as T[]) : [];
  buffer.push(entry);
  if (buffer.length > max) {
    buffer.splice(0, buffer.length - max);
  }
  record[key] = buffer;
}

/**
 * 读取宿主上 `key` 指向的环形缓冲（不存在时返回空数组，不分配到宿主上）。
 * 供 `__zcodeDiag.dump()` 这类聚合读取方复用。
 */
export function readRing<T>(getWindow: () => unknown, key: string): readonly T[] {
  let host: unknown;
  try {
    host = getWindow();
  } catch {
    return [];
  }
  if (!host || typeof host !== "object") return [];
  const existing = (host as Record<string, unknown>)[key];
  return Array.isArray(existing) ? (existing as readonly T[]) : [];
}
