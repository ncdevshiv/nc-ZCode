import { useCallback, useEffect, useRef, useState } from "react";
import { type IZvecService, type ZvecCollectionSummary, type ZvecStatus } from "@zcode/services";
import {
  TID_SETTINGS_ZVEC_CREATE_BUTTON,
  TID_SETTINGS_ZVEC_DROP_BUTTON,
  TID_SETTINGS_ZVEC_SWITCH,
} from "@zcode/shared";
import { Loader2, Plus, RefreshCw, Trash2 } from "lucide-react";
import { Button } from "@/components/ui/button.js";
import { Input } from "@/components/ui/input.js";
import { Badge } from "@/components/ui/badge.js";
import { Switch } from "@/components/ui/switch.js";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import { SettingsGroupCard, SettingsRow } from "@/settings/SettingsPageParts.js";

type ZvecCatalogService = Pick<IZvecService, "getStatus" | "createCollection" | "dropCollection">;

function getErrorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export function ZvecSettingsSection({
  zvecEnabled,
  zvecService,
  onZvecEnabledChange,
}: {
  zvecEnabled: boolean;
  zvecService: ZvecCatalogService;
  onZvecEnabledChange: (enabled: boolean) => Promise<void>;
}) {
  const { intl, locale } = useZCodeIntl();
  const requestRef = useRef(0);
  const [status, setStatus] = useState<ZvecStatus | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [updatedAt, setUpdatedAt] = useState<number | null>(null);
  const [newName, setNewName] = useState("");
  const [creating, setCreating] = useState(false);
  const [pendingDrop, setPendingDrop] = useState<string | null>(null);

  const refresh = useCallback(async (): Promise<ZvecStatus | null> => {
    const request = requestRef.current + 1;
    requestRef.current = request;
    setLoading(true);
    setError(null);
    try {
      const next = await zvecService.getStatus();
      if (requestRef.current !== request) return null;
      setStatus(next);
      setUpdatedAt(Date.now());
      return next;
    } catch (cause) {
      if (requestRef.current !== request) return null;
      setError(getErrorMessage(cause));
      return null;
    } finally {
      if (requestRef.current === request) setLoading(false);
    }
  }, [zvecService]);

  useEffect(() => {
    if (zvecEnabled) {
      void refresh();
      return;
    }
    requestRef.current += 1;
    setStatus(null);
    setError(null);
  }, [refresh, zvecEnabled]);

  // 实时状态：页面可见时每 5s 轮询一次集合/嵌入状态；隐藏页签不产生无谓请求。
  useEffect(() => {
    if (!zvecEnabled) return;
    const timer = window.setInterval(() => {
      if (document.visibilityState === "visible") {
        void refresh();
      }
    }, 5_000);
    return () => window.clearInterval(timer);
  }, [refresh, zvecEnabled]);

  const handleCreate = useCallback(async () => {
    const name = newName.trim().toLowerCase();
    if (!name || creating) return;
    setCreating(true);
    setError(null);
    try {
      await zvecService.createCollection({ name });
      setNewName("");
      await refresh();
    } catch (cause) {
      setError(getErrorMessage(cause));
    } finally {
      setCreating(false);
    }
  }, [creating, newName, refresh, zvecService]);

  const handleDrop = useCallback(
    async (name: string) => {
      if (pendingDrop !== name) {
        setPendingDrop(name);
        return;
      }
      setPendingDrop(null);
      setError(null);
      try {
        await zvecService.dropCollection({ name });
        await refresh();
      } catch (cause) {
        setError(getErrorMessage(cause));
      }
    },
    [pendingDrop, refresh, zvecService],
  );

  const collections: readonly ZvecCollectionSummary[] = status?.collections ?? [];
  const embedding = status?.embedding;

  return (
    <div className="space-y-6">
      <SettingsGroupCard>
        <SettingsRow
          label={intl.formatMessage({ id: "settings.zvec.title" })}
          description={intl.formatMessage({ id: "settings.zvec.description" })}
          control={
            <Switch
              aria-label={intl.formatMessage({ id: "settings.zvec.title" })}
              checked={zvecEnabled}
              data-testid={TID_SETTINGS_ZVEC_SWITCH}
              onCheckedChange={(checked) => {
                void onZvecEnabledChange(checked);
              }}
            />
          }
        />
      </SettingsGroupCard>

      {!zvecEnabled ? null : (
        <>
          {error ? (
            <div className="rounded-xl border border-destructive/40 bg-transparent px-4 py-3 text-ui-base text-destructive">
              {error}
            </div>
          ) : null}
          <SettingsGroupCard>
            <div className="flex items-center justify-between gap-3 px-4 py-3">
              <div className="min-w-0">
                <p className="flex items-center gap-2 text-ui-base text-foreground">
                  {intl.formatMessage({ id: "settings.zvec.embedding" })}
                  <span
                    className="inline-flex items-center gap-1 rounded-full bg-surface px-1.5 py-0.5 text-ui-2xs text-foreground-subtle"
                    title={intl.formatMessage({ id: "settings.zvec.liveDescription" })}
                  >
                    <span
                      className="size-1.5 animate-pulse rounded-full bg-success"
                      aria-hidden="true"
                    />
                    {intl.formatMessage({ id: "settings.zvec.live" })}
                  </span>
                </p>
                <p className="mt-1 break-all font-mono text-ui-sm text-foreground-subtle">
                  {embedding?.model ?? "—"}
                </p>
                {updatedAt ? (
                  <p className="mt-1 text-ui-sm text-foreground-subtlest">
                    {intl.formatMessage(
                      { id: "settings.zvec.updatedAt" },
                      {
                        time: new Intl.DateTimeFormat(locale, {
                          hour: "2-digit",
                          minute: "2-digit",
                          second: "2-digit",
                        }).format(updatedAt),
                      },
                    )}
                  </p>
                ) : null}
              </div>
              <div className="flex shrink-0 items-center gap-2">
                {loading ? <Loader2 className="size-3.5 animate-spin" aria-hidden="true" /> : null}
                {embedding ? (
                  <Badge
                    variant={embedding.status === "ready" ? "secondary" : "destructive"}
                    title={embedding.reason}
                  >
                    {intl.formatMessage(
                      { id: "settings.zvec.embeddingStatus" },
                      { status: embedding.status },
                    )}
                  </Badge>
                ) : null}
                {embedding?.dimension ? (
                  <Badge variant="outline">
                    {intl.formatMessage(
                      { id: "settings.zvec.dimension" },
                      { dimension: String(embedding.dimension) },
                    )}
                  </Badge>
                ) : null}
              </div>
            </div>
            {status?.runtime === "desktop_only" ? (
              <p className="border-t border-border px-4 py-2 text-ui-sm text-foreground-subtle">
                {intl.formatMessage({ id: "settings.zvec.desktopOnly" })}
              </p>
            ) : null}
          </SettingsGroupCard>

          <SettingsGroupCard>
            <div className="flex flex-wrap items-center justify-between gap-3 px-4 py-3">
              <span className="text-ui-base text-foreground-subtle">
                {intl.formatMessage({ id: "settings.zvec.collections" })}
              </span>
              <div className="flex items-center gap-2">
                <Button
                  type="button"
                  variant="ghost"
                  size="sm"
                  onClick={() => void refresh()}
                  aria-label={intl.formatMessage({ id: "settings.zvec.refresh" })}
                >
                  <RefreshCw className="size-3.5" aria-hidden="true" />
                  {intl.formatMessage({ id: "settings.zvec.refresh" })}
                </Button>
              </div>
            </div>
            <div className="flex flex-wrap items-center gap-2 border-t border-border px-4 py-3">
              <Input
                className="max-w-64 font-mono"
                placeholder={intl.formatMessage({ id: "settings.zvec.newCollectionPlaceholder" })}
                value={newName}
                onChange={(event) => setNewName(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter") void handleCreate();
                }}
              />
              <Button
                type="button"
                variant="secondary"
                size="sm"
                disabled={!newName.trim() || creating}
                data-testid={TID_SETTINGS_ZVEC_CREATE_BUTTON}
                onClick={() => void handleCreate()}
              >
                {creating ? <Loader2 className="size-3.5 animate-spin" aria-hidden="true" /> : null}
                <Plus className="size-3.5" aria-hidden="true" />
                {intl.formatMessage({ id: "settings.zvec.create" })}
              </Button>
            </div>
            {collections.length === 0 ? (
              <p className="border-t border-border px-4 py-4 text-ui-base text-foreground-subtle">
                {intl.formatMessage({ id: "settings.zvec.empty" })}
              </p>
            ) : (
              <div className="border-t border-border">
                {collections.map((collection) => (
                  <div
                    key={collection.name}
                    className="flex flex-wrap items-center justify-between gap-2 px-4 py-2.5"
                  >
                    <div className="flex min-w-0 flex-wrap items-center gap-2">
                      <span className="break-all font-mono text-ui-base text-foreground">
                        {collection.name}
                      </span>
                      <Badge variant="outline">
                        {intl.formatMessage(
                          { id: "settings.zvec.docs" },
                          { docs: String(collection.docs) },
                        )}
                      </Badge>
                      {collection.dimension ? (
                        <Badge variant="ghost">
                          {intl.formatMessage(
                            { id: "settings.zvec.dimension" },
                            { dimension: String(collection.dimension) },
                          )}
                        </Badge>
                      ) : null}
                    </div>
                    <Button
                      type="button"
                      variant={pendingDrop === collection.name ? "destructive" : "ghost"}
                      size="sm"
                      data-testid={TID_SETTINGS_ZVEC_DROP_BUTTON}
                      onClick={() => void handleDrop(collection.name)}
                    >
                      <Trash2 className="size-3.5" aria-hidden="true" />
                      {pendingDrop === collection.name
                        ? intl.formatMessage({ id: "settings.zvec.confirmDrop" })
                        : intl.formatMessage({ id: "settings.zvec.drop" })}
                    </Button>
                  </div>
                ))}
              </div>
            )}
          </SettingsGroupCard>
        </>
      )}
    </div>
  );
}
