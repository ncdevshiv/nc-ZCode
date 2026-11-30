import { Modal } from "antd";
import { Tabs, TabsContent } from "@/components/ui/tabs.js";
import { Button } from "@/components/ui/button.js";
import { useFeedbackStore } from "@/feedback/feedbackStore.js";
import { FeedbackSubmitForm } from "@/feedback/FeedbackSubmitForm.js";
import { FeatureRequestDialog } from "@/feedback/FeatureRequestDialog.js";
import { TicketsView } from "@/feedback/TicketsView.js";
import { FeedbackBackgroundUploadIndicator } from "@/feedback/FeedbackBackgroundUploadIndicator.js";
import { ArrowLeftIcon, XIcon } from "lucide-react";
import type { IFeedbackService } from "@zcode/services";
import type { IPlatformService } from "@zcode/shared";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import { memo } from "react";

export const FeedbackCenter = memo(function FeedbackCenterComponent({
  feedbackService,
  platform,
}: {
  feedbackService?: IFeedbackService;
  platform: IPlatformService;
}) {
  const open = useFeedbackStore((state) => state.open);
  const featureRequestOpen = useFeedbackStore((state) => state.featureRequestOpen);
  const tab = useFeedbackStore((state) => state.tab);
  const submitDraft = useFeedbackStore((state) => state.submitDraft);
  const submissionJobId = useFeedbackStore((state) => state.submissionJobId);
  const setTab = useFeedbackStore((state) => state.setTab);
  const close = useFeedbackStore((state) => state.close);
  const openTickets = useFeedbackStore((state) => state.openTickets);
  const { intl } = useZCodeIntl();
  const titleId =
    tab === "tickets" ? "feedback.center.ticketsTitle" : "feedback.center.submitTitle";

  if (!feedbackService) return null;

  return (
    <>
      <FeedbackBackgroundUploadIndicator feedbackDialogOpen={open || featureRequestOpen} />
      <FeatureRequestDialog feedbackService={feedbackService} />
      <Modal
        open={open}
        onCancel={close}
        width="min(34rem, calc(100vw - 2rem))"
        // 原实现没有右上角 X，标题行内自带返回 + 关闭按钮；这里保留自定义关闭按钮在
        // title 区域，closable 关闭避免出现两个关闭入口。
        closable={false}
        title={
          <div className="flex min-w-0 items-center justify-between gap-2">
            <div className="flex min-w-0 items-center gap-2">
              {tab === "tickets" ? (
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-md"
                  className="shrink-0 rounded-lg text-foreground-subtle hover:text-foreground"
                  aria-label={intl.formatMessage({ id: "feedback.center.backToSubmit" })}
                  data-feedback-back-to-submit="true"
                  onClick={() => setTab("submit")}
                >
                  <ArrowLeftIcon className="size-4" />
                </Button>
              ) : null}
              <span className="min-w-0 truncate text-ui-lg font-medium text-foreground">
                {intl.formatMessage({ id: titleId })}
              </span>
            </div>
            <Button
              type="button"
              variant="ghost"
              size="icon-lg"
              className="shrink-0 rounded-xl"
              aria-label={intl.formatMessage({ id: "common.close" })}
              onClick={close}
            >
              <XIcon className="size-4" />
            </Button>
          </div>
        }
        footer={null}
        classNames={{ title: "!mb-0 !flex-none", body: "!p-0" }}
        styles={{
          body: {
            // 原 DialogContent 固定 h-[min(38rem,100vh-2rem)]；减去 antd 标题栏高度后
            // 让 body 维持近似总高，Tabs 内部区域继续负责滚动。
            height: "min(34rem, calc(100vh - 8rem))",
            display: "flex",
            flexDirection: "column",
            overflow: "hidden",
          },
        }}
      >
        <Tabs
          value={tab}
          onValueChange={(value) => setTab(value as typeof tab)}
          className="flex min-h-0 flex-1 flex-col gap-0"
        >
          <TabsContent value="submit" className="min-h-0 flex-1 overflow-hidden outline-none">
            <FeedbackSubmitForm
              key={submissionJobId ?? "new-feedback"}
              feedbackService={feedbackService}
              platform={platform}
              initialDraft={submitDraft}
              submissionJobId={submissionJobId}
              onSubmitted={(ticketId) => openTickets(ticketId)}
              onViewTickets={() => setTab("tickets")}
              onCancel={close}
            />
          </TabsContent>

          <TabsContent
            value="tickets"
            className="flex min-h-0 flex-1 flex-col overflow-hidden outline-none"
          >
            <TicketsView feedbackService={feedbackService} onCreateNew={() => setTab("submit")} />
          </TabsContent>
        </Tabs>
      </Modal>
    </>
  );
});
