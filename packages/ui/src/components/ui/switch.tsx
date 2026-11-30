import * as React from "react";
import { Switch as AntdSwitch } from "antd";

// 兼容层：保留旧 Radix Switch 的消费者 API（size="sm"、onCheckedChange、DOM 风格 onClick），
// 内部渲染统一切换到 antd Switch，使开关视觉/动效进入 Ant Design 设计体系。
// 注意 antd/rc Switch 的 onClick 签名是 (checked, event) 而非 DOM 的 (event)，这里做参数适配。
// antd Switch 底层同样渲染 <button type="button" role="switch">，表单安全与无障碍语义一致。
type SwitchProps = Omit<
  React.ComponentProps<typeof AntdSwitch>,
  "size" | "onChange" | "onClick"
> & {
  size?: "sm" | "default";
  onCheckedChange?: (checked: boolean) => void;
  onClick?: React.MouseEventHandler<HTMLButtonElement>;
};

function Switch({ size = "default", onCheckedChange, onClick, ...props }: SwitchProps) {
  return (
    <AntdSwitch
      size={size === "sm" ? "small" : "default"}
      onChange={(checked) => {
        onCheckedChange?.(checked);
      }}
      onClick={(_checked, event) => {
        onClick?.(event as React.MouseEvent<HTMLButtonElement>);
      }}
      {...props}
    />
  );
}

export { Switch };
