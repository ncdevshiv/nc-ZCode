// Side-by-side parity check for the provisioning envelope:
// validate a Rust-produced envelope (src/remote_host_deploy / provisioning
// source) against the TypeScript `providerProvisioningEnvelopeSchema`.
//
// Usage:
//   bun native/tools/check-provisioning-envelope-parity.mjs <envelope.json>
import { readFileSync } from "node:fs";

import { providerProvisioningEnvelopeSchema } from "../../packages/shared/src/provider-provisioning.js";

const path = process.argv[2];
if (!path) {
  console.error("usage: bun check-provisioning-envelope-parity.mjs <envelope.json>");
  process.exit(2);
}
const raw = JSON.parse(readFileSync(path, "utf8"));
const result = providerProvisioningEnvelopeSchema.safeParse(raw);
if (!result.success) {
  console.error("[provisioning-parity] FAIL");
  for (const issue of result.error.issues) {
    console.error(`  ${issue.path.join(".")}: ${issue.message}`);
  }
  process.exit(1);
}
const providers = result.data.personalConfig.providerConfigRules.providerRules.length;
const models =
  result.data.personalConfig.modelConfigRules.providerModelRules.length +
  result.data.personalConfig.modelConfigRules.manualProviderModelRules.length;
console.log(
  `[provisioning-parity] PASS: envelope matches providerProvisioningEnvelopeSchema ` +
    `(providers=${providers}, models=${models}, credentials=${result.data.credentials.length})`,
);
