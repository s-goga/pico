import { describe, it, expect, afterEach } from "vitest";
import { locale, resolve, setLocale, t } from "../i18n";

describe("i18n", () => {
  afterEach(() => setLocale("en"));

  it("substitutes params", () => {
    expect(t("servers.noMatch", { q: "pl" })).toBe("No servers match “pl”");
    expect(t("subs.every", { n: 12 })).toBe("Every 12 h");
  });

  it("uses Russian plural forms", () => {
    setLocale("ru");
    expect([1, 2, 5, 11, 21, 22, 25].map((n) => t("servers.count", { n }))).toEqual([
      "1 сервер", "2 сервера", "5 серверов", "11 серверов", "21 сервер", "22 сервера", "25 серверов",
    ]);
    expect(t("subs.daysLeft", { n: 3 })).toBe("осталось 3 дня");
    expect(document.documentElement.lang).toBe("ru");
  });

  it("uses English plurals", () => {
    expect(t("logs.lines", { n: 1 })).toBe("1 line");
    expect(t("logs.lines", { n: 0 })).toBe("0 lines");
  });

  it("resolves the setting", () => {
    expect(resolve("ru")).toBe("ru");
    expect(resolve("de")).toBe("en");
    expect(resolve("auto")).toBe(resolve(navigator.language));
    setLocale("ru");
    expect(locale.value).toBe("ru");
  });
});
