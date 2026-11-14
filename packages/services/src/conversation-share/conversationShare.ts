/* oxlint-disable eslint(max-lines) -- Share çš„é”™è¯¯/é¢„æ£€å…¬å…±å¥‘çº¦ä¸Žè·¨ RPC è„±æ•è§„åˆ™å¿…é¡»ä¿æŒåœ¨åŒä¸€è¾¹ç•Œï¼Œé¿å… UIã€Host å’Œ API å„è‡ªæ¼‚ç§»ã€‚ */
import type {
  ConversationShareAccessMode,
  ConversationShareCapabilities,
  ConversationShareContinuation,
  ConversationSharePreview,
  ConversationShareRecord,
  Locale,
} from "@zcode/shared";
import { ServiceChannels } from "@zcode/shared";
import type { ConversationRow } from "@zcode/shared/zcode-protocol-v4";
import { Event as RpcEvent, type Event } from "@zcode/rpc";

import { createServiceDescriptor } from "../descriptors.js";
export type ConversationShareClientErrorKind =
  | "authentication_required"
  | "feature_disabled"
  | "invalid_contract"
  | "invalid_conversation"
  | "disclosure_required"
  | "unsafe_structure"
  | "artifact_not_allowed"
  | "limit_exceeded"
  | "upload_incomplete"
  | "not_found"
  | "expired"
  | "import_not_allowed"
  | "rate_limited"
  | "network"
  | "safety_check_pending"
  | "unsupported_schema_version"
  | "unknown";

export type ConversationShareSelection =
  | { kind: "all" }
  | { kind: "productTurns"; productTurnIds: string[] }
  | { kind: "rowAnchors"; rowIds: number[] };

export interface PublishTextConversationInput {
  workspacePath: string;
  workspaceIdentity?: string;
  remoteSessionId?: string;
  sessionId: string;
  title: string;
  accessMode: ConversationShareAccessMode;
  selection: ConversationShareSelection;
  clientRequestId: string;
  disclosureAcceptedAt: number;
  /** ç•Œé¢è¯­è¨€ï¼›å†³å®šè¿”å›žçš„ share_url è½åœ¨ä¸­æ–‡ç«™è¿˜æ˜¯è‹±æ–‡ç«™ã€‚ç¼ºçœä¸æ”¹å†™æœåŠ¡ç«¯ä¸‹å‘çš„é“¾æŽ¥ã€‚ */
  locale?: Locale;
}

export interface ConversationSharePreflightInput {
  workspacePath: string;
  workspaceIdentity?: string;
  remoteSessionId?: string;
  sessionId: string;
  selection: ConversationShareSelection;
}

export interface ConversationShareAllowedArtifact {
  type: string;
  extensions: readonly string[];
  mimeTypes: readonly string[];
  displayName?: string;
}

export interface ConversationShareTurnPreflightResult {
  productTurnId: string;
  turnFingerprint?: string;
  blockingIssues: readonly ConversationShareFailureIssue[];
  skippableWarnings: readonly ConversationShareFailureIssue[];
  deferredIssues: readonly ConversationShareFailureIssue[];
}

export interface ConversationSharePreflightResult {
  revision: number;
  logEpoch: string;
  capabilitiesFingerprint: string;
  blockingIssues: readonly ConversationShareFailureIssue[];
  skippableWarnings: readonly ConversationShareFailureIssue[];
  deferredIssues: readonly ConversationShareFailureIssue[];
  supportedArtifactTypes: readonly ConversationShareAllowedArtifact[];
  turnResults: readonly ConversationShareTurnPreflightResult[];
}

export type ConversationShareServiceErrorKind =
  | ConversationShareClientErrorKind
  | "artifact_protocol_not_ready"
  | "connection_unavailable"
  | "invalid_selection"
  | "safety_check_timeout";

export type ConversationShareFailureReasonCode =
  | "running_turn"
  | "streaming_row"
  | "active_tool_call"
  | "active_subagent"
  | "input_attachment"
  | "input_attachment_unavailable"
  | "inline_tool_image"
  | "unsupported_timeline"
  | "unsafe_url"
  | "missing_product_turn"
  | "invalid_selection"
  | "artifact_type_not_allowed"
  | "artifact_extension_missing"
  | "artifact_outside_workspace"
  | "artifact_changed"
  | "artifact_read_failed"
  // å·²çŸ¥å®¹é‡è¶…é™ï¼šé™„ä»¶çœŸå®žå¤§å°è¶…è¿‡æœåŠ¡ç«¯ max_artifact_bytes æˆ–é€šé“å¯æ¬è¿ä¸Šé™ã€‚
  // ä¸Ž artifact_read_failedï¼ˆä¸ç¡®å®šï¼‰ä¸åŒï¼Œå®ƒåœ¨é€‰æ‹©é˜¶æ®µå°±æ˜¯ç¡®å®šé˜»æ–­ã€‚
  | "artifact_size_limit"
  | "artifact_manifest"
  | "payload_limit"
  | "no_shareable_content"
  | "stale_conversation"
  | "artifact_protocol_not_ready"
  | "invalid_conversation";

export type ConversationShareFailureIssueCode =
  | ConversationShareFailureReasonCode
  | "rows_limit"
  | "artifact_count_limit"
  | "artifact_total_size_limit"
  | "payload_size_limit"
  | "upload_incomplete"
  | "unknown";

export interface ConversationShareFailureIssue {
  code: ConversationShareFailureIssueCode;
  scope: "conversation" | "turn" | "artifact" | "transport";
  rowId?: number;
  turnOrdinal?: number;
  /**
   * é—®é¢˜æ‰€å±žçš„ product turn èº«ä»½ã€‚
   *
   * UI çš„ã€Œå–æ¶ˆé€‰æ‹©è¯¥è½®ã€æ›¾ç”¨ turnOrdinal åŽ»ç´¢å¼•è‡ªå·±çš„ per-query åˆ—è¡¨ï¼Œ
   * è€Œ turnOrdinal æ˜¯ service æŒ‰å…¨éƒ¨ turnHeader ç¼–å·çš„åºå·ï¼Œä¸¤å¥—ç¼–å·åœ¨å«ç³»ç»Ÿä¸Šä¸‹æ–‡è½®
   * æˆ–å¤š steer query çš„ä¼šè¯é‡Œå¿…ç„¶é”™ä½ï¼Œå¯¼è‡´å–æ¶ˆåˆ°åˆ«çš„è½®æ¬¡ã€‚è½®æ¬¡å®šä½å¿…é¡»æŒ‰èº«ä»½ï¼Œ
   * turnOrdinal åªç”¨äºŽå±•ç¤ºæ–‡æ¡ˆã€‚
   */
  productTurnId?: string;
  artifactDisplayName?: string;
  artifactType?: string;
  extension?: string;
  mimeType?: string;
  actual?: number;
  limit?: number;
  retryAfterMs?: number;
  phase?: ConversationSharePublishProgress["phase"] | "downloading" | "installing" | "committing";
  allowedFormats?: readonly string[];
  allowedArtifacts?: readonly ConversationShareAllowedArtifact[];
  availability?:
    | "not_found"
    | "permission_denied"
    | "connection_unavailable"
    | "changed"
    | "unknown";
}

type ConversationShareFailureDiagnosticValue = string | number | boolean;
type ConversationShareFailureDiagnostics = Readonly<
  Record<string, ConversationShareFailureDiagnosticValue>
>;

function inferFailureReasonCode(message: string): ConversationShareFailureReasonCode {
  if (/Running turns/iu.test(message)) return "running_turn";
  if (/Streaming rows/iu.test(message)) return "streaming_row";
  if (/Active tool calls/iu.test(message)) return "active_tool_call";
  if (/Active subagents|subagent detail/iu.test(message)) return "active_subagent";
  if (/attachments?|public input contains local write identity/iu.test(message)) {
    return "input_attachment";
  }
  if (/Inline tool images/iu.test(message)) return "inline_tool_image";
  if (/Timeline|fork|checkpoint|summary references/iu.test(message)) {
    return "unsupported_timeline";
  }
  if (/Local and inline URLs/iu.test(message)) return "unsafe_url";
  if (/missing its product turn|product turn identity/iu.test(message)) {
    return "missing_product_turn";
  }
  if (/Selected product turns|selected row|selection/iu.test(message)) {
    return "invalid_selection";
  }
  if (/not allowed by server capabilities/iu.test(message)) return "artifact_type_not_allowed";
  if (/extension is missing/iu.test(message)) return "artifact_extension_missing";
  if (/outside the workspace/iu.test(message)) return "artifact_outside_workspace";
  if (/changed after|file changed|size\/mtime/iu.test(message)) return "artifact_changed";
  // æœ¬åœ°/è¿œç¨‹ artifact source çš„å…œåº•æ¶ˆæ¯æ˜¯ "artifact cannot be read"ï¼Œ
  // æ—§æ­£åˆ™åªè¦†ç›– ended|source|chunk|readableï¼Œè¯»å¤±è´¥å› æ­¤è¢«è¯¯åˆ¤ä¸º invalid_conversationã€‚
  if (/artifact (?:ended|source|chunk|readable|cannot be read)/iu.test(message)) {
    return "artifact_read_failed";
  }
  if (/artifact (?:identifiers|manifest|acknowledgement|missing)/iu.test(message)) {
    return "artifact_manifest";
  }
  if (/payload|too many rows|too many artifacts/iu.test(message)) return "payload_limit";
  return "invalid_conversation";
}

interface ConversationShareFailureDetails {
  requestId?: string;
  status?: number;
  code?: number;
  reasonCode?: ConversationShareFailureReasonCode;
  diagnostics?: ConversationShareFailureDiagnostics;
  issues?: readonly ConversationShareFailureIssue[];
  issueCount?: number;
  omittedIssueCount?: number;
  /** ä»…ç”¨äºŽ host ä¾§è¯Šæ–­çš„åº•å±‚é”™è¯¯ï¼›ç»ä¸è¿›å…¥å‘ç»™ Renderer çš„ detailsã€‚ */
  cause?: unknown;
}

const SAFE_FAILURE_DIAGNOSTIC_KEYS = new Set([
  "rowKind",
  "rowId",
  "field",
  "artifactType",
  "extension",
  "phase",
  "expectedBytes",
  "actualBytes",
  "errno",
]);

const MAX_FAILURE_ISSUES = 5;

function sanitizeFailureIssue(
  issue: ConversationShareFailureIssue,
): ConversationShareFailureIssue | null {
  const safeString = (value: string | undefined): string | undefined =>
    value && value.length <= 128 && !/[\\/]|:\/\//u.test(value) ? value : undefined;
  const safeMimeType = (value: string | undefined): string | undefined =>
    value && value.length <= 128 && /^[A-Za-z0-9.+-]+\/[A-Za-z0-9.+-]+$/u.test(value)
      ? value
      : undefined;
  const artifactDisplayName = issue.artifactDisplayName?.trim();
  // displayName å«è·¯å¾„/URL æˆ–è¶…é•¿æ—¶ï¼Œæ•´æ¡ issue è¿”å›ž null ä¼šè¢«è¿‡æ»¤â€”â€”è„±æ•ç›®æ ‡æ˜¯
  // ä¸æ³„éœ²è·¯å¾„ï¼Œè€Œä¸æ˜¯ä¸¢æŽ‰æ•´æ¡è¯Šæ–­ä¿¡æ¯ã€‚æ”¹ä¸ºåªå‰¥ç¦»è¯¥å­—æ®µï¼Œä¿ç•™ code/scope ç­‰å®šä½ä¿¡æ¯ã€‚
  const safeArtifactDisplayName =
    artifactDisplayName &&
    artifactDisplayName.length <= 128 &&
    !/[\\/]|:\/\//u.test(artifactDisplayName)
      ? artifactDisplayName
      : undefined;
  const allowedFormats = issue.allowedFormats
    ?.map((value) => value.trim())
    .filter((value) => value.length > 0 && value.length <= 128 && !/[\\/]|:\/\//u.test(value));
  const allowedArtifacts = issue.allowedArtifacts
    ?.map((artifact) => ({
      type: artifact.type.trim(),
      extensions: artifact.extensions
        .map((extension) => extension.trim().replace(/^\./u, ""))
        .filter((extension) => extension.length > 0 && extension.length <= 32),
      mimeTypes: artifact.mimeTypes
        .map((mimeType) => mimeType.trim().toLowerCase())
        .filter((mimeType) => /^[A-Za-z0-9.+-]+\/[A-Za-z0-9.+-]+$/u.test(mimeType)),
      ...(artifact.displayName &&
      artifact.displayName.length <= 64 &&
      !/[\\/]|:\/\//u.test(artifact.displayName)
        ? { displayName: artifact.displayName.trim() }
        : {}),
    }))
    .filter(
      (artifact) =>
        artifact.type.length > 0 &&
        !/[\\/]|:\/\//u.test(artifact.type) &&
        artifact.extensions.length > 0,
    );
  return {
    code: issue.code,
    scope: issue.scope,
    ...(issue.rowId === undefined ? {} : { rowId: issue.rowId }),
    ...(issue.turnOrdinal === undefined ? {} : { turnOrdinal: issue.turnOrdinal }),
    ...(typeof issue.productTurnId === "string" && issue.productTurnId.length > 0
      ? { productTurnId: issue.productTurnId }
      : {}),
    ...(safeArtifactDisplayName ? { artifactDisplayName: safeArtifactDisplayName } : {}),
    ...(safeString(issue.artifactType) ? { artifactType: safeString(issue.artifactType) } : {}),
    ...(safeString(issue.extension) ? { extension: safeString(issue.extension) } : {}),
    ...(safeMimeType(issue.mimeType) ? { mimeType: safeMimeType(issue.mimeType) } : {}),
    ...(issue.actual === undefined ? {} : { actual: issue.actual }),
    ...(issue.limit === undefined ? {} : { limit: issue.limit }),
    ...(issue.retryAfterMs === undefined ? {} : { retryAfterMs: issue.retryAfterMs }),
    ...(issue.phase === undefined ? {} : { phase: issue.phase }),
    ...(allowedFormats && allowedFormats.length > 0 ? { allowedFormats } : {}),
    ...(allowedArtifacts && allowedArtifacts.length > 0 ? { allowedArtifacts } : {}),
    ...(issue.availability === undefined ? {} : { availability: issue.availability }),
  };
}

/**
 * æŠŠ issue åˆ—è¡¨è£å‰ªå¹¶æ¸…æ´—æˆå¯å®‰å…¨è·¨ RPC çš„è½½è·ï¼Œè¿”å›žè¢«çœç•¥çš„æ¡æ•°ã€‚
 * éžé˜»æ–­ warning ä¸Žé˜»æ–­ issue å…±ç”¨åŒä¸€å¥—è„±æ•è§„åˆ™ã€‚
 */
export function sanitizeConversationShareIssues(issues: readonly ConversationShareFailureIssue[]): {
  issues: readonly ConversationShareFailureIssue[];
  issueCount: number;
  omittedIssueCount: number;
} {
  const sanitized = issues
    .slice(0, MAX_FAILURE_ISSUES)
    .map(sanitizeFailureIssue)
    .filter((issue): issue is ConversationShareFailureIssue => issue !== null);
  return {
    issues: sanitized,
    issueCount: issues.length,
    omittedIssueCount: Math.max(0, issues.length - sanitized.length),
  };
}

function sanitizeFailureDiagnostics(
  diagnostics: ConversationShareFailureDiagnostics | undefined,
): ConversationShareFailureDiagnostics | undefined {
  if (!diagnostics) return undefined;
  const safe: Record<string, ConversationShareFailureDiagnosticValue> = {};
  for (const [key, value] of Object.entries(diagnostics)) {
    if (!SAFE_FAILURE_DIAGNOSTIC_KEYS.has(key)) continue;
    if (typeof value === "string" && (/[\\/]|:\/\//u.test(value) || value.length > 128)) continue;
    safe[key] = value;
  }
  return Object.keys(safe).length > 0 ? safe : undefined;
}

export class ConversationShareServiceError extends Error {
  readonly kind: ConversationShareServiceErrorKind;
  readonly requestId?: string;
  readonly status?: number;
  readonly code?: number;
  readonly reasonCode: ConversationShareFailureReasonCode;
  readonly diagnostics?: ConversationShareFailureDiagnostics;
  readonly issues?: readonly ConversationShareFailureIssue[];
  readonly issueCount: number;
  readonly omittedIssueCount: number;
  /** é€šè¿‡çŽ°æœ‰ RPC details å­—æ®µä¼ ç»™ Renderer çš„å®‰å…¨é”™è¯¯è½½è·ã€‚ */
  readonly details?: ConversationShareFailureDetails;

  constructor(
    kind: ConversationShareServiceErrorKind,
    message: string,
    details: ConversationShareFailureDetails = {},
  ) {
    super(message, ...(details.cause === undefined ? [] : [{ cause: details.cause }]));
    this.name = "ConversationShareServiceError";
    this.kind = kind;
    const requestId = details.requestId?.trim();
    if (requestId && /^[A-Za-z0-9._:-]{1,128}$/u.test(requestId)) {
      this.requestId = requestId;
    }
    if (Number.isSafeInteger(details.status)) this.status = details.status;
    if (Number.isSafeInteger(details.code)) this.code = details.code;
    this.reasonCode = details.reasonCode ?? inferFailureReasonCode(message);
    const diagnostics = sanitizeFailureDiagnostics(details.diagnostics);
    if (diagnostics) {
      this.diagnostics = diagnostics;
    }
    const sanitized = sanitizeConversationShareIssues(details.issues ?? []);
    this.issueCount = sanitized.issueCount;
    this.omittedIssueCount = sanitized.omittedIssueCount;
    if (sanitized.issues.length > 0) {
      this.issues = sanitized.issues;
    }
    const safeDetails: ConversationShareFailureDetails = {
      ...(this.requestId === undefined ? {} : { requestId: this.requestId }),
      ...(this.status === undefined ? {} : { status: this.status }),
      ...(this.code === undefined ? {} : { code: this.code }),
      reasonCode: this.reasonCode,
      ...(this.diagnostics === undefined ? {} : { diagnostics: this.diagnostics }),
      ...(this.issues === undefined ? {} : { issues: this.issues }),
      ...(this.issueCount > 0 ? { issueCount: this.issueCount } : {}),
      ...(this.issueCount > 0 ? { omittedIssueCount: this.omittedIssueCount } : {}),
    };
    if (Object.keys(safeDetails).length > 0) {
      this.details = safeDetails;
    }
  }
}

export interface ConversationSharePublishProgress {
  operationId: string;
  phase: "collecting" | "uploading" | "checking" | "complete";
  completedArtifacts: number;
  totalArtifacts: number;
  /**
   * éžé˜»æ–­æç¤ºï¼šå‘å¸ƒç…§å¸¸ç»§ç»­ï¼Œä½†è¿™äº›ç»“æžœç‰©è¢«è·³è¿‡ï¼ˆä¾‹å¦‚æ­£æ–‡å¼•ç”¨çš„æ–‡ä»¶å·²ä¸å­˜åœ¨ï¼‰ã€‚
   * å·²è¿‡ sanitizeConversationShareIssues è„±æ•ï¼Œå¯å®‰å…¨è·¨ RPCã€‚
   */
  warnings?: readonly ConversationShareFailureIssue[];
  omittedWarningCount?: number;
}

export interface ConversationShareImportProgress {
  operationId: string;
  phase: "downloading" | "installing" | "committing" | "complete";
  completedArtifacts: number;
  totalArtifacts: number;
}

export interface ImportConversationShareInput {
  shareCode: string;
  clientRequestId: string;
  /** å½“å‰ renderer æ•èŽ·çš„ç›®æ ‡ï¼›Deep Link æœ¬èº«ä¸å¾—æºå¸¦è·¯å¾„æˆ– identityã€‚ */
  targetWorkspacePath?: string;
  targetWorkspaceIdentity?: string;
  targetWorkspaceKind?: "local" | "remote";
  /** ç•Œé¢è¯­è¨€ï¼›å†³å®šå¯¼å…¥ä¼šè¯çš„æ ‡é¢˜å‰ç¼€ã€‚å›žé“¾æœ¬èº«å›ºå®šå­˜è§„èŒƒè·¯å¾„ã€‚ */
  locale?: Locale;
}

/** å¯¼å…¥æ—¶è½ç›˜çš„å…¬å¼€ rows å‰¯æœ¬ï¼›ä¼šè¯é‡Œçš„åªè¯»å—é å®ƒæ¸²æŸ“ï¼Œä¸å›žæºã€‚ */
export interface ImportedConversationShare {
  shareId: string;
  contextId: string;
  title: string;
  rows: ConversationRow[];
  /**
   * æœ¬ç«¯æ¸²æŸ“ä¸äº†ã€å·²è·³è¿‡çš„è¡Œæ•°ï¼ˆå‰¯æœ¬é‡Œæœ‰æ–° row kindï¼Œæˆ– formatVersion æ¯”æœ¬ç«¯æ–°ï¼‰ã€‚
   * >0 æ—¶åªè¯»å—é¡¶éƒ¨å¿…é¡»å‡ºè½¯æç¤ºï¼Œå¦åˆ™ç”¨æˆ·ä¼šä»¥ä¸ºå†…å®¹ä¸¢äº†ã€‚
   */
  unsupportedRowCount: number;
  artifacts: Array<{
    artifactId: string;
    displayName: string;
    mimeType?: string;
    workspaceRelativePath?: string;
  }>;
}

export interface ImportConversationShareResult {
  workspacePath: string;
  workspaceIdentity?: string;
  sessionId: string;
  contextId: string;
  shareUrl: string;
  title: string;
  reused: boolean;
  fallbackReason?: "remote_workspace" | "default_workspace";
}

export interface IConversationShareService {
  getCapabilities(): Promise<ConversationShareCapabilities>;
  preflight(input: ConversationSharePreflightInput): Promise<ConversationSharePreflightResult>;
  publish(
    input: PublishTextConversationInput,
    operationId: string,
  ): Promise<ConversationShareRecord>;
  onDynamicPublishProgress(operationId: string): Event<ConversationSharePublishProgress>;
  importShare(
    input: ImportConversationShareInput,
    operationId: string,
  ): Promise<ImportConversationShareResult>;
  onDynamicImportProgress(operationId: string): Event<ConversationShareImportProgress>;
  /** è¯»å–å¯¼å…¥æ—¶è½ç›˜çš„å…¬å¼€ rowsï¼›æ‰¾ä¸åˆ°è¿”å›ž nullï¼ˆä¼šè¯é‡Œå°±ä¸æ¸²æŸ“åªè¯»å—ï¼‰ã€‚ */
  getImportedConversation(input: {
    workspacePath: string;
    contextId: string;
  }): Promise<ImportedConversationShare | null>;
  getPreview(shareCode: string): Promise<ConversationSharePreview>;
  getContinuation(input: {
    shareCode: string;
    clientRequestId: string;
  }): Promise<ConversationShareContinuation>;
}

export const IConversationShareService = createServiceDescriptor<IConversationShareService>(
  ServiceChannels.ConversationShare,
);

/**
 * åˆ†äº«èƒ½åŠ›ä¸å¯ç”¨æ—¶çš„ç»Ÿä¸€é—¨ç¦å®žçŽ°ã€‚
 *
 * æ¯ä¸ªä¸æ”¯æŒåˆ†äº«çš„å®¿ä¸»ï¼ˆdesktop-attached remoteã€server remote ç­‰ï¼‰éƒ½è¦æ‹’ç»å…¨éƒ¨
 * å†™æ“ä½œå¹¶è¿”å›žç©ºäº‹ä»¶æµã€‚æ‰‹å†™ä¼šè®© IConversationShareService æ–°å¢žæ–¹æ³•æ—¶æ¼æ”¹æŸä¸ªå®¿ä¸»ï¼Œ
 * æ‰€ä»¥ç”±è¿™é‡Œé›†ä¸­ç”Ÿæˆã€‚
 */
export function createUnsupportedConversationShareService(options: {
  message: string;
  /** å¯é€‰å®¡è®¡é’©å­ï¼šå®¿ä¸»æƒ³è®°å½•è¢«æ‹’ç»çš„åŠ¨ä½œåæ—¶ä¼ å…¥ã€‚ */
  onRejected?: (action: string) => void;
}): IConversationShareService {
  const reject = (action: string) => async (): Promise<never> => {
    options.onRejected?.(action);
    throw new ConversationShareServiceError("feature_disabled", options.message);
  };
  const noEvents = () => RpcEvent.None;
  return {
    getCapabilities: reject("getCapabilities"),
    preflight: reject("preflight"),
    publish: reject("publish"),
    onDynamicPublishProgress: noEvents,
    importShare: reject("importShare"),
    onDynamicImportProgress: noEvents,
    // åªè¯»æŸ¥è¯¢ï¼šä¸å¯ç”¨çŽ¯å¢ƒä¸‹è¿”å›ž null è€Œä¸æ˜¯æŠ›é”™ï¼Œä¼šè¯é‡Œå°±æ˜¯ä¸æ¸²æŸ“åªè¯»å—ã€‚
    getImportedConversation: async () => null,
    getPreview: reject("getPreview"),
    getContinuation: reject("getContinuation"),
  };
}
