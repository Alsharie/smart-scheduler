import { afterEach, expect, test } from "vitest";
import { ar } from "../lib/ar";
import { loadLanguage, tr } from "../lib/i18n";

const files = import.meta.glob<string>(["../**/*.{ts,tsx}", "!../test/**", "!../dev/**", "!../lib/ar.ts"], { query: "?raw", import: "default", eager: true });
const used = new Set(Object.values(files).flatMap((text) => [...text.matchAll(/\btr\(\s*("(?:[^"\\]|\\.)*")/g)].map((m) => JSON.parse(m[1]) as string)));

afterEach(() => loadLanguage("en"));

test("every text has an Arabic version, and none is left over", () => {
  expect(used.size).toBeGreaterThan(1000);
  expect([...used].filter((k) => !ar[k])).toEqual([]);
  expect(Object.keys(ar).filter((k) => !used.has(k))).toEqual([]);
});

test("Arabic texts only use values their English original has", () => {
  const marks = (s: string): string[] => s.match(/\{\d\}|\{\{[^}]*\}\}/g) ?? [];
  for (const [en, text] of Object.entries(ar)) {
    const forms = text.split("|");
    expect([1, 2, 3, 4], en).toContain(forms.length);
    if (forms.length > 1) expect(forms.length, en).toBe(4);
    for (const m of forms.flatMap(marks)) expect(marks(en), en).toContain(m);
    // {{variables}} are part of what the app understands, so none may be lost.
    for (const m of marks(en).filter((x) => x.startsWith("{{"))) expect(text, en).toContain(m);
  }
});

test("Arabic counts have their own forms and names keep their direction", async () => {
  await loadLanguage("ar");
  expect(document.documentElement.dir).toBe("rtl");
  const steps = (n: number) => tr("Then run {0} step(s)", n);
  expect([1, 2, 3, 11].map(steps)).toEqual(["ثم تنفيذ خطوة واحدة", "ثم تنفيذ خطوتين", "ثم تنفيذ 3 خطوات", "ثم تنفيذ 11 خطوة"]);
  expect(tr("Saved “{0}”", "Backup")).toBe("حُفظت «\u2068Backup\u2069»");
});
