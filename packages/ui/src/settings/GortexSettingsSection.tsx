import { useCallback, useEffect, useRef, useState } from "react";
import type { GortexStatus } from "@zcode/shared";
import { LoaderCircle, RefreshCw } from "lucide-react";
import { Badge } from "@/components/ui/badge.js";
import { Button } from "@/components/ui/button.js";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import { usePlatform } from "@/hooks/usePlatform.js";
import { logger } from "@/logger.js";
import { SettingsGroupCard, SettingsRow } from "@/settings/SettingsPageParts.js";

function formatCount(value: number | undefined): string {
  if (typeof value !== "number") return "—";
  return value.toLocaleString();
}

/**
 * Gortex 管理仪表盘（specs/gortex-integration.md）。
 * 状态唯一来源是本机 gortex CLI（经桌面 shell 桥接），此处只读投影 + 命令入口；
 * 不复制到 zustand —— 无跨界面同步需求，挂载刷新 + 手动刷新即可。
 */
export function GortexSettingsSection() {
  const { intl } = useZCodeIntl();
  const platform = usePlatform();
  const supported = typeof platform.gortexGetStatus === "function";
  const requestRef = useRef(0);
  const [status, setStatus] = useState<GortexStatus | null>(null);
  const [loading, setLoading] = useState(false);
  const [actionPending, setActionPending] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    if (!platform.gortexGetStatus) return;
    const request = requestRef.current + 1;
    requestRef.current = request;
    setLoading(true);
    try {
      const next = await platform.gortexGetStatus();
      if (requestRef.current !== request) return;
      setStatus(next);
    } catch (error) {
      if (requestRef.current !== request) return;
      logger.warn("gortex status refresh failed", { error: String(error) });
    } finally {
      if (requestRef.current === request) setLoading(false);
    }
  }, [platform]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const runAction = useCallback(
    async (key: string, action: () => Promise<{ ok: boolean; detail: string }>) => {
      setActionPending(key);
      setActionError(null);
      try {
        const result = await action();
        if (!result.ok) setActionError(result.detail);
      } catch (error) {
        setActionError(String(error));
      } finally {
        setActionPending(null);
        void refresh();
      }
    },
    [refresh],
  );

  if (!supported) {
    return (
      <div className="space-y-4">
        <SettingsGroupCard>
          <SettingsRow
            label={intl.formatMessage({ id: "settings.gortex.unsupported.title" })}
            description={intl.formatMessage({
              id: "settings.gortex.unsupported.description",
            })}
            control={<Badge variant="outline">—</Badge>}
          />
        </SettingsGroupCard>
      </div>
    );
  }

  const installing = actionPending === "install";
  const missing = status?.state === "missing";
  const daemonBusy = actionPending === "daemon";

  // 传输层不支持该能力（NC-UI 运行时）与平台方法缺失走同一条 unsupported 文案。
  if (status?.state === "unsupported") {
    return (
      <div className="space-y-4">
        <SettingsGroupCard>
          <SettingsRow
            label={intl.formatMessage({ id: "settings.gortex.unsupported.title" })}
            description={intl.formatMessage({
              id: "settings.gortex.unsupported.description",
            })}
            control={<Badge variant="outline">—</Badge>}
          />
        </SettingsGroupCard>
      </div>
    );
  }

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-end gap-2">
        {actionError ? (
          <span className="min-w-0 flex-1 truncate text-ui-sm text-destructive">{actionError}</span>
        ) : null}
        <Button
          type="button"
          variant="outline"
          size="sm"
          disabled={loading || actionPending !== null}
          onClick={() => void refresh()}
        >
          {loading ? (
            <LoaderCircle className="size-4 animate-spin" aria-hidden="true" />
          ) : (
            <RefreshCw className="size-4" aria-hidden="true" />
          )}
          {intl.formatMessage({ id: "settings.gortex.refresh" })}
        </Button>
      </div>

      {missing ? (
        <SettingsGroupCard>
          <SettingsRow
            label={intl.formatMessage({ id: "settings.gortex.missing.title" })}
            description={intl.formatMessage({
              id: "settings.gortex.missing.description",
            })}
            control={
              <Button
                type="button"
                size="sm"
                disabled={installing}
                onClick={() => void runAction("install", () => platform.gortexInstall!())}
              >
                {installing ? (
                  <LoaderCircle className="size-4 animate-spin" aria-hidden="true" />
                ) : null}
                {intl.formatMessage({ id: "settings.gortex.install" })}
              </Button>
            }
          />
        </SettingsGroupCard>
      ) : null}

      {status?.state === "installed" ? (
        <>
          <SettingsGroupCard>
            <SettingsRow
              label={intl.formatMessage({ id: "settings.gortex.version" })}
              description={status.binaryPath}
              control={<Badge variant="outline">{status.version ?? "—"}</Badge>}
            />
            <SettingsRow
              label={intl.formatMessage({ id: "settings.gortex.agentIntegration" })}
              description={intl.formatMessage({
                id: "settings.gortex.agentIntegration.description",
              })}
              control={
                <Badge variant="secondary">
                  {intl.formatMessage({ id: "settings.gortex.agentIntegration.on" })}
                </Badge>
              }
            />
          </SettingsGroupCard>

          <SettingsGroupCard>
            <SettingsRow
              label={intl.formatMessage({ id: "settings.gortex.daemon" })}
              description={
                status.daemonState ?? intl.formatMessage({ id: "settings.gortex.daemon.unknown" })
              }
              control={
                <div className="flex items-center justify-end gap-2">
                  <Badge variant={status.daemonRunning ? "secondary" : "outline"}>
                    {status.daemonRunning
                      ? intl.formatMessage({ id: "settings.gortex.daemon.running" })
                      : intl.formatMessage({ id: "settings.gortex.daemon.stopped" })}
                  </Badge>
                  {status.daemonRunning ? (
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      disabled={daemonBusy}
                      onClick={() =>
                        void runAction("daemon", () => platform.gortexDaemon!("restart"))
                      }
                    >
                      {intl.formatMessage({ id: "settings.gortex.daemon.restart" })}
                    </Button>
                  ) : (
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      disabled={daemonBusy}
                      onClick={() =>
                        void runAction("daemon", () => platform.gortexDaemon!("start"))
                      }
                    >
                      {daemonBusy ? (
                        <LoaderCircle className="size-4 animate-spin" aria-hidden="true" />
                      ) : null}
                      {intl.formatMessage({ id: "settings.gortex.daemon.start" })}
                    </Button>
                  )}
                </div>
              }
            />
          </SettingsGroupCard>

          <SettingsGroupCard>
            <div className="px-4 pb-1 pt-3 text-ui-sm font-medium text-foreground-subtle">
              {intl.formatMessage({ id: "settings.gortex.repos" })}
            </div>
            {status.repos.length === 0 ? (
              <div className="px-4 pb-3 pt-1 text-ui-sm text-foreground-subtlest">
                {intl.formatMessage({ id: "settings.gortex.repos.empty" })}
              </div>
            ) : (
              status.repos.map((repo) => (
                <SettingsRow
                  key={repo.name}
                  label={repo.name}
                  description={intl.formatMessage(
                    { id: "settings.gortex.repos.stats" },
                    {
                      nodes: formatCount(repo.nodes),
                      edges: formatCount(repo.edges),
                    },
                  )}
                  control={
                    <Badge variant="outline">
                      {intl.formatMessage({ id: "settings.gortex.repos.tracked" })}
                    </Badge>
                  }
                />
              ))
            )}
          </SettingsGroupCard>
        </>
      ) : null}
    </div>
  );
}
