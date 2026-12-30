import { X } from "lucide-react";
import { useId, useState } from "react";
import { tr } from "../lib/i18n";

const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

/** Every tag in use, once each, sorted. */
export function uniqueTags(tags: string[]): string[] {
  return tags.filter((t, i) => tags.findIndex((x) => same(x, t)) === i).sort((a, b) => a.localeCompare(b));
}

/** Type a tag and press Enter or comma. */
export function TagsInput({ value, onChange, suggestions }: { value: string[]; onChange: (tags: string[]) => void; suggestions: string[] }) {
  const [text, setText] = useState("");
  const listId = useId();
  const add = (raw: string) => {
    const tag = raw.trim().slice(0, 40);
    if (tag && !value.some((t) => same(t, tag))) onChange([...value, tag]);
    setText("");
  };
  return (
    <div className="field-input flex flex-wrap items-center gap-1.5 !py-1.5">
      {value.map((t) => (
        <span key={t} className="inline-flex items-center gap-1 rounded bg-sunken py-0.5 ps-2 pe-1 text-[12.5px]">
          {t}
          <button type="button" aria-label={tr("Remove {0}", t)} className="rounded text-ink-3 hover:text-ink" onClick={() => onChange(value.filter((x) => x !== t))}>
            <X className="size-3.5" />
          </button>
        </span>
      ))}
      <input
        list={listId}
        aria-label={tr("Add a tag")}
        className="min-w-28 flex-1 bg-transparent py-0.5 outline-none"
        placeholder={value.length ? "" : tr("Work")}
        value={text}
        onChange={(e) => (e.target.value.endsWith(",") ? add(e.target.value.slice(0, -1)) : setText(e.target.value))}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            add(text);
          } else if (e.key === "Backspace" && !text) onChange(value.slice(0, -1));
        }}
        onBlur={() => add(text)}
      />
      <datalist id={listId}>
        {uniqueTags(suggestions).map((t) => (
          <option key={t} value={t} />
        ))}
      </datalist>
    </div>
  );
}
