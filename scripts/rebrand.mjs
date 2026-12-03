#!/usr/bin/env node
// Rename the app and regenerate icons.
//   node scripts/rebrand.mjs "My App" [com.example.myapp]
// The name lives only in src-tauri/tauri.conf.json (productName); Rust, the UI,
// window title, tray and default User-Agent all derive from it.
// NOTE: changing the identifier moves the app data directory.

import { execSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const [name, identifier] = process.argv.slice(2);
if (!name) {
  console.error('usage: node scripts/rebrand.mjs "App Name" [identifier]');
  process.exit(1);
}

const confPath = join(ROOT, "src-tauri", "tauri.conf.json");
const conf = JSON.parse(readFileSync(confPath, "utf8"));
conf.productName = name;
if (identifier) conf.identifier = identifier;
writeFileSync(confPath, JSON.stringify(conf, null, 2) + "\n");
console.log(`productName=${conf.productName} identifier=${conf.identifier}`);

execSync(`node "${join(ROOT, "scripts", "icons.mjs")}"`, { cwd: ROOT, stdio: "inherit" });
