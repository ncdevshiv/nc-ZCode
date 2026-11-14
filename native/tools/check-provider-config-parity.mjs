#!/usr/bin/env bun
// Side-by-side provider config codec parity.
//
// Both readers consume the same fixture:
// - TypeScript: packages/provider-node/src/provider-config-file-codec.ts
// - Rust: nc-code-services-provider/src/personal_config.rs (provider_config_codec bin)
//
// Run: bun native/tools/check-provider-config-parity.mjs
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import {
  decodeProviderConfigFile,
  encodeProviderConfigFile,
} from "../../packages/provider-node/src/provider-config-file-codec.ts";

const root = resolve(import.meta.dir, "../..");
const fixturePath = resolve(
  root,
  "native/crates/nc-code-host/tests/fixtures/provider-config-parity.json",
);
const rustBinary = resolve(
  root,
  "native/target/debug",
  process.platform === "win32" ? "provider_config_codec.exe" : "provider_config_codec",
);

function sortValue(value) {
  if (Array.isArray(value)) return value.map(sortValue);
  if (value && typeof value === "object") {
    return Object.fromEntries(
      Object.keys(value)
        .sort()
        .map((key) => [key, sortValue(value[key])]),
    );
  }
  return value;
}

function assertEqual(left, right, label) {
  const leftText = JSON.stringify(sortValue(left));
  const rightText = JSON.stringify(sortValue(right));
  if (leftText !== rightText) {
    console.error(`[provider-config-parity] ${label} mismatch`);
    console.error(`TS:   ${leftText}`);
    console.error(`Rust: ${rightText}`);
    process.exit(1);
  }
}

const fixture = JSON.parse(readFileSync(fixturePath, "utf8"));

const tsCanonical = encodeProviderConfigFile(decodeProviderConfigFile(fixture));
const rust = spawnSync(rustBinary, [], {
  input: JSON.stringify(fixture),
  encoding: "utf8",
});
if (rust.status !== 0) {
  console.error(`[provider-config-parity] Rust codec failed: ${rust.stderr}`);
  process.exit(1);
}
const rustCanonical = JSON.parse(rust.stdout);
assertEqual(tsCanonical, rustCanonical, "valid fixture canonical form");

const invalid = { ...fixture, schemaVersion: 2 };
let tsRejected = false;
try {
  decodeProviderConfigFile(invalid);
} catch {
  tsRejected = true;
}
const rustInvalid = spawnSync(rustBinary, [], {
  input: JSON.stringify(invalid),
  encoding: "utf8",
});
if (!tsRejected || rustInvalid.status === 0) {
  console.error("[provider-config-parity] future schemaVersion was not rejected on both sides");
  process.exit(1);
}

console.log(
  "[provider-config-parity] PASS: TS/Rust canonical forms match; future schemaVersion rejected",
);
