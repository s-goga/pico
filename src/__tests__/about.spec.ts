import { describe, it, expect, beforeEach } from "vitest";
import { mount, flushPromises } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import { mockIPC, clearMocks } from "@tauri-apps/api/mocks";
import { useApp } from "../stores/app";
import AboutDialog from "../components/AboutDialog.vue";
import { setLocale } from "../i18n";

describe("AboutDialog", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
    clearMocks();
    setLocale("en");
    mockIPC((cmd) => {
      if (cmd === "about_info")
        return { version: "1.2.0-beta.1", build: null, core: "Xray-core 26.11.9", platform: "Linux · x64", dataDir: "~/x" };
    });
  });

  it("shows info, channel and licenses", async () => {
    const w = mount(AboutDialog, { props: { appName: "Piko" } });
    await flushPromises();
    expect(w.text()).toContain("Version 1.2.0-beta.1");
    expect(w.text()).toContain("Beta");
    expect(w.text()).toContain("Xray-core 26.11.9");
    expect(w.text()).toContain("Linux · x64");
    const licenses = w.findAll(".foot a").find((a) => a.text() === "Licenses")!;
    await licenses.trigger("click");
    expect(w.text()).toContain("MPL-2.0");
    expect(w.findAll(".foot a").some((a) => a.text() === "Back")).toBe(true);
  });

  it("closes on Escape", async () => {
    const w = mount(AboutDialog, { props: { appName: "Piko" }, attachTo: document.body });
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    expect(w.emitted("close")).toHaveLength(1);
    w.unmount();
  });

  it("checks, then installs the update with progress", async () => {
    let resolveInstall: (v: null) => void = () => {};
    const calls: string[] = [];
    mockIPC((cmd) => {
      calls.push(cmd);
      if (cmd === "about_info") return { version: "0.1.0", build: null, core: "", platform: "", dataDir: "" };
      if (cmd === "update_check") return { version: "0.2.0", notes: null, date: null, canInstall: true, url: "u" };
      if (cmd === "update_install") return new Promise((r) => (resolveInstall = r));
    });
    const w = mount(AboutDialog, { props: { appName: "Piko" } });
    await flushPromises();
    const btn = () => w.find(".actions .btn.primary");
    expect(btn().text()).toBe("Check for updates");
    await btn().trigger("click");
    await flushPromises();
    expect(btn().text()).toBe("Update to 0.2.0");

    await btn().trigger("click");
    await flushPromises();
    expect(calls).toContain("update_install");
    const app = useApp();
    expect(btn().attributes("disabled")).toBeDefined();
    app.updateProgress = 0.42; // as from an "update-progress" event
    await flushPromises();
    expect(btn().text()).toBe("Downloading… 42%");

    // The backend resolves only when the install failed; the app stays usable.
    resolveInstall(null);
    await flushPromises();
    expect(app.updatePhase).toBe("idle");
    expect(btn().text()).toBe("Update to 0.2.0");
  });

  it("says up to date, and shows check errors", async () => {
    let answer: unknown = null;
    mockIPC((cmd) => {
      if (cmd === "update_check") return answer instanceof Error ? Promise.reject(answer.message) : answer;
    });
    const w = mount(AboutDialog, { props: { appName: "Piko" } });
    await flushPromises();
    await w.find(".actions .btn.primary").trigger("click");
    await flushPromises();
    expect(w.find(".actions .btn.primary").text()).toBe("You’re up to date");
    answer = new Error("offline");
    await w.find(".actions .btn.primary").trigger("click");
    await flushPromises();
    expect(w.find(".error").text()).toBe("offline");
  });

  it("offers the release page where the app can't update itself", async () => {
    const calls: [string, unknown][] = [];
    mockIPC((cmd, args) => {
      calls.push([cmd, args]);
      if (cmd === "update_check") return { version: "0.2.0", notes: null, date: null, canInstall: false, url: "https://r/v0.2.0" };
    });
    const w = mount(AboutDialog, { props: { appName: "Piko" } });
    await flushPromises();
    await w.find(".actions .btn.primary").trigger("click");
    await flushPromises();
    expect(w.find(".actions .btn.primary").text()).toBe("Download 0.2.0");
    await w.find(".actions .btn.primary").trigger("click");
    await flushPromises();
    expect(calls).toContainEqual(["open_url", { url: "https://r/v0.2.0" }]);
    expect(calls.map((c) => c[0])).not.toContain("update_install");
  });
});
