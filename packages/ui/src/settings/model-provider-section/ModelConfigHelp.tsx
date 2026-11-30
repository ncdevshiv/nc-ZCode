import { useState } from "react";
import { CircleHelp } from "lucide-react";
import { Button } from "@/components/ui/button.js";
import { Popover } from "antd";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";

type ModelConfigHelpField =
  | "contextWindow"
  | "maxOutputTokens"
  | "inputModalities"
  | "outputModalities"
  | "capabilities"
  | "reasoningLevelsOrdered"
  | "reasoningLevelMapping"
  | "advanced"
  | "followRecommendedConfig";

export function ModelConfigInputLabel({
  field,
  htmlFor,
}: {
  field: ModelConfigHelpField;
  htmlFor: string;
}) {
  const { intl } = useZCodeIntl();
  return (
    // 帮助按钮必须是 label 的兄弟，避免抢走输入关联和标题点击焦点。
    <>
      <label htmlFor={htmlFor}>
        {intl.formatMessage({ id: `settings.modelProvider.${field}` })}
      </label>
      <ModelConfigHelp field={field} />
    </>
  );
}

export function ModelConfigHelp({ field }: { field: ModelConfigHelpField }) {
  const [open, setOpen] = useState(false);
  const { intl } = useZCodeIntl();
  const label = intl.formatMessage({ id: `settings.modelProvider.${field}` });
  const copy = intl.formatMessage({ id: `settings.modelProvider.help.${field}` });
  return (
    <Popover
      open={open}
      onOpenChange={setOpen}
      // 开合完全由按钮的 hover/focus/click 手动控制（点击只开不收），不挂 antd 内置触发。
      trigger={[]}
      placement="bottomLeft"
      arrow={false}
      destroyOnHidden
      classNames={{
        container:
          "!w-80 !max-w-[calc(100vw-1.5rem)] !max-h-[min(28rem,calc(100dvh-2rem))] !overflow-y-auto !rounded-xl !border !border-border !bg-popover !p-3 !text-ui-sm !leading-relaxed !text-popover-foreground",
      }}
      content={
        <div role="tooltip" data-model-help-content={field} className="space-y-2">
          {copy.split("\n\n").map((paragraph, index) =>
            paragraph.startsWith("- ") ? (
              <ul key={index} className="list-disc space-y-1 pl-4">
                {paragraph.split("\n").map((line, lineIndex) => (
                  <li key={lineIndex}>{emphasis(line.slice(2))}</li>
                ))}
              </ul>
            ) : (
              <p key={index} className="whitespace-pre-line">
                {emphasis(paragraph)}
              </p>
            ),
          )}
        </div>
      }
    >
      <Button
        type="button"
        size="icon-sm"
        variant="ghost"
        className="ml-1 size-6 align-middle text-foreground-subtle"
        data-model-help={field}
        aria-label={intl.formatMessage(
          { id: "settings.modelProvider.fieldHelp" },
          { field: label },
        )}
        onPointerEnter={(event) => {
          if (event.pointerType === "mouse") setOpen(true);
        }}
        onPointerLeave={(event) => {
          if (event.pointerType === "mouse") setOpen(false);
        }}
        onFocus={() => setOpen(true)}
        onClick={(event) => {
          // 点击/触摸只打开说明；阻止反向关闭，不触发相邻表单控件。
          event.preventDefault();
          event.stopPropagation();
          setOpen(true);
        }}
      >
        <CircleHelp className="size-3.5" aria-hidden="true" />
      </Button>
    </Popover>
  );
}

// 只呈现定稿语言包的加粗/行内代码，不解释 HTML、链接或用户输入。
function emphasis(text: string) {
  return text.split(/(\*\*[^*]+\*\*|`[^`]+`)/g).map((part, index) =>
    part.startsWith("**") ? (
      <strong key={index}>{part.slice(2, -2)}</strong>
    ) : part.startsWith("`") ? (
      <code key={index} className="font-mono">
        {part.slice(1, -1)}
      </code>
    ) : (
      part
    ),
  );
}
