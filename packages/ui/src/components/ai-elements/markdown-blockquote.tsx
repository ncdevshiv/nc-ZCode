"use client";

import type { ComponentProps } from "react";
import { cn } from "@/components/lib/utils.js";

export type MarkdownBlockquoteProps = ComponentProps<"blockquote"> & {
  node?: unknown;
  // @ant-design/x-markdown 注入的 DOM 节点与流式状态，不透传到原生元素。
  domNode?: unknown;
  streamStatus?: unknown;
};

export function MarkdownBlockquote({
  className,
  node: _node,
  domNode: _domNode,
  streamStatus: _streamStatus,
  ...props
}: MarkdownBlockquoteProps) {
  return (
    <blockquote
      className={cn(
        "my-4 border-border border-l-2 pl-3 text-foreground-subtle",
        "[&_p]:my-0 [&_p+p]:mt-2",
        className,
      )}
      data-markdown-blockquote=""
      {...props}
    />
  );
}
