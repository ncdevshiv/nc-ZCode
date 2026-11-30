import * as React from "react";
import { Checkbox as AntdCheckbox } from "antd";

// 兼容层：保留旧 Radix Checkbox 的消费者 API（checked 接受 "indeterminate"、onCheckedChange），
// 内部渲染切换到 antd Checkbox。antd 把半选拆成独立 indeterminate prop，
// 这里做状态拆分；onChange 事件里的 target.checked 即用户点击后的新布尔值，
// 与 Radix 从 indeterminate 点击给出 true 的语义一致。
type CheckboxProps = Omit<
  React.ComponentProps<typeof AntdCheckbox>,
  "checked" | "indeterminate" | "onChange"
> & {
  checked?: boolean | "indeterminate";
  onCheckedChange?: (checked: boolean | "indeterminate") => void;
};

const Checkbox = React.forwardRef<React.ElementRef<typeof AntdCheckbox>, CheckboxProps>(
  function Checkbox({ checked, onCheckedChange, ...props }, ref) {
    return (
      <AntdCheckbox
        ref={ref}
        checked={checked === true}
        indeterminate={checked === "indeterminate"}
        onChange={(event) => {
          onCheckedChange?.(event.target.checked);
        }}
        {...props}
      />
    );
  },
);

export { Checkbox };
