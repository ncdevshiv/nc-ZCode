import type { EditorInfo } from "@zcode/shared";
import { Dropdown } from "antd";
import type { MenuProps } from "antd";
import { ChevronDownIcon, CopyIcon, ExternalLinkIcon } from "lucide-react";
import { useCallback, useMemo, useState } from "react";
import { Button } from "@/components/ui/button.js";
import { toast } from "@/components/ui/toast.js";
import type { MessageFileLinkTarget } from "@/components/ai-elements/message.js";
import { usePlatform } from "@/hooks/usePlatform.js";
import { useFileContextActions } from "@/hooks/useFileContextActions.js";
import { useWorkspaceOpenInEditorTarget } from "@/hooks/useWorkspaceOpenInEditorTarget.js";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import { persistLastSelectedEditorId, readLastSelectedEditorId } from "@/lib/editorPreference.js";
import type { CodeViewerSource } from "@/lib/codeViewer.js";
import { getWorkspaceFileRelativePath } from "@/workspace-file-tree/model.js";
import { resolveWorkspaceEditorSelection } from "@/lib/workspaceEditorSelection.js";
import { logger } from "@/logger.js";

// 导出类型供共用时间线以 import type 引用（构建期擦除，不把 open-with 子树带进公开页 bundle）。
export type OpenSplitButtonTarget =
  | {
      type: "website";
      url: string;
      localPath?: string;
    }
  | {
      type: "file";
      path: string;
      title: string;
      label: string;
      previewSource?: CodeViewerSource;
    };

interface OpenSplitButtonProps {
  target: OpenSplitButtonTarget;
  onOpenBrowserUrl?: (url: string) => void;
  onOpenFileLink?: (target: MessageFileLinkTarget) => void;
  onOpenCodeViewer?: (source: CodeViewerSource) => void;
  hideOpenWithMenu?: boolean;
  stopPropagation?: boolean;
}

export function OpenSplitButton({
  target,
  onOpenBrowserUrl,
  onOpenFileLink,
  onOpenCodeViewer,
  hideOpenWithMenu = false,
  stopPropagation = false,
}: OpenSplitButtonProps) {
  const { intl } = useZCodeIntl();
  const platform = usePlatform();
  const fileActions = useFileContextActions();
  const previewSource = target.type === "file" ? target.previewSource : undefined;
  const matchedOpenContext = useWorkspaceOpenInEditorTarget({
    workspacePath: previewSource?.workspacePath,
    workspaceIdentity: previewSource?.workspaceIdentity,
    workspaceRemoteSessionId: previewSource?.workspaceRemoteSessionId,
  });
  const openInEditorRemoteTarget = matchedOpenContext.remoteTarget;
  const isRemoteSource = Boolean(
    previewSource?.workspaceIdentity ||
    previewSource?.workspaceRemoteSessionId ||
    matchedOpenContext.isRemoteWorkspace,
  );
  const [editors, setEditors] = useState<EditorInfo[]>([]);
  const [editorsLoaded, setEditorsLoaded] = useState(false);
  const [loadingEditors, setLoadingEditors] = useState(false);
  const sortedEditors = useMemo(
    () =>
      isRemoteSource && !openInEditorRemoteTarget
        ? []
        : resolveWorkspaceEditorSelection({
            installedEditors: editors,
            selectedEditorId: null,
            remoteTarget: openInEditorRemoteTarget,
          }).availableEditors,
    [editors, isRemoteSource, openInEditorRemoteTarget],
  );
  const canPreview =
    target.type === "website"
      ? Boolean(onOpenBrowserUrl)
      : Boolean(onOpenFileLink || onOpenCodeViewer);
  const selectedEditor = useMemo(() => {
    const selectedEditorId = readLastSelectedEditorId();
    return (
      sortedEditors.find((editor) => editor.id === selectedEditorId) ?? sortedEditors[0] ?? null
    );
  }, [sortedEditors]);

  const stopEventPropagation = (event: { stopPropagation: () => void }) => {
    if (stopPropagation) {
      event.stopPropagation();
    }
  };

  const loadEditors = useCallback(async () => {
    if (editorsLoaded || loadingEditors || target.type !== "file") {
      return;
    }

    setLoadingEditors(true);
    try {
      setEditors(await platform.getInstalledEditors());
      setEditorsLoaded(true);
    } catch (error) {
      logger.warn("[OpenSplitButton] 获取第三方打开方式失败", {
        path: target.path,
        error: error instanceof Error ? error.message : String(error),
      });
    } finally {
      setLoadingEditors(false);
    }
  }, [editorsLoaded, loadingEditors, platform, target]);

  const handlePreview = () => {
    if (target.type === "website") {
      onOpenBrowserUrl?.(target.url);
      return;
    }

    if (onOpenCodeViewer) {
      onOpenCodeViewer(
        target.previewSource ?? {
          type: "file",
          title: target.title,
          path: target.path,
        },
      );
      return;
    }

    onOpenFileLink?.({
      path: target.path,
      label: target.label,
      pathKind: "file",
      workspacePath: target.previewSource?.workspacePath,
      workspaceIdentity: target.previewSource?.workspaceIdentity,
      workspaceRemoteSessionId: target.previewSource?.workspaceRemoteSessionId,
    });
  };

  const handleOpenInEditor = (editor: EditorInfo) => {
    if (target.type !== "file") {
      return;
    }

    persistLastSelectedEditorId(editor.id);
    void platform
      .openInEditor(editor.id, target.path, {
        pathKind: "file",
        remoteTarget: openInEditorRemoteTarget,
        workspaceIdentity: target.previewSource?.workspaceIdentity,
      })
      .then((result) => {
        if (result.success) {
          return;
        }

        logger.warn("[OpenSplitButton] 第三方 App 打开文件失败", {
          editorId: editor.id,
          path: target.path,
          error: result.error ?? "unknown-error",
        });
      });
  };

  const handleOpenExternal = () => {
    if (target.type !== "website" || !target.localPath || !platform.openExternalFile) {
      platform.openExternal(target.type === "website" ? target.url : target.path);
      return;
    }

    const localPath = target.localPath;
    const reportFailure = (error: unknown) => {
      logger.warn("[OpenSplitButton] 浏览器打开本地文件失败", {
        path: localPath,
        error: error instanceof Error ? error.message : String(error),
      });
      toast(intl.formatMessage({ id: "chat.previewCards.openExternalFailed" }));
    };
    void platform
      .openExternalFile(localPath)
      .then((result) => {
        if (!result.success) reportFailure(result.error ?? "unknown-error");
      })
      .catch(reportFailure);
  };

  if (hideOpenWithMenu) {
    return (
      <div
        className="flex h-7 shrink-0 items-center overflow-hidden rounded-lg border border-border bg-input transition-all hover:border-border-hover"
        onClick={stopEventPropagation}
        onPointerDown={stopEventPropagation}
      >
        <Button
          type="button"
          variant="ghost"
          size="default"
          className="h-7 rounded-none border-0 gap-1 px-2"
          disabled={!canPreview}
          onClick={(event) => {
            stopEventPropagation(event);
            handlePreview();
          }}
        >
          {intl.formatMessage({ id: "common.open" })}
        </Button>
      </div>
    );
  }

  const editorItems: MenuProps["items"] =
    target.type === "website"
      ? [
          {
            key: "open-external",
            label: (
              <span className="inline-flex items-center gap-2">
                <ExternalLinkIcon className="size-4" />
                <span>
                  {intl.formatMessage({
                    id: "chat.previewCards.openExternal",
                  })}
                </span>
              </span>
            ),
          },
        ]
      : [
          ...(selectedEditor
            ? sortedEditors.map((editor) => ({
                key: editor.id,
                label: (
                  <span className="inline-flex items-center gap-2">
                    <img src={editor.iconDataUrl} alt={editor.name} className="size-4 shrink-0" />
                    <span>{editor.name}</span>
                  </span>
                ),
              }))
            : [
                {
                  key: "no-editors",
                  disabled: true,
                  label: intl.formatMessage({
                    id: loadingEditors ? "common.loading" : "chat.previewCards.noOpenApps",
                  }),
                },
              ]),
          { type: "divider" as const },
          {
            key: "copy-absolute-path",
            label: (
              <span className="inline-flex items-center gap-2">
                <CopyIcon className="size-4" />
                {intl.formatMessage({ id: "fileActions.copyAbsolutePath" })}
              </span>
            ),
          },
          {
            key: "copy-relative-path",
            label: (
              <span className="inline-flex items-center gap-2">
                <CopyIcon className="size-4" />
                {intl.formatMessage({ id: "fileActions.copyRelativePath" })}
              </span>
            ),
          },
        ];

  return (
    <div
      className="flex h-7 shrink-0 items-center overflow-hidden rounded-lg border border-border bg-input transition-all hover:border-border-hover"
      onClick={stopEventPropagation}
      onPointerDown={stopEventPropagation}
    >
      <Button
        type="button"
        variant="ghost"
        size="default"
        className="h-7 rounded-none border-0 gap-1 pr-1.5"
        disabled={!canPreview}
        onClick={(event) => {
          stopEventPropagation(event);
          handlePreview();
        }}
      >
        {intl.formatMessage({ id: "common.open" })}
      </Button>
      {/* Dropdown 只包住 chevron 按钮：整组 div 若作为触发器，预览按钮的点击也会展开菜单。 */}
      <Dropdown
        trigger={["click"]}
        // 原 align="end" + side="top" → antd 右上弹出。
        placement="topRight"
        classNames={{ root: "w-44" }}
        onOpenChange={(open) => {
          if (open) void loadEditors();
        }}
        // 菜单内点击同样需要阻断冒泡到卡片（原 DropdownMenuContent onClick）。
        popupRender={(node) => <div onClick={stopEventPropagation}>{node}</div>}
        menu={{
          items: editorItems,
          onClick: ({ key }) => {
            const keyString = String(key);
            if (keyString === "open-external") {
              handleOpenExternal();
              return;
            }
            if (keyString === "copy-absolute-path") {
              if (target.type === "file") {
                void fileActions.copyAbsolutePath({ path: target.path });
              }
              return;
            }
            if (keyString === "copy-relative-path") {
              if (target.type === "file") {
                void fileActions.copyRelativePath({
                  path: target.path,
                  relativePath: target.previewSource?.workspacePath
                    ? getWorkspaceFileRelativePath(target.previewSource.workspacePath, target.path)
                    : target.label,
                });
              }
              return;
            }
            const editor = sortedEditors.find((candidate) => candidate.id === keyString);
            if (editor) handleOpenInEditor(editor);
          },
        }}
      >
        <Button
          type="button"
          variant="ghost"
          size="icon-md"
          className="!w-5 rounded-none border-0 text-foreground-subtlest"
          aria-label={intl.formatMessage({ id: "appHeader.selectOpenApp" })}
          title={intl.formatMessage({ id: "appHeader.selectOpenApp" })}
          onClick={stopEventPropagation}
        >
          <ChevronDownIcon className="size-3.5" />
        </Button>
      </Dropdown>
    </div>
  );
}
