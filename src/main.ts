import { createApp } from "vue";
import { createPinia } from "pinia";
import App from "./App.vue";
import "./style.css";

async function boot() {
  // Browser preview without Tauri: mock the backend (dev only, tree-shaken from builds).
  if (import.meta.env.DEV && !("__TAURI_INTERNALS__" in window && (window as any).__TAURI_INTERNALS__.invoke)) {
    await import("./dev/mock");
  }
  createApp(App).use(createPinia()).mount("#app");
}
boot();
