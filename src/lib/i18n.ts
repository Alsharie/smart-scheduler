import type { Language } from "./types";

/**
 * Interface languages. Texts are written in English where they're used, inside `tr()`; that
 * text is also the key in the dictionary of the other languages. The language is chosen
 * before the rest of the app loads (main.tsx), so constants can use `tr` too, and changing
 * it reloads the window.
 */
export const LANGUAGES: [Language, string][] = [
  ["en", "English"],
  ["ar", "العربية"],
];

let dictionary: Record<string, string> | null = null;
export let language: Language = "en";
/** For dates and numbers: undefined follows the computer. Digits match those typed into fields. */
export let locale: string | undefined;
export const isRtl = () => language === "ar";

export async function loadLanguage(next: Language) {
  dictionary = next === "ar" ? (await import("./ar")).ar : null;
  language = dictionary ? "ar" : "en";
  locale = language === "ar" ? "ar-u-nu-latn" : undefined;
  document.documentElement.lang = language;
  document.documentElement.dir = isRtl() ? "rtl" : "ltr";
}

/** Names of the action groups, which the code uses in English as ids. */
export const groupLabel = (group: string): string =>
  ({
    "Apps & web": tr("Apps & web"),
    "Control other apps": tr("Control other apps"),
    "Run code": tr("Run code"),
    Files: tr("Files"),
    Feedback: tr("Feedback"),
    Logic: tr("Logic"),
    "Flow & system": tr("Flow & system"),
    "Power & session": tr("Power & session"),
    "Sound & media": tr("Sound & media"),
    Display: tr("Display"),
    Maintenance: tr("Maintenance"),
    Network: tr("Network"),
    Productivity: tr("Productivity"),
    Tasks: tr("Tasks"),
    "Prebuilt actions": tr("Prebuilt actions"),
  })[group] ?? group;

const plural = new Intl.PluralRules("ar");
/** Arabic counts one, two and 3–10 differently from the rest: "one|two|few|others". */
function countForm(text: string, values: unknown[]): string {
  const forms = text.split("|");
  const n = values.find((v) => typeof v === "number");
  if (forms.length === 1) return text;
  const i = { one: 0, two: 1, few: 2, zero: 3, many: 3, other: 3 }[plural.select(n ?? 0)];
  return forms[i];
}

/** The text in the chosen language, with `{0}`, `{1}`… replaced by the values. */
export function tr(english: string, ...values: (string | number | null | undefined)[]): string {
  const translated = dictionary?.[english];
  const text = translated ? countForm(translated, values) : english;
  if (!values.length) return text;
  return text.replace(/\{(\d)\}/g, (_, i) => {
    const value = String(values[Number(i)] ?? "");
    // Names and paths in Latin letters keep their own direction inside an Arabic sentence.
    return dictionary && /[A-Za-z]/.test(value) ? `\u2068${value}\u2069` : value;
  });
}
