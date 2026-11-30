import { CalendarDays } from "lucide-react";
import { cn } from "@/components/lib/utils.js";
import { Modal } from "antd";
import { Button } from "@/components/ui/button.js";
import { Checkbox } from "@/components/ui/checkbox.js";
import { Progress } from "@/components/ui/progress.js";
import type { IntlInstance } from "@/i18n/IntlProvider.js";
import type { UpdateStatusDialogPhase } from "@/updateStatusModel.js";

const macosDockIconUrl = new URL("../../../public/icon_512@2x.png", import.meta.url).href;

type LocalizedUpdateReleaseNotes = {
  markdown: string;
  title: string;
};

export function UpdateStatusDialog({
  displayVersion,
  edgeToEdge = false,
  intl,
  isUpdateActionPending,
  autoDownloadAndInstallUpdates,
  onAutoDownloadAndInstallUpdatesChange,
  onCancelDownload,
  onDownloadUpdate,
  onOpenChange,
  onRestartUpdate,
  onSkipUpdate,
  open,
  phase,
  progressLabel,
  progressValue,
  releaseDateLabel,
  showOverlay = true,
  skippableVersion,
}: {
  displayVersion: string;
  edgeToEdge?: boolean;
  intl: IntlInstance;
  isUpdateActionPending: boolean;
  autoDownloadAndInstallUpdates: boolean;
  localizedUpdateReleaseNotes: LocalizedUpdateReleaseNotes | null;
  onAutoDownloadAndInstallUpdatesChange: (enabled: boolean) => Promise<void>;
  onCancelDownload: () => Promise<void>;
  onDownloadUpdate: () => Promise<void>;
  onOpenChange: (open: boolean) => void;
  onOpenReleaseNotesExternalUrl: (url: string) => void;
  onRestartUpdate: () => Promise<void>;
  onSkipUpdate: () => Promise<void>;
  open: boolean;
  phase: UpdateStatusDialogPhase;
  progressLabel: string | null;
  progressValue: number;
  releaseDateLabel: string | null;
  showOverlay?: boolean;
  skippableVersion: string | null;
}) {
  const isBeforeDownload = phase === "before-download";
  const isDownloading = phase === "downloading";
  const isDownloaded = phase === "downloaded";
  const dialogTitleId = isDownloaded
    ? "updateDialog.readyTitle"
    : isDownloading
      ? "updateDialog.downloadingTitle"
      : "updateDialog.availableTitle";
  const titleParts = getDialogTitleParts({
    displayVersion,
    intl,
    titleId: dialogTitleId,
  });
  const showSkipVersion = isBeforeDownload && Boolean(skippableVersion);
  const showLaterButton = !isDownloading;
  const titleClassName =
    "flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1 text-ui-base font-medium leading-5 text-foreground";
  const titleContent = (
    <>
      {titleParts.prefix ? <span>{titleParts.prefix}</span> : null}
      {titleParts.hasVersion ? (
        <span className="whitespace-nowrap">{titleParts.versionText}</span>
      ) : null}
      {titleParts.suffix ? <span>{titleParts.suffix}</span> : null}
    </>
  );
  const contentClassName = cn(
    "max-h-[calc(100vh-2rem)] max-w-[calc(100vw-2rem)] overflow-hidden p-5 sm:max-w-lg",
    edgeToEdge && !isDownloading
      ? // 普通/下载完成状态没有中间内容，不能继续使用 minmax(0,1fr)。
        // 否则 footer 会占满剩余窗口高度，按钮被垂直居中后看起来像中间有大块空白。
        "grid-rows-[auto_auto]"
      : "grid-rows-[auto_minmax(0,1fr)_auto]",
    edgeToEdge
      ? // 独立更新窗口已经由 BrowserWindow 提供窗口边框和阴影。
        // 这里不能再保留页内 DialogContent 的边框、阴影和视口边距，否则会出现“窗中窗”。
        "grid h-dvh max-h-none w-dvw max-w-none gap-5 border-0 bg-popover/98 pt-10 text-ui-base/relaxed text-foreground shadow-none sm:max-w-none [app-region:drag]"
      : "gap-5",
  );
  // 标题块（图标 + 复合标题 + 发布日期）同时供 edgeToEdge 独立窗口和 antd Modal 使用。
  const titleBlock = (
    <div className="flex min-w-0 items-center gap-3 [app-region:no-drag]">
      <img
        src={macosDockIconUrl}
        alt=""
        aria-hidden="true"
        className="pointer-events-none -ml-[5px] size-12 shrink-0 select-none shadow-none drop-shadow-none"
        draggable={false}
      />
      <div className="min-w-0 flex-1 space-y-1.5">
        {/* content 只服务 edgeToEdge 独立窗口分支（非 Dialog 弹窗），标题用原生 h2。 */}
        <h2 className={titleClassName}>{titleContent}</h2>
        {releaseDateLabel ? (
          <div className="inline-flex max-w-full items-center gap-1 text-ui-xs font-normal leading-4 text-foreground-subtle">
            <CalendarDays className="size-3 shrink-0" aria-hidden="true" />
            <span className="truncate">{releaseDateLabel}</span>
          </div>
        ) : null}
      </div>
    </div>
  );

  const progressSection = isDownloading ? (
    <div className="min-h-0 overflow-y-auto [app-region:no-drag]">
      <section className="space-y-2" aria-live="polite">
        <div className="flex items-center justify-between gap-3">
          <span className="text-ui-base font-medium leading-5 text-foreground">
            {intl.formatMessage({ id: "updateDialog.downloadProgress" })}
          </span>
          {progressLabel ? (
            <span className="font-mono text-ui-base leading-5 text-foreground">
              {progressLabel}
            </span>
          ) : null}
        </div>
        <Progress
          value={progressValue}
          className="zcode-update-charge-progress h-2 bg-primary/15 dark:bg-primary/20"
          indicatorClassName="bg-primary"
        />
      </section>
    </div>
  ) : null;

  const autoDownloadCheckbox = isBeforeDownload ? (
    <Checkbox
      className="mb-4"
      checked={autoDownloadAndInstallUpdates}
      disabled={isUpdateActionPending}
      onCheckedChange={(checked) => {
        void onAutoDownloadAndInstallUpdatesChange(checked === true);
      }}
    >
      <span className="min-w-0 text-ui-base leading-5 text-foreground">
        {intl.formatMessage({
          id: "updateDialog.autoDownloadAndInstall",
        })}
      </span>
    </Checkbox>
  ) : null;

  const skipVersionButton = showSkipVersion ? (
    <Button
      type="button"
      variant="secondary"
      size="lg"
      className="h-9 self-start px-4"
      disabled={isUpdateActionPending}
      onClick={() => void onSkipUpdate()}
    >
      {intl.formatMessage({ id: "updateDialog.skipVersion" })}
    </Button>
  ) : null;

  const laterButton = showLaterButton ? (
    <Button
      type="button"
      variant="secondary"
      size="lg"
      className="h-9 px-4"
      disabled={isUpdateActionPending}
      onClick={() => onOpenChange(false)}
    >
      {intl.formatMessage({ id: "updateDialog.later" })}
    </Button>
  ) : null;

  const primaryActionButton = isDownloaded ? (
    <Button
      type="button"
      size="lg"
      className="h-9 px-4"
      disabled={isUpdateActionPending}
      onClick={() => void onRestartUpdate()}
    >
      {intl.formatMessage({ id: "updateDialog.restartToUpdate" })}
    </Button>
  ) : isDownloading ? (
    <Button
      type="button"
      variant="secondary"
      size="lg"
      className="h-9 px-4"
      disabled={isUpdateActionPending}
      onClick={() => void onCancelDownload()}
    >
      {intl.formatMessage({ id: "updateDialog.cancelDownload" })}
    </Button>
  ) : (
    <Button
      type="button"
      size="lg"
      className="h-9 px-4"
      disabled={isUpdateActionPending}
      onClick={() => void onDownloadUpdate()}
    >
      {intl.formatMessage({ id: "updateDialog.downloadAndUpdate" })}
    </Button>
  );

  const content = (
    <>
      <div className="flex flex-col gap-0">{titleBlock}</div>

      {progressSection}

      <div className={cn("[app-region:no-drag]", isDownloading ? "-mt-2" : null)}>
        {autoDownloadCheckbox}
        <div
          className={cn(
            "flex flex-col-reverse gap-2 p-0 [app-region:no-drag] sm:flex-row sm:justify-end",
            edgeToEdge
              ? // 独立更新窗口宽度只有 480px，小于 Tailwind 的 sm 断点。
                // 继续依赖 sm:flex-row 会退化成移动端竖排，导致底部按钮布局和原桌面弹窗不一致。
                cn(
                  "flex-row items-center gap-3",
                  showSkipVersion ? "justify-between" : "justify-end",
                )
              : showSkipVersion
                ? "sm:justify-between"
                : "sm:justify-end",
          )}
        >
          {skipVersionButton ? (
            <div
              className={cn(
                "flex w-full flex-col-reverse gap-2 sm:w-auto sm:flex-row",
                edgeToEdge ? "w-auto flex-row" : null,
              )}
            >
              {skipVersionButton}
            </div>
          ) : null}
          <div
            className={cn(
              "flex w-full flex-col-reverse gap-2 sm:w-auto sm:flex-row sm:justify-end",
              edgeToEdge ? "w-auto flex-row justify-end" : null,
            )}
          >
            {laterButton}
            {primaryActionButton}
          </div>
        </div>
      </div>
    </>
  );

  if (edgeToEdge) {
    if (!open) {
      return null;
    }
    return (
      <div
        role="dialog"
        aria-modal="true"
        aria-describedby={undefined}
        className={contentClassName}
      >
        {content}
      </div>
    );
  }

  return (
    <Modal
      open={open}
      onCancel={() => onOpenChange(false)}
      // antd Modal 的 title 接受 ReactNode：复用 edgeToEdge 分支的整块标题结构。
      title={titleBlock}
      width={512}
      // 原实现 showCloseButton={false}：没有右上角关闭按钮，靠“稍后/取消下载”等动作退出。
      closable={false}
      // showOverlay=false 的调用方需要无蒙层弹窗；antd 用 mask={false} 表达同一语义。
      mask={showOverlay}
      classNames={{ title: "!mb-0" }}
      footer={
        <div
          className={cn(
            "flex flex-col-reverse gap-2 sm:flex-row",
            showSkipVersion ? "sm:justify-between" : "sm:justify-end",
          )}
        >
          {skipVersionButton ? (
            <div className="flex w-full flex-col-reverse gap-2 sm:w-auto sm:flex-row">
              {skipVersionButton}
            </div>
          ) : null}
          <div className="flex w-full flex-col-reverse gap-2 sm:w-auto sm:flex-row sm:justify-end">
            {laterButton}
            {primaryActionButton}
          </div>
        </div>
      }
    >
      {progressSection}
      {autoDownloadCheckbox}
    </Modal>
  );
}

function getDialogTitleParts({
  displayVersion,
  intl,
  titleId,
}: {
  displayVersion: string;
  intl: IntlInstance;
  titleId: string;
}) {
  const marker = "__ZCODE_UPDATE_VERSION__";
  const text = intl.formatMessage({ id: titleId }, { version: marker });
  const index = text.indexOf(marker);
  const rawPrefix = index >= 0 ? text.slice(0, index) : "";
  const versionPrefix = rawPrefix.endsWith("v") ? "v" : "";
  const prefix = (versionPrefix ? rawPrefix.slice(0, -versionPrefix.length) : rawPrefix).trim();

  return {
    hasVersion: index >= 0,
    prefix,
    suffix: index >= 0 ? text.slice(index + marker.length).trim() : text.trim(),
    versionText: `${versionPrefix}${displayVersion}`,
  };
}
