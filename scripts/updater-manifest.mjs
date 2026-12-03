#!/usr/bin/env node
// Writes the updater manifest (latest.json) for a GitHub release from the
// signed bundles CI built. The app fetches it from
// https://github.com/<repo>/releases/latest/download/latest.json
//
// Usage: node scripts/updater-manifest.mjs <dir> <tag> [--repo owner/name] [--out file]
//   <dir>   searched recursively for updater bundles + their .sig files
//   --repo  default: "github" in branding/about.json
//   notes:  $RELEASE_NOTES (optional)
import { readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { basename, dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");

/** GitHub stores uploaded asset names with spaces etc. replaced by dots. */
export const assetName = (file) => file.replace(/[^\w.+-]/g, ".");

const ARCH = [
  [/(aarch64|arm64)/i, "aarch64"],
  [/(x86_64|x64|amd64)/i, "x86_64"],
];
const archOf = (name) => ARCH.find(([re]) => re.test(name))?.[1];

/**
 * Updater platform keys for one bundle, or [] if it is not an updater bundle.
 * Keys `{os}-{arch}-{installer}` are tried first by the plugin, then `{os}-{arch}`.
 * `dir`: the bundle's path below the artifacts root, e.g.
 * `aarch64-apple-darwin/release/bundle/macos`. The macOS archive is always
 * named `<App>.app.tar.gz`, so its arch comes from the target triple there.
 */
export function platformsOf(name, dir = "") {
  if (name.endsWith(".app.tar.gz")) {
    const triple = dir.split(/[\\/]/).find((p) => p.endsWith("-apple-darwin")) ?? "";
    const a = archOf(name.replace(/\.app\.tar\.gz$/, "")) ?? (triple.startsWith("universal") ? undefined : archOf(triple));
    if (!a && !triple.startsWith("universal")) throw new Error(`${join(dir, name)}: unknown macOS arch (no target triple in its path)`);
    // Universal builds serve both.
    const archs = a ? [a] : ["aarch64", "x86_64"];
    return archs.flatMap((x) => [`darwin-${x}`, `darwin-${x}-app`]);
  }
  if (name.endsWith("-setup.exe")) {
    const a = archOf(name) ?? "x86_64";
    return [`windows-${a}`, `windows-${a}-nsis`];
  }
  if (name.endsWith(".msi")) return [`windows-${archOf(name) ?? "x86_64"}-msi`];
  if (name.endsWith(".AppImage")) {
    const a = archOf(name) ?? "x86_64";
    return [`linux-${a}`, `linux-${a}-appimage`];
  }
  return [];
}

/**
 * @param {{name: string, dir?: string, signature: string}[]} bundles signed updater bundles
 * @returns the latest.json object
 */
export function buildManifest(bundles, { tag, repo, notes = "", date = new Date() }) {
  const platforms = {};
  for (const b of bundles) {
    const url = `https://github.com/${repo}/releases/download/${encodeURIComponent(tag)}/${encodeURIComponent(assetName(b.name))}`;
    for (const key of platformsOf(b.name, b.dir)) {
      if (platforms[key]) throw new Error(`two bundles for ${key}: ${platforms[key].url} and ${url}`);
      platforms[key] = { signature: b.signature.trim(), url };
    }
  }
  if (!Object.keys(platforms).length) throw new Error("no signed updater bundles found");
  return { version: tag.replace(/^v/, ""), notes, pub_date: date.toISOString(), platforms };
}

function walk(dir) {
  return readdirSync(dir).flatMap((n) => {
    const p = join(dir, n);
    return statSync(p).isDirectory() ? walk(p) : [p];
  });
}

/** Bundles in `dir` that have a matching `.sig` next to them. */
export function findBundles(dir) {
  const files = walk(dir);
  const sigs = new Set(files.filter((f) => f.endsWith(".sig")));
  return files
    .filter((f) => sigs.has(`${f}.sig`) && platformsOf(basename(f), relative(dir, dirname(f))).length)
    .map((f) => ({ name: basename(f), dir: relative(dir, dirname(f)), signature: readFileSync(`${f}.sig`, "utf8") }));
}

function main(argv) {
  const opt = (k) => {
    const i = argv.indexOf(k);
    return i >= 0 ? argv.splice(i, 2)[1] : undefined;
  };
  const repoArg = opt("--repo");
  const out = opt("--out") ?? "latest.json";
  const [dir, tag] = argv;
  if (!dir || !tag) {
    console.error("usage: node scripts/updater-manifest.mjs <dir> <tag> [--repo owner/name] [--out file]");
    process.exit(1);
  }
  const about = JSON.parse(readFileSync(join(ROOT, "branding", "about.json"), "utf8"));
  const repo = repoArg ?? about.github.replace(/^https?:\/\/github\.com\//, "").replace(/\/+$/, "");
  if (!/^[\w.-]+\/[\w.-]+$/.test(repo)) throw new Error(`bad repo "${repo}" (set github in branding/about.json or pass --repo)`);
  const m = buildManifest(findBundles(dir), { tag, repo, notes: process.env.RELEASE_NOTES ?? "" });
  writeFileSync(out, JSON.stringify(m, null, 2) + "\n");
  console.log(`${out}: ${m.version} for ${Object.keys(m.platforms).join(", ")}`);
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) main(process.argv.slice(2));
