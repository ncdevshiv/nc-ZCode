/* eslint-disable max-lines -- ZCorp 设置页把组织设置、看板和 IPC/HTTP 双通道集中在一个 section，拆分会打断加载-保存-轮询的共享状态。 */
import { useCallback, useEffect, useRef, useState } from "react";
import { Copy, RefreshCw } from "lucide-react";
import { Button } from "@/components/ui/button.js";
import { Input } from "@/components/ui/input.js";
import { Switch } from "@/components/ui/switch.js";
import { Select } from "antd";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import { usePlatform } from "@/hooks/usePlatform.js";
import { logger } from "@/logger.js";
import { SettingsGroupCard, SettingsRow } from "@/settings/SettingsPageParts.js";

/**
 * ZCorp 设置分区：公司化 Agent 组织（部门 / 雇佣 / 任务认领 / KNOCK 协作协议）。
 * 数据源是工作区内的 ZCorp org 状态（.nc-tools/org），优先通过 main 进程 IPC
 * （platform.zcorpGetState —— 随 workspace 存活，不依赖外部进程）读取；
 * IPC 不可用（web 端或旧 main）时回退到本地 org server (127.0.0.1:4173)。
 * 视觉上完全复用设置页的 SettingsGroupCard / SettingsRow / 主题 token。
 */

interface OrgSettings {
  general: { defaultModel: string; autonomy: string; discoveryScope: string };
  timing: {
    heartbeatSec: number;
    watcherSec: number;
    knockWindowSec: number;
    leadWindowSec: number;
    leaseTtlSec: number;
  };
  employment: { defaultType: string; warnQuotaPct: number };
  guardrails: { maxActiveAgents: number; dailyBudget: number; reportOnly: boolean };
  memory: { pruningEnabled: boolean; retentionDays: number };
}

interface BoardClaim {
  taskId: string;
  owner?: string;
  department?: string;
  status?: string;
  progress?: number;
  claimedPaths?: string[];
}

const ORG_SERVER = "http://127.0.0.1:4173";

/**
 * board.claims 的形状不变量：必须是数组。看板在磁盘上是 append-only JSONL，
 * 规约后是 keyed Map；原生侧必须用 Object.values 转成数组再返回。
 * 收到非数组时 fail closed 到 [] 并经 logger 留痕，绝不 as 强转后交给 claims.map。
 */
function boardClaimsFrom(value: unknown, source: string): BoardClaim[] {
  if (Array.isArray(value)) {
    return value.filter((claim): claim is BoardClaim => !!claim && typeof claim === "object");
  }
  logger.warn("[zcorp] board.claims is not an array", { source, value });
  return [];
}

async function fetchJson<T>(path: string, init?: RequestInit): Promise<T> {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), 2500);
  try {
    const response = await fetch(`${ORG_SERVER}${path}`, {
      ...init,
      headers: { "content-type": "application/json", ...init?.headers },
      signal: controller.signal,
    });
    if (!response.ok) {
      throw new Error(`org server ${response.status}`);
    }
    return (await response.json()) as T;
  } finally {
    clearTimeout(timer);
  }
}
export function ZCorpSection({ workspacePath }: { workspacePath?: string }) {
  const { intl } = useZCodeIntl();
  const platform = usePlatform();
  const [settings, setSettings] = useState<OrgSettings | null>(null);
  const [claims, setClaims] = useState<BoardClaim[]>([]);
  const [unreachable, setUnreachable] = useState(false);
  const [unreachableDetail, setUnreachableDetail] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [saveFailed, setSaveFailed] = useState(false);
  const [savedTick, setSavedTick] = useState(0);
  const settingsRef = useRef<OrgSettings | null>(null);
  settingsRef.current = settings;

  const load = useCallback(async () => {
    // 首选 main 进程 IPC：随 workspace 存活，无外部进程依赖。
    if (platform.zcorpGetState) {
      try {
        const state = await platform.zcorpGetState(workspacePath ?? "");
        if (state.available && state.settings && typeof state.settings === "object") {
          setSettings(state.settings as OrgSettings);
          setClaims(boardClaimsFrom(state.board?.claims, "ipc-load"));
          setUnreachable(false);
          setUnreachableDetail(null);
          return;
        }
        // available:false 是诚实答案：工作区还没有 .nc-tools/org。
        // 不构造空 settings 冒充健康状态，把原生返回的错误原文透出到引导文案。
        // 不可达文案里的复制命令只作为“未启动 org server”的真实回退手段保留。
        setSettings(null);
        setClaims([]);
        setUnreachableDetail(
          state.available ? "IPC did not return org settings" : (state.error ?? null),
        );
        setUnreachable(true);
        return;
      } catch {
        // IPC 拒绝（web 端/旧 main）→ 落到本地 HTTP org server 回退。
        // 不把 rejection 改写成 available:true 的假结果。
      }
    }
    try {
      const next = await fetchJson<OrgSettings>("/api/settings");
      setSettings(next);
      setUnreachable(false);
      setUnreachableDetail(null);
    } catch (error) {
      setUnreachable(true);
      setUnreachableDetail(error instanceof Error ? error.message : null);
    }
  }, [platform, workspacePath]);

  useEffect(() => {
    void load();
  }, [load]);

  // Self-heal: while the section is open, keep probing until the org server
  // answers. The server may be started after the app (it is workspace-local),
  // so the tab recovers on its own instead of staying in the error state.
  useEffect(() => {
    if (!unreachable) {
      return;
    }
    let cancelled = false;
    let delay = 2000;
    const tick = () => {
      if (cancelled) {
        return;
      }
      void load().finally(() => {
        if (!cancelled) {
          timer = setTimeout(tick, delay);
          delay = Math.min(delay * 2, 15000);
        }
      });
    };
    let timer = setTimeout(tick, delay);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [unreachable, load]);

  useEffect(() => {
    const timer = setInterval(() => {
      const refreshViaIpc = async () => {
        if (platform.zcorpGetState) {
          try {
            const state = await platform.zcorpGetState(workspacePath ?? "");
            if (state.available) {
              setClaims(boardClaimsFrom(state.board?.claims, "ipc-poll"));
              setUnreachable(false);
              setUnreachableDetail(null);
              return;
            }
            // IPC 明确说没有 org 状态：清空看板并展示真实原因，不用旧 claims 冒充实时数据。
            setClaims([]);
            setUnreachable(true);
            setUnreachableDetail(state.error ?? null);
            return;
          } catch {
            // fall through to HTTP polling
          }
        }
        void fetchJson<{ claims: Record<string, BoardClaim> }>("/api/board")
          .then((board) => {
            // HTTP 路径沿用 Object.values（磁盘 reduce 出的是 keyed Map），
            // 但同样校验最终形状，异常输入 fail closed 到 [] 并留痕。
            const rawClaims: unknown = board.claims ?? {};
            setClaims(
              rawClaims && typeof rawClaims === "object"
                ? boardClaimsFrom(Object.values(rawClaims), "http-board")
                : boardClaimsFrom(rawClaims, "http-board"),
            );
            setUnreachable(false);
            setUnreachableDetail(null);
          })
          .catch(() => {
            setClaims([]);
          });
      };
      void refreshViaIpc();
    }, 5000);
    return () => clearInterval(timer);
  }, [platform, workspacePath]);

  const patch = useCallback((mutate: (draft: OrgSettings) => OrgSettings) => {
    const current = settingsRef.current;
    if (current) {
      setSettings(mutate(structuredClone(current)));
    }
  }, []);

  const save = useCallback(async () => {
    const current = settingsRef.current;
    if (!current) {
      return;
    }
    setSaving(true);
    setSaveFailed(false);
    // 保存走同一个数据通道：IPC 可用时经 main 进程直写工作区 org 状态；
    // 否则回退到本地 org server。两条路径写的都是 .nc-tools/org/org-settings.json。
    try {
      if (platform.zcorpSaveState) {
        try {
          const result = await platform.zcorpSaveState(workspacePath ?? "", current);
          if (result.available && result.settings && typeof result.settings === "object") {
            setSettings(result.settings as OrgSettings);
            setSavedTick((tick) => tick + 1);
            return;
          }
          // available:false 是原生侧“没写进去/没有 org 状态”的诚实回答：
          // 保留 saveFailed，不推进 savedTick，也不回退到会伪造成功的本地路径。
          setSaveFailed(true);
          return;
        } catch {
          // IPC 拒绝才落到 HTTP org server；available:false 不是“通道不可用”。
        }
      }
      try {
        const saved = await fetchJson<OrgSettings>("/api/settings", {
          method: "POST",
          body: JSON.stringify(current),
        });
        setSettings(saved);
        setSavedTick((tick) => tick + 1);
      } catch {
        setSaveFailed(true);
      }
    } finally {
      // 所有分支（包括 IPC 提前 return）都必须释放 saving，否则按钮永久禁用。
      setSaving(false);
    }
  }, [platform, workspacePath]);

  const numberInput = (value: number, onChange: (next: number) => void) => (
    <Input
      type="number"
      className="w-32 text-right"
      value={String(value)}
      onChange={(event) => onChange(Number(event.currentTarget.value || 0))}
    />
  );

  const selectInput = (
    value: string,
    options: Array<{ value: string; label: string }>,
    onChange: (next: string) => void,
  ) => (
    <Select
      size="middle"
      className="w-56 min-w-0"
      value={value}
      onChange={onChange}
      options={options}
    />
  );

  if (unreachable || !settings) {
    const startCommand = "node scripts/corp/settings-server.mjs";
    return (
      <div className="min-w-0 space-y-6" data-testid="settings-zcorp-section">
        <div
          role="alert"
          className="space-y-3 rounded-lg border border-destructive/30 bg-destructive/10 px-3 py-3 text-ui-base text-destructive"
          data-testid="settings-zcorp-server-down"
        >
          <div>{intl.formatMessage({ id: "settings.zcorp.serverDown" })}</div>
          {unreachableDetail ? (
            // 把 IPC/HTTP 的真实失败原因透出，避免“服务不可达”文案掩盖 available:false 的事实。
            <div
              className="text-ui-sm text-foreground-subtle"
              data-testid="settings-zcorp-unreachable-detail"
            >
              {unreachableDetail}
            </div>
          ) : null}
          <div className="flex items-center gap-2">
            <code className="rounded bg-surface px-1.5 py-0.5 text-ui-sm text-foreground">
              {startCommand}
            </code>
            <Button
              variant="outline"
              size="sm"
              onClick={() => {
                void navigator.clipboard?.writeText(`cd <workspace> && ${startCommand}`);
              }}
              data-testid="settings-zcorp-copy-command"
            >
              <Copy className="size-3.5" />
              {intl.formatMessage({ id: "settings.zcorp.copy" })}
            </Button>
          </div>
          <div className="text-ui-sm text-foreground-subtle">
            {intl.formatMessage({ id: "settings.zcorp.serverDownHint" })}
          </div>
        </div>
        <Button variant="outline" onClick={() => void load()}>
          <RefreshCw className="size-3.5" />
          {intl.formatMessage({ id: "settings.zcorp.retry" })}
        </Button>
      </div>
    );
  }

  return (
    <div className="min-w-0 space-y-6" data-testid="settings-zcorp-section">
      <div className="text-ui-base text-foreground-subtle">
        {intl.formatMessage({ id: "settings.zcorp.description" })}
      </div>

      {saveFailed ? (
        <div
          role="alert"
          className="rounded-lg border border-destructive/30 bg-destructive/10 px-3 py-2 text-ui-base text-destructive"
        >
          {intl.formatMessage({ id: "settings.zcorp.saveFailed" })}
        </div>
      ) : null}

      <SettingsGroupCard>
        <SettingsRow
          label={intl.formatMessage({ id: "settings.zcorp.defaultModel" })}
          description={intl.formatMessage({ id: "settings.zcorp.defaultModelDescription" })}
          control={
            <Input
              className="w-56"
              placeholder="(session default)"
              value={settings.general.defaultModel}
              onChange={(event) =>
                patch((draft) => {
                  draft.general.defaultModel = event.currentTarget.value;
                  return draft;
                })
              }
            />
          }
        />
        <SettingsRow
          label={intl.formatMessage({ id: "settings.zcorp.autonomy" })}
          control={selectInput(
            settings.general.autonomy,
            [
              { value: "full", label: intl.formatMessage({ id: "settings.zcorp.autonomy.full" }) },
              {
                value: "guided",
                label: intl.formatMessage({ id: "settings.zcorp.autonomy.guided" }),
              },
            ],
            (next) =>
              patch((draft) => {
                draft.general.autonomy = next;
                return draft;
              }),
          )}
        />
        <SettingsRow
          label={intl.formatMessage({ id: "settings.zcorp.discoveryScope" })}
          control={selectInput(
            settings.general.discoveryScope,
            [
              {
                value: "workspace",
                label: intl.formatMessage({ id: "settings.zcorp.discovery.workspace" }),
              },
              { value: "off", label: intl.formatMessage({ id: "settings.zcorp.discovery.off" }) },
            ],
            (next) =>
              patch((draft) => {
                draft.general.discoveryScope = next;
                return draft;
              }),
          )}
        />
      </SettingsGroupCard>

      <h3 className="text-ui-base font-semibold text-foreground">
        {intl.formatMessage({ id: "settings.zcorp.timing" })}
      </h3>
      <SettingsGroupCard>
        <SettingsRow
          label={intl.formatMessage({ id: "settings.zcorp.heartbeat" })}
          control={numberInput(settings.timing.heartbeatSec, (next) =>
            patch((draft) => {
              draft.timing.heartbeatSec = next;
              return draft;
            }),
          )}
        />
        <SettingsRow
          label={intl.formatMessage({ id: "settings.zcorp.watcher" })}
          control={numberInput(settings.timing.watcherSec, (next) =>
            patch((draft) => {
              draft.timing.watcherSec = next;
              return draft;
            }),
          )}
        />
        <SettingsRow
          label={intl.formatMessage({ id: "settings.zcorp.knockWindow" })}
          control={numberInput(settings.timing.knockWindowSec, (next) =>
            patch((draft) => {
              draft.timing.knockWindowSec = next;
              return draft;
            }),
          )}
        />
        <SettingsRow
          label={intl.formatMessage({ id: "settings.zcorp.leadWindow" })}
          control={numberInput(settings.timing.leadWindowSec, (next) =>
            patch((draft) => {
              draft.timing.leadWindowSec = next;
              return draft;
            }),
          )}
        />
        <SettingsRow
          label={intl.formatMessage({ id: "settings.zcorp.lease" })}
          control={numberInput(settings.timing.leaseTtlSec, (next) =>
            patch((draft) => {
              draft.timing.leaseTtlSec = next;
              return draft;
            }),
          )}
        />
      </SettingsGroupCard>

      <h3 className="text-ui-base font-semibold text-foreground">
        {intl.formatMessage({ id: "settings.zcorp.employment" })}
      </h3>
      <SettingsGroupCard>
        <SettingsRow
          label={intl.formatMessage({ id: "settings.zcorp.defaultType" })}
          control={selectInput(
            settings.employment.defaultType,
            ["permanent", "contract", "temp", "rental"].map((value) => ({
              value,
              label: intl.formatMessage({ id: `settings.zcorp.type.${value}` }),
            })),
            (next) =>
              patch((draft) => {
                draft.employment.defaultType = next;
                return draft;
              }),
          )}
        />
        <SettingsRow
          label={intl.formatMessage({ id: "settings.zcorp.warnQuota" })}
          control={numberInput(settings.employment.warnQuotaPct, (next) =>
            patch((draft) => {
              draft.employment.warnQuotaPct = next;
              return draft;
            }),
          )}
        />
      </SettingsGroupCard>

      <h3 className="text-ui-base font-semibold text-foreground">
        {intl.formatMessage({ id: "settings.zcorp.guardrails" })}
      </h3>
      <SettingsGroupCard>
        <SettingsRow
          label={intl.formatMessage({ id: "settings.zcorp.maxActiveAgents" })}
          description={intl.formatMessage({ id: "settings.zcorp.maxActiveAgentsDescription" })}
          control={numberInput(settings.guardrails.maxActiveAgents, (next) =>
            patch((draft) => {
              draft.guardrails.maxActiveAgents = next;
              return draft;
            }),
          )}
        />
        <SettingsRow
          label={intl.formatMessage({ id: "settings.zcorp.dailyBudget" })}
          description={intl.formatMessage({ id: "settings.zcorp.dailyBudgetDescription" })}
          control={numberInput(settings.guardrails.dailyBudget, (next) =>
            patch((draft) => {
              draft.guardrails.dailyBudget = next;
              return draft;
            }),
          )}
        />
        <SettingsRow
          label={intl.formatMessage({ id: "settings.zcorp.reportOnly" })}
          control={
            <Switch
              checked={settings.guardrails.reportOnly}
              onCheckedChange={(checked) =>
                patch((draft) => {
                  draft.guardrails.reportOnly = checked;
                  return draft;
                })
              }
            />
          }
        />
      </SettingsGroupCard>

      <h3 className="text-ui-base font-semibold text-foreground">
        {intl.formatMessage({ id: "settings.zcorp.memory" })}
      </h3>
      <SettingsGroupCard>
        <SettingsRow
          label={intl.formatMessage({ id: "settings.zcorp.pruning" })}
          control={
            <Switch
              checked={settings.memory.pruningEnabled}
              onCheckedChange={(checked) =>
                patch((draft) => {
                  draft.memory.pruningEnabled = checked;
                  return draft;
                })
              }
            />
          }
        />
        <SettingsRow
          label={intl.formatMessage({ id: "settings.zcorp.retention" })}
          control={numberInput(settings.memory.retentionDays, (next) =>
            patch((draft) => {
              draft.memory.retentionDays = next;
              return draft;
            }),
          )}
        />
      </SettingsGroupCard>

      <div className="flex items-center justify-between">
        <h3 className="text-ui-base font-semibold text-foreground">
          {intl.formatMessage({ id: "settings.zcorp.board" })}
        </h3>
        <div className="flex items-center gap-2">
          {savedTick > 0 ? (
            <span className="text-ui-sm text-foreground-subtle">
              {intl.formatMessage({ id: "settings.zcorp.saved" })}
            </span>
          ) : null}
          <Button variant="outline" onClick={() => void save()} disabled={saving}>
            <RefreshCw className="size-3.5" />
            {intl.formatMessage({ id: saving ? "settings.zcorp.saving" : "settings.zcorp.save" })}
          </Button>
        </div>
      </div>
      <div className="min-w-0 rounded-xl border border-card-border">
        <div className="hidden grid-cols-[minmax(0,1fr)_minmax(0,0.8fr)_minmax(0,0.8fr)_120px_80px_minmax(0,1.2fr)] rounded-t-xl bg-surface px-4 py-3 text-ui-sm text-foreground-subtle sm:grid">
          <span>{intl.formatMessage({ id: "settings.zcorp.col.task" })}</span>
          <span>{intl.formatMessage({ id: "settings.zcorp.col.owner" })}</span>
          <span>{intl.formatMessage({ id: "settings.zcorp.col.dept" })}</span>
          <span>{intl.formatMessage({ id: "settings.zcorp.col.status" })}</span>
          <span>{intl.formatMessage({ id: "settings.zcorp.col.progress" })}</span>
          <span>{intl.formatMessage({ id: "settings.zcorp.col.paths" })}</span>
        </div>
        {claims.length === 0 ? (
          <div className="border-t border-border px-4 py-8 text-center text-ui-sm text-foreground-subtle">
            {intl.formatMessage({ id: "settings.zcorp.boardEmpty" })}
          </div>
        ) : (
          claims.map((claim) => (
            <div
              key={claim.taskId}
              className="grid grid-cols-2 gap-2 border-t border-border px-4 py-3 text-ui-sm text-foreground sm:grid-cols-[minmax(0,1fr)_minmax(0,0.8fr)_minmax(0,0.8fr)_120px_80px_minmax(0,1.2fr)] sm:gap-0"
            >
              <span className="font-medium">{claim.taskId}</span>
              <span className="text-foreground-subtle">{claim.owner ?? "—"}</span>
              <span className="text-foreground-subtle">{claim.department ?? "—"}</span>
              <span className="text-foreground-subtle">{claim.status ?? "—"}</span>
              <span className="tabular-nums text-foreground-subtle">{claim.progress ?? 0}%</span>
              <span className="truncate text-foreground-subtle">
                {(claim.claimedPaths ?? []).join(", ")}
              </span>
            </div>
          ))
        )}
      </div>
    </div>
  );
}
