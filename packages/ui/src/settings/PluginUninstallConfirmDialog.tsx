import { Modal } from "antd";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";

// 卸载是破坏性的彻底清除（缓存 + data 目录 + config 残留），UI 各入口共用同一个确认弹窗，
// 文案与行为保持一致，避免「已安装」与「市场」两个面板各写一份。
export function PluginUninstallConfirmDialog({
  open,
  pluginName,
  pending,
  onCancel,
  onConfirm,
}: {
  open: boolean;
  pluginName: string;
  pending: boolean;
  onCancel: () => void;
  onConfirm: () => void;
}) {
  const { intl } = useZCodeIntl();
  return (
    <Modal
      open={open}
      onCancel={onCancel}
      title={intl.formatMessage(
        { id: "settings.plugins.uninstall.confirmTitle" },
        { name: pluginName },
      )}
      width={448}
      closable={false}
      okText={intl.formatMessage({ id: "settings.plugins.uninstall.confirm" })}
      cancelText={intl.formatMessage({ id: "common.cancel" })}
      // 卸载是异步操作，等结果再由父组件收起；antd Modal 的 onOk 本身不会自动关闭弹窗。
      onOk={onConfirm}
      okButtonProps={{
        danger: true,
        disabled: pending,
        "data-testid": "plugin-store-uninstall-confirm",
      }}
      cancelButtonProps={{
        disabled: pending,
        "data-testid": "plugin-store-uninstall-cancel",
      }}
      bodyProps={{ "data-testid": "plugin-store-uninstall-dialog" }}
    >
      {intl.formatMessage({ id: "settings.plugins.uninstall.confirmDescription" })}
    </Modal>
  );
}
