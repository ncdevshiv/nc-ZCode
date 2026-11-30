import { Modal } from "antd";
import {
  type StorageCategoryId,
  TID_RESOURCE_MANAGER_STORAGE_CONFIRM_ACCEPT,
  TID_RESOURCE_MANAGER_STORAGE_CONFIRM_CANCEL,
  TID_RESOURCE_MANAGER_STORAGE_CONFIRM_DIALOG,
} from "@zcode/shared";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import { formatBytes } from "@/resource-manager/resourceUsageView.js";
import { storageCategoryTitleId } from "./storageCategoryPresentation.js";

export interface StorageCleanConfirmTarget {
  categoryId: StorageCategoryId;
  bytes: number;
}

export function StorageCleanConfirmDialog({
  target,
  pending,
  onCancel,
  onConfirm,
}: {
  target: StorageCleanConfirmTarget | null;
  pending: boolean;
  onCancel: () => void;
  onConfirm: () => void;
}) {
  const { intl } = useZCodeIntl();
  return (
    <Modal
      open={target !== null}
      onCancel={() => {
        if (!pending) onCancel();
      }}
      title={
        target
          ? intl.formatMessage(
              { id: "resourceManager.storage.confirmTitle" },
              {
                category: intl.formatMessage({ id: storageCategoryTitleId(target.categoryId) }),
              },
            )
          : null
      }
      width={448}
      closable={false}
      okText={intl.formatMessage({ id: "resourceManager.storage.clean" })}
      cancelText={intl.formatMessage({ id: "common.cancel" })}
      onOk={onConfirm}
      confirmLoading={pending}
      okButtonProps={{
        danger: true,
        disabled: pending,
        "data-testid": TID_RESOURCE_MANAGER_STORAGE_CONFIRM_ACCEPT,
      }}
      cancelButtonProps={{
        disabled: pending,
        "data-testid": TID_RESOURCE_MANAGER_STORAGE_CONFIRM_CANCEL,
      }}
      bodyProps={{ "data-testid": TID_RESOURCE_MANAGER_STORAGE_CONFIRM_DIALOG }}
    >
      {target
        ? `${intl.formatMessage({ id: `resourceManager.storage.confirmDescription.${target.categoryId}` })} ${intl.formatMessage(
            { id: "resourceManager.storage.confirmSize" },
            { size: formatBytes(target.bytes) },
          )}`
        : null}
    </Modal>
  );
}
