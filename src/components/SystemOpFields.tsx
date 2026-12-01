import { AlertTriangle } from "lucide-react";
import { SYSTEM_GROUPS, SYSTEM_OPS } from "../lib/systemActions";
import type { SystemOp, SystemOpKind } from "../lib/types";
import { PathInput, VARIABLES_HINT } from "./PathInput";
import { Checkbox, Field, Input, NumberInput, Segmented, Select, TextArea } from "./ui";

function Note({ children, tone = "info" }: { children: React.ReactNode; tone?: "info" | "warn" }) {
  return tone === "warn" ? (
    <div className="flex gap-2 rounded-md border border-signal/40 bg-signal-soft px-3 py-2 text-[12.5px] text-ink">
      <AlertTriangle className="mt-0.5 size-4 shrink-0 text-signal-text" />
      <div>{children}</div>
    </div>
  ) : (
    <p className="text-[12.5px] text-ink-2">{children}</p>
  );
}

/** Settings for one prebuilt action. `showKind` adds a picker to switch action. */
export function SystemOpFields({ op, onChange, showKind = true }: { op: SystemOp; onChange: (op: SystemOp) => void; showKind?: boolean }) {
  const set = (patch: Partial<SystemOp>) => onChange({ ...op, ...patch } as SystemOp);
  const meta = SYSTEM_OPS[op.kind];

  const body = (() => {
    switch (op.kind) {
      case "shutdown":
      case "restart":
        return (
          <>
            <Field label="Countdown" className="w-48" hint="Windows shows a warning you can cancel during the countdown. Minimum 5 s.">
              <NumberInput min={5} max={86400} suffix="sec" value={op.delaySecs} onChange={(delaySecs) => set({ delaySecs })} />
            </Field>
            <Checkbox checked={op.force} onChange={(force) => set({ force })}>
              Force-close apps (unsaved work is lost)
            </Checkbox>
            <Note tone="warn">Emergency stop and the “Cancel shutdown” action both abort a pending {op.kind === "shutdown" ? "shutdown" : "restart"}.</Note>
          </>
        );
      case "keepAwake":
        return (
          <>
            <Field label="For" className="w-40">
              <NumberInput min={1} max={1440} suffix="min" value={op.minutes} onChange={(minutes) => set({ minutes })} />
            </Field>
            <Note>The step keeps running for this long (later steps wait). Stop it any time from the dashboard.</Note>
          </>
        );
      case "setVolume":
        return (
          <Field label={`Volume: ${op.percent}%`}>
            <input
              type="range"
              min={0}
              max={100}
              step={1}
              value={op.percent}
              onChange={(e) => set({ percent: Number(e.target.value) })}
              className="w-full accent-[var(--signal)]"
              aria-label="Volume"
            />
          </Field>
        );
      case "speak":
        return (
          <Field label="Text to say" hint={VARIABLES_HINT}>
            <TextArea rows={2} value={op.text} onChange={(e) => set({ text: e.target.value })} />
          </Field>
        );
      case "copyText":
        return (
          <Field label="Text" hint={VARIABLES_HINT}>
            <TextArea rows={3} value={op.text} onChange={(e) => set({ text: e.target.value })} />
          </Field>
        );
      case "setTheme":
        return (
          <Field label="Mode">
            <Segmented
              label="Theme"
              value={op.dark ? "dark" : "light"}
              onChange={(v) => set({ dark: v === "dark" })}
              options={[
                { value: "light", label: "Light" },
                { value: "dark", label: "Dark" },
              ]}
            />
          </Field>
        );
      case "setWallpaper":
        return (
          <Field label="Image">
            <PathInput value={op.path} onChange={(path) => set({ path })} filters={[{ name: "Images", extensions: ["jpg", "jpeg", "png", "bmp", "gif"] }]} />
          </Field>
        );
      case "clearTempFiles":
        return (
          <>
            <Field label="Only files older than" className="w-44">
              <NumberInput min={0} suffix="days" value={op.olderThanDays} onChange={(olderThanDays) => set({ olderThanDays })} />
            </Field>
            <Note>Cleans your own Temp folder. Files that programs are using are skipped.</Note>
          </>
        );
      case "emptyRecycleBin":
        return <Note tone="warn">Everything in the Recycle Bin on all drives is deleted permanently.</Note>;
      case "wifiConnect":
        return (
          <Field label="Network (profile) name" hint="A Wi-Fi network this PC has joined before, as shown in Windows settings.">
            <Input value={op.profile} onChange={(e) => set({ profile: e.target.value })} placeholder="Office" />
          </Field>
        );
      case "screenshot":
        return (
          <Field label="Save to folder" hint="Files are named “Screenshot YYYY-MM-DD HH-MM-SS.png”.">
            <PathInput kind="folder" value={op.folder} onChange={(folder) => set({ folder })} />
          </Field>
        );
      case "openFolder":
        return (
          <Field label="Folder">
            <PathInput kind="folder" value={op.path} onChange={(path) => set({ path })} />
          </Field>
        );
      case "sleep":
      case "hibernate":
        return <Note>The run finishes when the PC wakes up again.</Note>;
      case "signOut":
        return <Note tone="warn">Apps are closed immediately; unsaved work may be lost.</Note>;
      default:
        return null;
    }
  })();

  return (
    <div className="space-y-3">
      {showKind && (
        <Field label="Action">
          <Select value={op.kind} onChange={(e) => onChange(SYSTEM_OPS[e.target.value as SystemOpKind].make())}>
            {SYSTEM_GROUPS.map((g) => (
              <optgroup key={g} label={g}>
                {(Object.keys(SYSTEM_OPS) as SystemOpKind[])
                  .filter((k) => SYSTEM_OPS[k].group === g)
                  .map((k) => (
                    <option key={k} value={k}>
                      {SYSTEM_OPS[k].label}
                    </option>
                  ))}
              </optgroup>
            ))}
          </Select>
        </Field>
      )}
      {!showKind && <p className="text-[13px] text-ink-2">{meta.hint}.</p>}
      {body}
    </div>
  );
}
