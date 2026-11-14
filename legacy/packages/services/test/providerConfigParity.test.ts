import assert from "node:assert/strict";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { createProviderConfigRuntime } from "../src/model-provider/providerConfigRuntime.js";

// Shared with native/crates/nc-code-host/tests/provider_config_parity.rs.
const personalFixture = fileURLToPath(
  new URL(
    "../../../native/crates/nc-code-host/tests/fixtures/provider-config-parity.json",
    import.meta.url,
  ),
);
const builtinFixture = fileURLToPath(
  new URL("../../../config/provider/zcode-builtin.json", import.meta.url),
);

test("provider runtime reads the same store fixture as the native host", async () => {
  const dir = await mkdtemp(join(tmpdir(), "zcode-provider-parity-"));
  const runtime = createProviderConfigRuntime({
    zcodeBuiltinFilePath: builtinFixture,
    personalFilePath: personalFixture,
    personalPollingIntervalMs: false,
    watch: false,
  });
  try {
    await runtime.start();
    const config = await runtime.configService.read();
    const rule = config.personalProviders.getRule("parity-provider");
    assert.ok(rule, "parity-provider must be parsed from the shared fixture");
    assert.equal(rule.providerName, "parity-provider");
    assert.equal(rule.enabled, true);
    assert.equal(rule.config.api?.type, "openai-chat-completions");
    assert.equal(rule.config.api?.baseUrl, "https://provider.example/v1");
    assert.equal(rule.config.access?.toJSON().apiKey, "test-only-key");
    const model = config.personalModels.getExact("parity-provider", "parity-model");
    assert.ok(model, "parity-model must be parsed from the shared fixture");
    // Local-only config: forcing a refresh is a no-op, not a network request.
    assert.equal(await runtime.refreshZCodeBuiltin({ force: true }), "skipped");
  } finally {
    runtime.dispose();
    await rm(dir, { recursive: true, force: true });
  }
});
