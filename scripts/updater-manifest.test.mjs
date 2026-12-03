import { describe, it, expect } from "vitest";
import { mkdtempSync, mkdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { assetName, buildManifest, findBundles, platformsOf } from "./updater-manifest.mjs";

describe("updater manifest", () => {
  it("maps bundle names to updater platform keys", () => {
    // macOS: arch from the target triple in the path (the file name has none).
    expect(platformsOf("Piko.app.tar.gz", "universal-apple-darwin/release/bundle/macos")).toEqual(["darwin-aarch64", "darwin-aarch64-app", "darwin-x86_64", "darwin-x86_64-app"]);
    expect(platformsOf("Piko.app.tar.gz", "aarch64-apple-darwin/release/bundle/macos")).toEqual(["darwin-aarch64", "darwin-aarch64-app"]);
    expect(platformsOf("Piko.app.tar.gz", "x86_64-apple-darwin/release/bundle/macos")).toEqual(["darwin-x86_64", "darwin-x86_64-app"]);
    expect(() => platformsOf("Piko.app.tar.gz", "macos")).toThrow(/unknown macOS arch/);
    expect(platformsOf("Piko_aarch64.app.tar.gz")).toEqual(["darwin-aarch64", "darwin-aarch64-app"]);
    expect(platformsOf("Piko_0.2.0_x64-setup.exe")).toEqual(["windows-x86_64", "windows-x86_64-nsis"]);
    expect(platformsOf("Piko_0.2.0_arm64-setup.exe")).toEqual(["windows-aarch64", "windows-aarch64-nsis"]);
    expect(platformsOf("Piko_0.2.0_x64_en-US.msi")).toEqual(["windows-x86_64-msi"]);
    expect(platformsOf("Piko_0.2.0_amd64.AppImage")).toEqual(["linux-x86_64", "linux-x86_64-appimage"]);
    expect(platformsOf("Piko_0.2.0_aarch64.AppImage")).toEqual(["linux-aarch64", "linux-aarch64-appimage"]);
    // Not self-updatable / not updater bundles.
    expect(platformsOf("Piko_0.2.0_amd64.deb")).toEqual([]);
    expect(platformsOf("Piko_0.2.0_universal.dmg")).toEqual([]);
  });

  it("builds URLs with GitHub's asset names", () => {
    expect(assetName("My App_1.0_x64-setup.exe")).toBe("My.App_1.0_x64-setup.exe");
    const m = buildManifest(
      [
        { name: "My App.app.tar.gz", dir: "universal-apple-darwin/release/bundle/macos", signature: "SIGMAC\n" },
        { name: "My App_1.0.0_x64-setup.exe", signature: "SIGWIN" },
      ],
      { tag: "v1.0.0", repo: "o/r", notes: "n", date: new Date("2026-01-02T03:04:05Z") },
    );
    expect(m.version).toBe("1.0.0");
    expect(m.notes).toBe("n");
    expect(m.pub_date).toBe("2026-01-02T03:04:05.000Z");
    expect(m.platforms["darwin-aarch64"]).toEqual({
      signature: "SIGMAC",
      url: "https://github.com/o/r/releases/download/v1.0.0/My.App.app.tar.gz",
    });
    expect(m.platforms["windows-x86_64-nsis"].url).toBe("https://github.com/o/r/releases/download/v1.0.0/My.App_1.0.0_x64-setup.exe");
  });

  it("rejects ambiguous or empty input", () => {
    const opts = { tag: "v1.0.0", repo: "o/r" };
    expect(() => buildManifest([], opts)).toThrow(/no signed/);
    expect(() =>
      buildManifest([{ name: "A_aarch64.app.tar.gz", signature: "1" }, { name: "B_aarch64.app.tar.gz", signature: "2" }], opts),
    ).toThrow(/two bundles/);
  });

  it("finds only signed bundles, recursively", () => {
    const d = mkdtempSync(join(tmpdir(), "manifest-"));
    mkdirSync(join(d, "a", "nsis"), { recursive: true });
    writeFileSync(join(d, "a", "nsis", "P_1_x64-setup.exe"), "x");
    writeFileSync(join(d, "a", "nsis", "P_1_x64-setup.exe.sig"), "SIG");
    writeFileSync(join(d, "P_1_amd64.AppImage"), "x"); // no .sig: skipped
    writeFileSync(join(d, "P_1_amd64.deb"), "x");
    writeFileSync(join(d, "P_1_amd64.deb.sig"), "x"); // not an updater bundle
    mkdirSync(join(d, "aarch64-apple-darwin", "release", "bundle", "macos"), { recursive: true });
    writeFileSync(join(d, "aarch64-apple-darwin", "release", "bundle", "macos", "P.app.tar.gz"), "x");
    writeFileSync(join(d, "aarch64-apple-darwin", "release", "bundle", "macos", "P.app.tar.gz.sig"), "MSIG");
    const found = findBundles(d);
    expect(found).toContainEqual({ name: "P_1_x64-setup.exe", dir: join("a", "nsis"), signature: "SIG" });
    expect(found).toContainEqual({ name: "P.app.tar.gz", dir: join("aarch64-apple-darwin", "release", "bundle", "macos"), signature: "MSIG" });
    expect(found).toHaveLength(2);
    expect(Object.keys(buildManifest(found, { tag: "v1", repo: "o/r" }).platforms)).toContain("darwin-aarch64");
    expect(Object.keys(buildManifest(found, { tag: "v1", repo: "o/r" }).platforms)).not.toContain("darwin-x86_64");
  });
});
