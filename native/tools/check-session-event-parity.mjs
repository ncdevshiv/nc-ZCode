// Side-by-side parity check: validate the Rust host's persisted session event
// ledger against the TypeScript `zcodeSessionEventSchema`.
//
// The Rust side is exercised for real: a scripted Anthropic-SSE provider answers
// one `zcode-host --prompt` turn, the host writes `sessions/<id>/events.jsonl`,
// and every persisted line is parsed by the same zod discriminated union the
// frontend/CLI use. A shape drift fails here instead of in the app.
//
// Plain ESM (not TypeScript) so the repository's language boundary stays intact.
// Run with Bun, which resolves the `.js` → `.ts` imports of the shared package:
//   bun native/tools/check-session-event-parity.mjs [--keep]
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { zcodeSessionEventSchema } from "../../packages/shared/src/zcode-protocol/index.js";

const ANSWER = "EVENT-PARITY-OK";
const toolDir = dirname(fileURLToPath(import.meta.url));

function json(value) {
  return JSON.stringify(value);
}

function textSse(text) {
  return (
    `event: message_start\ndata: ${json({
      type: "message_start",
      message: {
        id: "msg_parity",
        type: "message",
        role: "assistant",
        content: [],
        model: "test-model",
        usage: { input_tokens: 10, output_tokens: 1 },
      },
    })}\n\n` +
    `event: content_block_start\ndata: ${json({
      type: "content_block_start",
      index: 0,
      content_block: { type: "text", text: "" },
    })}\n\n` +
    `event: content_block_delta\ndata: ${json({
      type: "content_block_delta",
      index: 0,
      delta: { type: "text_delta", text },
    })}\n\n` +
    `event: content_block_stop\ndata: ${json({
      type: "content_block_stop",
      index: 0,
    })}\n\n` +
    `event: message_delta\ndata: ${json({
      type: "message_delta",
      delta: { stop_reason: "end_turn" },
      usage: { output_tokens: 5 },
    })}\n\n` +
    `event: message_stop\ndata: ${json({ type: "message_stop" })}\n\n`
  );
}

function hostBinary() {
  if (process.env.ZCODE_HOST_BIN) return process.env.ZCODE_HOST_BIN;
  const repo = resolve(toolDir, "..", "..");
  const debug = join(repo, "native", "target", "debug", "zcode-host.exe");
  if (existsSync(debug)) return debug;
  const release = join(repo, "native", "target", "release", "zcode-host.exe");
  if (existsSync(release)) return release;
  throw new Error("zcode-host binary not found; build it or set ZCODE_HOST_BIN");
}

async function main() {
  const keep = process.argv.includes("--keep");
  const body = textSse(ANSWER);
  const server = createServer((request, response) => {
    if (request.method !== "POST") {
      response.writeHead(405).end();
      return;
    }
    request.resume();
    request.on("end", () => {
      response.writeHead(200, {
        "content-type": "text/event-stream",
        "cache-control": "no-cache",
      });
      response.end(body);
    });
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  const port = server.address().port;

  const base = mkdtempSync(join(tmpdir(), "zcode-event-parity-"));
  const workspace = join(base, "workspace");
  const dataDir = join(base, "data");
  const configPath = join(base, "provider.json");
  mkdirSync(workspace, { recursive: true });
  mkdirSync(dataDir, { recursive: true });
  writeFileSync(
    configPath,
    JSON.stringify({
      kind: "anthropic",
      baseUrl: `http://127.0.0.1:${port}`,
      apiKey: "test-key-not-a-real-credential",
      model: "test-model",
      maxTokens: 256,
    }),
  );

  const child = spawn(
    hostBinary(),
    [
      "--workspace",
      workspace,
      "--data-dir",
      dataDir,
      "--provider-config",
      configPath,
      "--prompt",
      "say the parity words",
    ],
    { stdio: ["ignore", "pipe", "pipe"] },
  );
  let stdout = "";
  let stderr = "";
  child.stdout.on("data", (chunk) => (stdout += String(chunk)));
  child.stderr.on("data", (chunk) => (stderr += String(chunk)));
  const exitCode = await new Promise((done) => child.on("close", (code) => done(code ?? 1)));
  server.close();

  if (exitCode !== 0 || stdout.trim() !== ANSWER) {
    throw new Error(
      `host turn failed (exit ${exitCode}, stdout=${JSON.stringify(stdout)}): ${stderr}`,
    );
  }

  const sessionsDir = join(dataDir, "sessions");
  const sessionIds = readdirSync(sessionsDir, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .map((entry) => entry.name);
  if (sessionIds.length !== 1) {
    throw new Error(`expected exactly one session, found ${sessionIds.length}`);
  }
  const eventsPath = join(sessionsDir, sessionIds[0], "events.jsonl");
  const lines = readFileSync(eventsPath, "utf8")
    .split("\n")
    .filter((line) => line.trim().length > 0);

  const failures = [];
  let previousSeq = 0;
  const types = new Set();
  for (const [index, line] of lines.entries()) {
    let parsed;
    try {
      parsed = JSON.parse(line);
    } catch (error) {
      failures.push(`line ${index + 1}: invalid JSON (${String(error)})`);
      continue;
    }
    const result = zcodeSessionEventSchema.safeParse(parsed);
    if (!result.success) {
      failures.push(
        `line ${index + 1} (${parsed.type}): ${result.error.issues
          .map((issue) => `${issue.path.join(".")}: ${issue.message}`)
          .join("; ")}`,
      );
      continue;
    }
    const event = result.data;
    if (event.seq <= previousSeq) {
      failures.push(`line ${index + 1}: seq ${event.seq} is not after ${previousSeq}`);
    }
    previousSeq = event.seq;
    types.add(event.type);
  }

  // The lifecycle the ledger must describe for one real turn.
  for (const expected of [
    "session.created",
    "turn.started",
    "message.upserted",
    "part.upserted",
    "turn.completed",
  ]) {
    if (!types.has(expected)) failures.push(`missing event type ${expected}`);
  }
  const completed = lines
    .map((line) => JSON.parse(line))
    .find((event) => event.type === "turn.completed");
  if (completed?.payload?.response !== ANSWER) {
    failures.push(`turn.completed.response = ${JSON.stringify(completed?.payload?.response)}`);
  }
  if (completed?.payload?.resultType !== "success") {
    failures.push(`turn.completed.resultType = ${JSON.stringify(completed?.payload?.resultType)}`);
  }

  if (failures.length > 0) {
    console.error(`[event-parity] FAIL: ${failures.length} problem(s)`);
    for (const failure of failures) console.error(`  - ${failure}`);
    if (keep) console.error(`[event-parity] kept ${base}`);
    process.exitCode = 1;
    return;
  }

  console.log(
    `[event-parity] PASS: ${lines.length} persisted events match zcodeSessionEventSchema ` +
      `(seq 1..${previousSeq}); types=${[...types].sort().join(",")}`,
  );
  if (keep) console.log(`[event-parity] kept ${base}`);
  else rmSync(base, { recursive: true, force: true });
}

await main();
