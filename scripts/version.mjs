#!/usr/bin/env node
// Sets the app version everywhere it lives (the updater compares it with the
// release's `latest.json`, and CI checks it against the git tag).
//
// Usage: node scripts/version.mjs 1.2.3      set the version
//        node scripts/version.mjs --check v1.2.3   exit 1 unless all files say 1.2.3
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const SEMVER = /^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?$/;

// Each file: how to read its version and how to replace it.
const FILES = {
  "src-tauri/tauri.conf.json": {
    get: (s) => JSON.parse(s).version,
    set: (s, v) => s.replace(/("version"\s*:\s*")[^"]*(")/, `$1${v}$2`),
  },
  "package.json": {
    get: (s) => JSON.parse(s).version,
    set: (s, v) => s.replace(/("version"\s*:\s*")[^"]*(")/, `$1${v}$2`),
  },
  "src-tauri/Cargo.toml": {
    get: (s) => /^\[package\][^[]*?^version\s*=\s*"([^"]*)"/m.exec(s)?.[1],
    set: (s, v) => s.replace(/(^\[package\][^[]*?^version\s*=\s*")[^"]*(")/m, `$1${v}$2`),
  },
  "src-tauri/Cargo.lock": {
    // \r?\n: Windows checkouts may have CRLF line endings.
    get: (s) => /^name = "pico"\r?\nversion = "([^"]*)"/m.exec(s)?.[1],
    set: (s, v) => s.replace(/(^name = "pico"\r?\nversion = ")[^"]*(")/m, `$1${v}$2`),
  },
};

const read = (f) => readFileSync(join(ROOT, f), "utf8");
const args = process.argv.slice(2);

if (args[0] === "--check") {
  const want = (args[1] ?? "").replace(/^v/, "");
  const bad = Object.entries(FILES).filter(([f, h]) => h.get(read(f)) !== want);
  for (const [f, h] of bad) console.error(`${f}: version ${h.get(read(f))}, expected ${want}`);
  if (bad.length) process.exit(1);
  console.log(`version ${want} matches`);
} else {
  const v = (args[0] ?? "").replace(/^v/, "");
  if (!SEMVER.test(v)) {
    console.error("usage: node scripts/version.mjs X.Y.Z  |  --check vX.Y.Z");
    process.exit(1);
  }
  for (const [f, h] of Object.entries(FILES)) {
    const s = read(f);
    const out = h.set(s, v);
    if (h.get(out) !== v) throw new Error(`could not set the version in ${f}`);
    writeFileSync(join(ROOT, f), out);
    console.log(`${f}: ${h.get(s)} -> ${v}`);
  }
}
