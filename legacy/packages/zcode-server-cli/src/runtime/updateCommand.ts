import { updatePreparationResultSchema } from "../contracts.js";
import { requestRustControl } from "./rustControl.js";
import { createServiceLogger } from "@zcode/services/node";
import type { ServerLayout } from "./paths.js";
import { prepareOnlineUpdate } from "./updatePreparation.js";

interface UpdateCliIO {
  stdout?: { write(value: string): void };
}

function stdout(io: UpdateCliIO, value: unknown): void {
  io.stdout?.write(`${typeof value === "string" ? value : JSON.stringify(value)}\n`);
}

function isRunningTaskUpdateGuard(error: unknown): boolean {
  return (
    error instanceof Error && error.message.includes("Running tasks require --force for update")
  );
}

const log = createServiceLogger("server-update-command");

async function discardPreparedUpdateBestEffort(
  discard: (() => Promise<void>) | undefined,
): Promise<void> {
  if (!discard) return;
  try {
    await discard();
  } catch (error: unknown) {
    // å‡†å¤‡äº§ç‰©æ¸…ç†å±žäºŽéžå…³é”®æ”¶å°¾ï¼›ç›´æŽ¥ await discard ä¼šè®©æ¸…ç†å¤±è´¥è¦†ç›–
    // running-task guard æˆ– control socket çš„åŽŸå§‹é”™è¯¯ï¼Œå¯¼è‡´ç”¨æˆ·çœ‹åˆ°é”™è¯¯çš„æŽ’éšœæ–¹å‘ã€‚
    log.warn("failed to discard prepared update after command failure", error);
  }
}

export async function runUpdateCommand(
  argv: readonly string[],
  io: UpdateCliIO,
  json: boolean,
  layout: ServerLayout,
  applyUpdate: () => Promise<number>,
): Promise<number> {
  const force = argv.includes("--force");
  let discardPreparedUpdate: (() => Promise<void>) | undefined;
  if (!force) {
    // prepareOnlineUpdate ä¼šä¸‹è½½ã€è§£åŽ‹å¹¶å†™å…¥ pending releaseï¼›æ—§æµç¨‹åœ¨å‡†å¤‡å®ŒæˆåŽ
    // æ‰ç”± apply-update æ£€æŸ¥è¿è¡Œä»»åŠ¡ï¼Œå¯¼è‡´ guard æ‹’ç»æ—¶ä»ç•™ä¸‹ç½‘ç»œå’Œç£ç›˜å‰¯ä½œç”¨ã€‚å…ˆæ£€æŸ¥å·²çŸ¥çš„
    // è¿è¡Œä»»åŠ¡ï¼Œå¹¶åœ¨å‡†å¤‡å®ŒæˆåŽå†æ¬¡æ£€æŸ¥ï¼›æœ€ç»ˆ apply-update guard ä»è¦†ç›–æœ€åŽä¸€å°æ®µç«žæ€ã€‚
    const result = updatePreparationResultSchema.parse(
      await requestRustControl(layout, "prepare-update"),
    );
    if (result.status === "blocked") throw new Error("Running tasks require --force for update");
  }
  const preparation = await prepareOnlineUpdate(layout);
  discardPreparedUpdate = "discard" in preparation ? preparation.discard : undefined;
  if (preparation.status === "up-to-date") {
    if (json) stdout(io, preparation);
    else stdout(io, `ZCode Server ${preparation.version} is already up to date`);
    return 0;
  }
  if (!force && discardPreparedUpdate) {
    const discard = discardPreparedUpdate;
    try {
      const result = updatePreparationResultSchema.parse(
        await requestRustControl(layout, "prepare-update"),
      );
      if (result.status === "blocked") {
        await discardPreparedUpdateBestEffort(discard);
        discardPreparedUpdate = undefined;
        throw new Error("Running tasks require --force for update");
      }
    } catch (error: unknown) {
      if (isRunningTaskUpdateGuard(error)) throw error;
      await discardPreparedUpdateBestEffort(discard);
      discardPreparedUpdate = undefined;
      throw error;
    }
  }
  try {
    const result = await applyUpdate();
    discardPreparedUpdate = undefined;
    return result;
  } catch (error: unknown) {
    if (isRunningTaskUpdateGuard(error)) {
      await discardPreparedUpdateBestEffort(discardPreparedUpdate);
      discardPreparedUpdate = undefined;
    }
    throw error;
  }
}
