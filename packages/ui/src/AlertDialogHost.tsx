import { useCallback } from "react";
import { Modal, Button } from "antd";
import { cn } from "@/components/lib/utils.js";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import { useAlertDialogStore } from "@/store/alertDialogStore.js";

export function AlertDialogHost() {
  const { intl } = useZCodeIntl();
  const pendingRequest = useAlertDialogStore((state) => state.pendingRequest);
  const settleAlert = useAlertDialogStore((state) => state.settleAlert);

  const handleCancel = useCallback(() => {
    settleAlert(false);
  }, [settleAlert]);

  return (
    <Modal
      open={Boolean(pendingRequest)}
      onCancel={handleCancel}
      title={pendingRequest?.title}
      width={448}
      closable={false}
      footer={
        <Button
          type="primary"
          size="large"
          onClick={() => settleAlert(true)}
          className={cn("h-9 justify-between gap-3 sm:min-w-32")}
        >
          <span>{pendingRequest?.actionLabel ?? intl.formatMessage({ id: "common.confirm" })}</span>
          <span className="text-ui-base text-primary-foreground/60">⏎</span>
        </Button>
      }
    >
      {pendingRequest?.description}
    </Modal>
  );
}
