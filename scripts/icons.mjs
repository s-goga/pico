#!/usr/bin/env node
// Regenerate all app icons (src-tauri/icons) from the logo.
//   node scripts/icons.mjs
// Source: branding/logo.svg, a full-bleed square artwork (also shown in the UI).
// Two shapes, because the platforms disagree about margins:
//  - macOS (icon.icns): the macOS icon grid, an 824px rounded square on a
//    transparent 1024px canvas; the Dock expects that padding.
//  - Windows / Linux (icon.ico, PNGs; also the Windows/Linux tray icon): a
//    nearly full-bleed rounded tile. With the macOS padding these looked ~20%
//    smaller than other apps in the taskbar, tray and Explorer.
// Falls back to branding/icon.png (used as-is for everything).
// Menu bar: branding/tray.svg (single-colour glyph, any aspect ratio) becomes
// src-tauri/icons/tray.png, a macOS template image (only its alpha is used).

import { execSync } from "node:child_process";
import { copyFileSync, existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const logo = join(ROOT, "branding", "logo.svg");
const png = join(ROOT, "branding", "icon.png");

const TRAY_PX = 36; // 18pt menu bar icon @2x

/** Re-roots an SVG file as a nested <svg> box (keeps its own viewBox and ids). */
function nested(file, x, y, w, h, fit) {
  return readFileSync(file, "utf8")
    .replace(/<\?xml[^>]*\?>|<!DOCTYPE[^>]*>/g, "")
    .replace(/<svg\b[^>]*>/, (tag) => {
      const viewBox = /viewBox="([^"]+)"/.exec(tag)?.[1] ?? "0 0 1024 1024";
      // Keep the root's style: it carries fill-rule:evenodd, which cuts out holes (eyes, mouth).
      const style = /\sstyle="([^"]*)"/.exec(tag)?.[1] ?? "";
      return `<svg x="${x}" y="${y}" width="${w}" height="${h}" viewBox="${viewBox}" preserveAspectRatio="xMidYMid ${fit}" style="${style}">`;
    });
}

/** The logo clipped to a rounded square at (pad, pad), on a 1024px canvas. */
function tile(pad, radius) {
  const size = 1024 - 2 * pad;
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="1024" height="1024" viewBox="0 0 1024 1024">` +
    `<defs><clipPath id="pk-tile"><rect x="${pad}" y="${pad}" width="${size}" height="${size}" rx="${radius}" ry="${radius}"/></clipPath></defs>` +
    `<g clip-path="url(#pk-tile)">${nested(logo, pad, pad, size, size, "slice")}</g></svg>`
  );
}

let src; // Windows / Linux (and everything, for the PNG fallback)
let macSrc; // macOS .icns, if it differs
const tmp = mkdtempSync(join(tmpdir(), "icons-"));
if (existsSync(logo)) {
  src = join(tmp, "icon.svg");
  writeFileSync(src, tile(16, 200));
  macSrc = join(tmp, "icon-mac.svg");
  writeFileSync(macSrc, tile(100, 185));
} else if (existsSync(png)) {
  src = png;
} else {
  console.error("no branding/logo.svg or branding/icon.png");
  process.exit(1);
}

try {
  execSync(`pnpm tauri icon "${src}" -o src-tauri/icons`, { cwd: ROOT, stdio: "ignore" });
  // Desktop only: drop the mobile icon sets the generator also writes.
  for (const d of ["ios", "android"]) rmSync(join(ROOT, "src-tauri", "icons", d), { recursive: true, force: true });
  if (macSrc) {
    const mac = join(tmp, "mac");
    execSync(`pnpm tauri icon "${macSrc}" -o "${mac}"`, { cwd: ROOT, stdio: "ignore" });
    copyFileSync(join(mac, "icon.icns"), join(ROOT, "src-tauri", "icons", "icon.icns"));
  }
  console.log(`icons regenerated from ${existsSync(logo) ? "branding/logo.svg" : "branding/icon.png"}`);

  const traySvg = join(ROOT, "branding", "tray.svg");
  if (existsSync(traySvg)) {
    // Square canvas, glyph centred with a little air (menu bar icons are ~16/18pt).
    const square = `<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">${nested(traySvg, 32, 32, 960, 960, "meet")}</svg>`;
    const out = join(tmp, "tray");
    writeFileSync(out + ".svg", square);
    execSync(`pnpm tauri icon "${out}.svg" -o "${out}" --png ${TRAY_PX}`, { cwd: ROOT, stdio: "ignore" });
    const png = readdirSync(out).find((f) => f.endsWith(".png"));
    copyFileSync(join(out, png), join(ROOT, "src-tauri", "icons", "tray.png"));
    console.log("menu bar icon regenerated from branding/tray.svg");
  }
} finally {
  rmSync(tmp, { recursive: true, force: true });
}
