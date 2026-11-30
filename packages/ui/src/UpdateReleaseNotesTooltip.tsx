import type { ReactNode } from "react";
import { Tooltip } from "antd";
import { MessageResponse } from "@/components/ai-elements/message.js";
import { cn } from "@/components/lib/utils.js";

export function UpdateReleaseNotesTooltip({
  children,
  locale,
  onOpenExternalUrl,
  releaseDateLabel,
  releaseNotesMarkdown,
  releaseNotesTitle,
}: {
  children: ReactNode;
  locale: string;
  onOpenExternalUrl: (url: string) => void;
  releaseDateLabel: string | null;
  releaseNotesMarkdown: string;
  releaseNotesTitle: string;
}) {
  return (
    <Tooltip
      key={`${locale}:${releaseNotesTitle}`}
      placement="bottomLeft"
      // 更新说明使用 popover 表面而非 tooltip 表面：卡片底 + 描边，与设置页浮层一致。
      color="var(--color-popover)"
      styles={{
        container: {
          maxWidth: "min(24rem, calc(100vw-2rem))",
          border: "1px solid var(--color-border)",
          boxShadow: "var(--shadow-md, 0 4px 12px rgb(0 0 0 / 0.12))",
        },
      }}
      title={
        <div className="flex w-96 max-w-full flex-col items-start gap-2 text-left text-popover-foreground">
          <div className="flex w-full min-w-0 items-start justify-between gap-3">
            <div className="min-w-0">
              <div className="truncate text-ui-sm font-medium leading-5 text-foreground">
                {releaseNotesTitle}
              </div>
              {releaseDateLabel ? (
                <div className="text-ui-sm leading-4 text-foreground-subtle">
                  {releaseDateLabel}
                </div>
              ) : null}
            </div>
          </div>
          <div className="max-h-72 w-full overflow-y-auto border-t border-border pt-2">
            <MessageResponse
              className={cn(
                "prose prose-sm max-w-none text-ui-sm leading-relaxed text-foreground dark:prose-invert",
                "prose-headings:font-semibold prose-headings:tracking-tight",
                "prose-h1:text-ui-lg prose-h2:text-ui-base prose-h3:text-ui-base",
              )}
              onOpenExternalUrl={onOpenExternalUrl}
            >
              {releaseNotesMarkdown}
            </MessageResponse>
          </div>
        </div>
      }
    >
      {children}
    </Tooltip>
  );
}
