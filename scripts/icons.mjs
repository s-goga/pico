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
// Windows .ico: assembled here from exact renders of every size Windows asks
// for at common DPI scalings (tauri icon only writes 16/24/32/48/64/256, so
// Windows resized the rest and the desktop/taskbar icon looked soft).
// Tray: branding/tray.svg (single-colour glyph, any aspect ratio) becomes
//  - src-tauri/icons/tray.png: macOS menu bar template image (only alpha is used);
//  - src-tauri/icons/tray/<px>.png: Windows/Linux tray glyph at each tray size;
//    the app tints it white or black to suit the taskbar (lib.rs).

import { execSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const logo = join(ROOT, "branding", "logo.svg");
const png = join(ROOT, "branding", "icon.png");

const TRAY_PX = 36; // 18pt menu bar icon @2x
// Windows small-icon sizes: 16px x 100/125/150/200/250/300% (+ Linux 22/32).
const TRAY_SIZES = [16, 20, 22, 24, 32, 40, 48];
// Every size Windows picks from for desktop, Explorer, taskbar and title bar.
const ICO_SIZES = [16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96, 128, 256];

/** Packs PNG images into a .ico (PNG-compressed entries, Vista+). */
function writeIco(file, pngs) {
  const head = Buffer.alloc(6 + 16 * pngs.length);
  head.writeUInt16LE(1, 2); // type: icon
  head.writeUInt16LE(pngs.length, 4);
  let off = head.length;
  pngs.forEach(({ size, data }, i) => {
    const e = 6 + 16 * i;
    head[e] = size >= 256 ? 0 : size; // 0 means 256
    head[e + 1] = size >= 256 ? 0 : size;
    head.writeUInt16LE(1, e + 4); // planes
    head.writeUInt16LE(32, e + 6); // bits per pixel
    head.writeUInt32LE(data.length, e + 8);
    head.writeUInt32LE(off, e + 12);
    off += data.length;
  });
  writeFileSync(file, Buffer.concat([head, ...pngs.map((p) => p.data)]));
}

/** Renders `svg` at the given pixel sizes; returns [{size, data}]. */
function renderPngs(svgFile, sizes, dir) {
  const flags = sizes.map((n) => `--png ${n}`).join(" ");
  execSync(`pnpm tauri icon "${svgFile}" -o "${dir}" ${flags}`, { cwd: ROOT, stdio: "ignore" });
  return sizes.map((size) => ({ size, data: readFileSync(join(dir, `${size}x${size}.png`)) }));
}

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
  writeIco(join(ROOT, "src-tauri", "icons", "icon.ico"), renderPngs(src, ICO_SIZES, join(tmp, "ico")));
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

    // Windows/Linux tray: the glyph almost edge to edge (tray slots are tiny).
    const mono = join(tmp, "tray-mono.svg");
    writeFileSync(mono, `<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">${nested(traySvg, 16, 16, 992, 992, "meet")}</svg>`);
    const trayDir = join(ROOT, "src-tauri", "icons", "tray");
    rmSync(trayDir, { recursive: true, force: true });
    mkdirSync(trayDir);
    for (const { size, data } of renderPngs(mono, TRAY_SIZES, join(tmp, "tray-mono"))) writeFileSync(join(trayDir, `${size}.png`), data);
    console.log("tray icons regenerated from branding/tray.svg (macOS menu bar + Windows/Linux)");
  }
} finally {
  rmSync(tmp, { recursive: true, force: true });
}
