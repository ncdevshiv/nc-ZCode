import { useRef, useState, type DragEvent, type ReactNode } from "react";
import { FolderOpen, Loader2, Plus } from "lucide-react";
import { Modal } from "antd";
import { Button } from "@/components/ui/button.js";
import { Input } from "@/components/ui/input.js";
import { cn } from "@/components/lib/utils.js";
import { useOptionalPlatform } from "@/hooks/usePlatform.js";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import { isImeComposingKeyEvent } from "@/lib/imeComposition.js";

/**
 * 顶栏 New 直接打开添加市场源对话框：收编原 AddMarketplacePopover 的
 * github/git/URL/本地路径（含拖放与目录选择）能力，零后端新增。
 */
export function AddMarketplaceSourceDialog({
  open,
  onOpenChange,
  onAddMarketplace,
  operationId,
  error,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onAddMarketplace: (source: string) => Promise<boolean>;
  operationId: string | null;
  error?: string | null;
}) {
  const { intl } = useZCodeIntl();
  const platform = useOptionalPlatform();
  // 仅桌面端能把拖拽 File / 目录选择框解析成 agent 可访问的本地绝对路径；Web 端隐藏这些入口。
  const canPickPath = platform?.canSelectFilePath ?? false;
  const [source, setSource] = useState("");
  const [dragActive, setDragActive] = useState(false);
  const trimmedSource = source.trim();
  const adding = operationId === `marketplace:add:${trimmedSource}`;
  // 本地输入法 composition 态：部分平台 isComposing 会提前翻 false，靠 ref 兜底，避免候选确认误触发添加。
  const compositionActiveRef = useRef(false);
  // 防重复提交：Enter 与点击共用，避免 store 回写前的窗口里重复发起同一来源的添加。
  const pendingRef = useRef(false);

  const handleAdd = async () => {
    if (trimmedSource.length === 0 || pendingRef.current) return;
    pendingRef.current = true;
    try {
      const added = await onAddMarketplace(trimmedSource);
      // 失败时保留输入与弹层，让用户结合上方错误提示修正来源后重试。
      if (added) {
        setSource("");
        onOpenChange(false);
      }
    } finally {
      pendingRef.current = false;
    }
  };

  const handleChooseDirectory = async () => {
    if (!platform) return;
    try {
      const dir = await platform.selectDirectory();
      if (dir) setSource(dir);
    } catch {
      // 取消或对话框异常时静默：保留当前输入，不打断添加流程。
    }
  };

  const handleDrop = (event: DragEvent<HTMLDivElement>) => {
    event.preventDefault();
    setDragActive(false);
    const file = event.dataTransfer.files[0];
    if (!file) return;
    const path = platform?.getPathForFile?.(file)?.trim();
    if (path) setSource(path);
  };

  // 原实现把拖放监听挂在 DialogContent（整个弹窗盒）上；antd Modal 不透传这些
  // 事件，这里用 modalRender 包一层 div 承接，覆盖标题栏/正文/按钮的整个弹窗区域。
  const modalNode = (node: ReactNode) => (
    <div
      className={cn(
        "transition-colors",
        canPickPath && dragActive ? "rounded-xl border border-border-hover bg-surface-hover" : "",
      )}
      onDragOver={
        canPickPath
          ? (event) => {
              event.preventDefault();
              setDragActive(true);
            }
          : undefined
      }
      onDragLeave={
        canPickPath
          ? (event) => {
              if (!event.currentTarget.contains(event.relatedTarget as Node | null)) {
                setDragActive(false);
              }
            }
          : undefined
      }
      onDrop={canPickPath ? handleDrop : undefined}
    >
      {node}
    </div>
  );

  return (
    <Modal
      open={open}
      onCancel={() => onOpenChange(false)}
      title={intl.formatMessage({ id: "settings.plugins.marketplaces.add" })}
      width={420}
      destroyOnHidden
      classNames={{ title: "text-ui-lg font-medium text-foreground" }}
      bodyProps={{ "data-testid": "plugin-store-add-source-dialog" }}
      modalRender={modalNode}
      footer={
        <div className="flex justify-end gap-2">
          {canPickPath ? (
            <Button
              type="button"
              variant="outline"
              size="lg"
              onClick={() => void handleChooseDirectory()}
            >
              <FolderOpen data-icon="inline-start" aria-hidden="true" />
              {intl.formatMessage({ id: "settings.plugins.marketplaces.chooseDirectory" })}
            </Button>
          ) : null}
          <Button
            type="button"
            data-testid="plugin-store-add-source-submit"
            variant="default"
            size="lg"
            disabled={trimmedSource.length === 0 || adding}
            onClick={() => void handleAdd()}
          >
            {adding ? (
              <Loader2 data-icon="inline-start" className="animate-spin" aria-hidden="true" />
            ) : (
              <Plus data-icon="inline-start" aria-hidden="true" />
            )}
            {intl.formatMessage({ id: "settings.plugins.marketplaces.add" })}
          </Button>
        </div>
      }
    >
      {error ? (
        <div
          className="mb-3 max-h-[min(240px,40vh)] min-w-0 overflow-y-auto rounded-lg border border-destructive/30 bg-destructive/10 px-3 py-2 text-ui-base whitespace-pre-wrap break-words text-destructive"
          data-testid="plugin-store-add-source-error"
          role="alert"
        >
          {error}
        </div>
      ) : null}
      <Input
        type="text"
        data-testid="plugin-store-add-source-input"
        size="lg"
        autoFocus
        aria-label={intl.formatMessage({ id: "settings.plugins.marketplaces.source" })}
        value={source}
        onChange={(event) => setSource(event.target.value)}
        onCompositionStart={() => {
          compositionActiveRef.current = true;
        }}
        onCompositionEnd={() => {
          compositionActiveRef.current = false;
        }}
        onKeyDown={(event) => {
          if (event.key !== "Enter") return;
          if (
            isImeComposingKeyEvent({
              compositionActive: compositionActiveRef.current,
              nativeEvent: event.nativeEvent,
            })
          ) {
            return;
          }
          event.preventDefault();
          void handleAdd();
        }}
        placeholder={intl.formatMessage({ id: "settings.plugins.marketplaces.source" })}
      />
      {canPickPath ? (
        <p className="mt-2 text-ui-base text-foreground-subtle">
          {intl.formatMessage({ id: "settings.plugins.marketplaces.dropHint" })}
        </p>
      ) : null}
    </Modal>
  );
}
