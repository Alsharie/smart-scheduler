import { open } from "@tauri-apps/plugin-dialog";
import { File, Folder } from "lucide-react";
import { Input } from "./ui";
import { tr } from "../lib/i18n";

/** Text input for a path with a native Browse button. */
export function PathInput({
  value,
  onChange,
  kind = "file",
  placeholder,
  filters,
  id,
  invalid,
}: {
  value: string;
  onChange: (v: string) => void;
  kind?: "file" | "folder";
  placeholder?: string;
  filters?: { name: string; extensions: string[] }[];
  id?: string;
  invalid?: boolean;
}) {
  const browse = async () => {
    const picked = await open({ directory: kind === "folder", multiple: false, filters, defaultPath: value || undefined });
    if (typeof picked === "string") onChange(picked);
  };
  return (
    <div className="flex gap-1.5">
      <Input id={id} mono value={value} onChange={(e) => onChange(e.target.value)} placeholder={placeholder} aria-invalid={invalid} />
      <button
        type="button"
        onClick={browse}
        className="inline-flex shrink-0 items-center gap-1.5 rounded-md border border-line bg-panel px-3 text-[12.5px] font-medium text-ink-2 hover:border-line-strong hover:text-ink"
      >
        {kind === "folder" ? <Folder className="size-4" /> : <File className="size-4" />}
        {tr("Browse")}
      </button>
    </div>
  );
}

export const VARIABLES_HINT =
  tr("You can use {{date}}, {{time}}, {{task}}, {{file}}, {{fileName}}, {{process}}, {{drive}}, {{item}} inside a For each, results of earlier steps like {{step1.output}}, and %ENV% variables.");
