import assert from "node:assert/strict";
import { mkdtemp, rm } from "node:fs/promises";
import { existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { createProviderConfigRuntime } from "../src/model-provider/providerConfigRuntime.js";

const builtinPath = fileURLToPath(
  new URL("../../../config/provider/zcode-builtin.json", import.meta.url),
);

test("provider config runtime is local-only and never schedules a remote refresh", async () => {
  const dir = await mkdtemp(join(tmpdir(), "zcode-provider-local-only-"));
  const personalPath = join(dir, "provider_config.json");
  const runtime = createProviderConfigRuntime({
    zcodeBuiltinFilePath: builtinPath,
    personalFilePath: personalPath,
    personalPollingIntervalMs: false,
    watch: false,
  });
  try {
    let checks = 0;
    const dispose = runtime.onDidCheckZCodeBuiltin(async () => {
      checks += 1;
    });
    await runtime.start();
    // `start()` runs one check cycle; the listener is the account-recovery hook.
    assert.equal(checks, 1);
    assert.equal(await runtime.refreshZCodeBuiltin({ force: true }), "skipped");
    assert.equal(existsSync(join(dir, "zcode-builtin-refresh.json")), false);
    dispose();
  } finally {
    runtime.dispose();
    await rm(dir, { recursive: true, force: true });
  }
});
