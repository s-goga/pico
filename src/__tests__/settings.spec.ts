import { describe, it, expect, beforeEach } from "vitest";
import { mount, flushPromises } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import { mockIPC, clearMocks } from "@tauri-apps/api/mocks";
import SettingsView from "../views/SettingsView.vue";
import { useApp } from "../stores/app";

const state = {
  subscriptions: [],
  selectedServer: null,
  savedProxy: null,
  settings: {
    mixedPort: 10808, allowLan: false, mode: "system", userAgent: "pico/0.1.0",
    sendHwid: false, hwid: "687dada9-0000", bypassLan: true, directDomains: [],
    dnsServers: ["https://1.1.1.1/dns-query", "8.8.8.8"], logLevel: "warning", language: "en", checkUpdates: true,
  },
};

describe("SettingsView", () => {
  beforeEach(() => {
    clearMocks();
    mockIPC((cmd) => {
      if (cmd === "get_state") return structuredClone(state);
      if (cmd === "core_version") return "Xray 26.11.9";
      if (cmd === "core_status") return { state: "stopped" };
    });
    setActivePinia(createPinia());
  });

  it("renders", async () => {
    const app = useApp();
    await app.reload();
    const errors: unknown[] = [];
    const w = mount(SettingsView, {
      global: { config: { errorHandler: (e) => { errors.push(e); }, warnHandler: (m) => errors.push(m) } },
    });
    await flushPromises();
    console.log(errors);
    expect(errors).toEqual([]);
    expect(w.text()).toContain("Default User-Agent");
    expect(w.findAll("select option").map((o) => o.text())).toEqual(expect.arrayContaining(["System", "English", "Русский"]));
  });
});
