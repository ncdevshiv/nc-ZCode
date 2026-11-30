import { Segmented } from "antd";

interface SettingsSegmentedTabItem<TValue extends string> {
  label: string;
  value: TValue;
}

/** 设置详情页共用的紧凑分段切换，避免相同层级出现多套 Tabs 视觉。 */
export function SettingsSegmentedTabs<TValue extends string>({
  items,
  value,
  onValueChange,
}: {
  items: readonly SettingsSegmentedTabItem<TValue>[];
  value: TValue;
  onValueChange: (value: TValue) => void;
}) {
  return (
    <Segmented
      options={items.map((item) => ({ label: item.label, value: item.value }))}
      value={value}
      onChange={(nextValue) => onValueChange(nextValue as TValue)}
    />
  );
}
