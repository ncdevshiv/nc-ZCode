import { Menu } from "antd";
import {
  buildTaskActionMenuModel,
  type TaskActionMenuModelProps,
} from "@/TaskActionMenuContent.js";

export function TaskListItemContextMenu(props: TaskActionMenuModelProps) {
  const { items, onClick } = buildTaskActionMenuModel(props);
  return <Menu items={items} onClick={onClick} className="w-52" />;
}
