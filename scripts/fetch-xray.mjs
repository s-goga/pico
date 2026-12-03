#!/usr/bin/env node
// Downloads a pinned xray-core release, verifies its SHA2-256 against the
// release .dgst file, and installs it as a Tauri sidecar:
//   src-tauri/binaries/xray-<target-triple>[.exe]  +  src-tauri/resources/geo*.dat
//
// Usage: node scripts/fetch-xray.mjs [target-triple | universal-apple-darwin] [--if-missing]
// Cross-platform: needs only Node >= 18 (and `lipo` for the macOS universal binary).

import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { inflateRawSync } from "node:zlib";

const XRAY_VERSION = process.env.XRAY_VERSION ?? "v26.11.9";
const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const BIN_DIR = join(ROOT, "src-tauri", "binaries");
const RES_DIR = join(ROOT, "src-tauri", "resources");

const ASSETS = {
  "aarch64-apple-darwin": "Xray-macos-arm64-v8a.zip",
  "x86_64-apple-darwin": "Xray-macos-64.zip",
  "x86_64-unknown-linux-gnu": "Xray-linux-64.zip",
  "aarch64-unknown-linux-gnu": "Xray-linux-arm64-v8a.zip",
  "x86_64-pc-windows-msvc": "Xray-windows-64.zip",
  "aarch64-pc-windows-msvc": "Xray-windows-arm64-v8a.zip",
};

function hostTriple() {
  const out = execFileSync("rustc", ["-vV"], { encoding: "utf8" });
  return /^host: (.+)$/m.exec(out)[1].trim();
}

async function download(url) {
  for (let attempt = 1; ; attempt++) {
    try {
      const r = await fetch(url, { redirect: "follow" });
      if (!r.ok) throw new Error(`HTTP ${r.status}`);
      return Buffer.from(await r.arrayBuffer());
    } catch (e) {
      if (attempt >= 3) throw new Error(`${url}: ${e.message}`);
      await new Promise((ok) => setTimeout(ok, 1000 * attempt));
    }
  }
}

/** Minimal ZIP reader (stored + deflate), via the central directory. */
function unzip(buf) {
  const files = new Map();
  let eocd = buf.length - 22;
  while (eocd >= 0 && buf.readUInt32LE(eocd) !== 0x06054b50) eocd--;
  if (eocd < 0) throw new Error("not a zip file");
  const count = buf.readUInt16LE(eocd + 10);
  let p = buf.readUInt32LE(eocd + 16);
  for (let i = 0; i < count; i++) {
    if (buf.readUInt32LE(p) !== 0x02014b50) throw new Error("bad zip central directory");
    const method = buf.readUInt16LE(p + 10);
    const size = buf.readUInt32LE(p + 20);
    const nameLen = buf.readUInt16LE(p + 28);
    const extraLen = buf.readUInt16LE(p + 30);
    const commentLen = buf.readUInt16LE(p + 32);
    const local = buf.readUInt32LE(p + 42);
    const name = buf.toString("utf8", p + 46, p + 46 + nameLen);
    const dataStart = local + 30 + buf.readUInt16LE(local + 26) + buf.readUInt16LE(local + 28);
    const raw = buf.subarray(dataStart, dataStart + size);
    if (method === 0) files.set(name, raw);
    else if (method === 8) files.set(name, inflateRawSync(raw));
    p += 46 + nameLen + extraLen + commentLen;
  }
  return files;
}

async function fetchTriple(triple) {
  const asset = ASSETS[triple];
  if (!asset) throw new Error(`unsupported target: ${triple}`);
  const base = `https://github.com/XTLS/Xray-core/releases/download/${XRAY_VERSION}`;
  console.log(`-> xray ${XRAY_VERSION} ${asset} for ${triple}`);
  const [zip, dgst] = await Promise.all([download(`${base}/${asset}`), download(`${base}/${asset}.dgst`)]);

  const expected = /SHA2-256=\s*([0-9a-f]{64})/i.exec(dgst.toString("utf8"))?.[1]?.toLowerCase();
  const actual = createHash("sha256").update(zip).digest("hex");
  if (!expected || expected !== actual) throw new Error(`checksum mismatch for ${asset}: ${expected} != ${actual}`);

  const files = unzip(zip);
  const exe = triple.includes("windows") ? "xray.exe" : "xray";
  const bin = files.get(exe);
  if (!bin) throw new Error(`${exe} not found in ${asset}`);
  mkdirSync(BIN_DIR, { recursive: true });
  mkdirSync(RES_DIR, { recursive: true });
  const out = join(BIN_DIR, `xray-${triple}${triple.includes("windows") ? ".exe" : ""}`);
  writeFileSync(out, bin);
  chmodSync(out, 0o755);
  for (const dat of ["geoip.dat", "geosite.dat"]) writeFileSync(join(RES_DIR, dat), files.get(dat));
  console.log(`ok: ${out}`);
  return out;
}

const args = process.argv.slice(2);
const ifMissing = args.includes("--if-missing");
const target = args.find((a) => !a.startsWith("--")) || hostTriple();
const sidecar = join(BIN_DIR, `xray-${target}${target.includes("windows") ? ".exe" : ""}`);
if (ifMissing && existsSync(sidecar) && existsSync(join(RES_DIR, "geosite.dat"))) process.exit(0);
try {
  if (target === "universal-apple-darwin") {
    const arm = await fetchTriple("aarch64-apple-darwin");
    const x64 = await fetchTriple("x86_64-apple-darwin");
    const out = join(BIN_DIR, "xray-universal-apple-darwin");
    execFileSync("lipo", ["-create", "-output", out, arm, x64]);
    console.log(`ok: ${out}`);
  } else {
    await fetchTriple(target);
  }
} catch (e) {
  console.error(`error: ${e.message}`);
  process.exit(1);
}
