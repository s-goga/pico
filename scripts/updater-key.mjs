#!/usr/bin/env node
// Generates the updater signing key pair and puts the public key into
// src-tauri/tauri.conf.json (plugins.updater.pubkey).
//
// Usage: node scripts/updater-key.mjs [path/to/private.key] [--force]
//   default path: ~/.tauri/<app-slug>.key; password: $TAURI_SIGNING_PRIVATE_KEY_PASSWORD (empty if unset)
//
// Then add GitHub secrets TAURI_SIGNING_PRIVATE_KEY (the private key file's contents)
// and TAURI_SIGNING_PRIVATE_KEY_PASSWORD. BACK THE PRIVATE KEY UP: without it,
// installed copies can never be updated again.
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const confPath = join(ROOT, "src-tauri", "tauri.conf.json");
const conf = JSON.parse(readFileSync(confPath, "utf8"));
const slug = conf.productName.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");

const args = process.argv.slice(2);
const force = args.includes("--force");
const keyPath = resolve(args.find((a) => !a.startsWith("--")) ?? join(homedir(), ".tauri", `${slug}.key`));

if (existsSync(keyPath) && !force) {
  console.error(`${keyPath} exists; reusing it (pass --force to replace it, which breaks updates for existing installs).`);
} else {
  mkdirSync(dirname(keyPath), { recursive: true });
  const pw = process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ?? "";
  execFileSync("pnpm", ["exec", "tauri", "signer", "generate", "--ci", "-p", pw, "-w", keyPath, ...(force ? ["-f"] : [])], {
    cwd: ROOT,
    stdio: ["ignore", "ignore", "inherit"],
    shell: process.platform === "win32",
  });
}

const pubkey = readFileSync(`${keyPath}.pub`, "utf8").trim();
conf.plugins ??= {};
conf.plugins.updater = { ...conf.plugins.updater, pubkey };
writeFileSync(confPath, JSON.stringify(conf, null, 2) + "\n");
console.log(`private key: ${keyPath}  (back it up; never commit it)`);
console.log(`public key -> ${confPath} plugins.updater.pubkey`);
