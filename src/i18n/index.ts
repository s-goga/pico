// Tiny i18n: reactive locale + typed t(). No dependency on purpose (see AGENTS.md).
import { ref } from "vue";
import en from "./en";
import ru from "./ru";

type Plural = { one: string; few?: string; many?: string; other: string };
type Shape<T> = { [K in keyof T]: T[K] extends string ? string : T[K] extends { other: string } ? Plural : Shape<T[K]> };
/** Shape every locale must match (derived from en.ts). */
export type Messages = Shape<typeof en>;

type Leaves<T, P extends string = ""> = {
  [K in keyof T & string]: T[K] extends string | { other: string } ? `${P}${K}` : Leaves<T[K], `${P}${K}.`>;
}[keyof T & string];
export type Key = Leaves<typeof en>;

export const LOCALES = { en: "English", ru: "Русский" } as const;
export type Locale = keyof typeof LOCALES;
const dict: Record<Locale, Messages> = { en, ru };

export const locale = ref<Locale>("en");

/** Settings value ("auto" | locale code) -> concrete locale. */
export function resolve(setting: string | undefined): Locale {
  const want = !setting || setting === "auto" ? navigator.language : setting;
  const code = want.toLowerCase().split(/[-_]/)[0];
  return code in dict ? (code as Locale) : "en";
}

export function setLocale(setting: string | undefined) {
  locale.value = resolve(setting);
  document.documentElement.lang = locale.value;
}

function lookup(m: Messages, key: string): string | Plural | undefined {
  return key.split(".").reduce<any>((o, k) => o?.[k], m);
}

export function t(key: Key, params: Record<string, string | number> = {}): string {
  let v = lookup(dict[locale.value], key) ?? lookup(en, key) ?? key;
  if (typeof v !== "string") {
    const form = new Intl.PluralRules(locale.value).select(Number(params.n ?? 0)) as keyof Plural;
    v = v[form] ?? v.other;
  }
  return v.replace(/\{(\w+)\}/g, (m, p) => (p in params ? String(params[p]) : m));
}
