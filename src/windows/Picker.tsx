import { listen } from "@tauri-apps/api/event";
import { Crosshair } from "lucide-react";
import { useEffect, useState } from "react";
import { useTheme } from "../App";
import { Kbd } from "../components/ui";
import { CONTROL_KINDS } from "../lib/catalog";
import type { PickedTarget } from "../lib/types";

/** The small guide shown while picking something on the screen (src-tauri/src/picker.rs). */
export function PickerWindow() {
  useTheme();
  const [target, setTarget] = useState<PickedTarget | null>(null);
  useEffect(() => {
    const unlisten = listen<PickedTarget | null>("picker-target", (e) => setTarget(e.payload));
    return () => {
      unlisten.then((f) => f());
    };
  }, []);

  const kind = target ? (CONTROL_KINDS[target.control.kind] ?? "Item") : "";
  const what = target ? (target.label ? `${kind} “${target.label}”` : target.control.id ? `${kind} without text` : "A spot this app doesn't describe") : "Point at something";
  return (
    <div className="flex h-full items-center gap-4 bg-panel px-5 text-ink">
      <Crosshair className="size-6 shrink-0 text-signal-text" strokeWidth={1.8} />
      <div className="min-w-0 flex-1">
        <div className="truncate text-[14px] font-semibold">{what}</div>
        <div className="truncate text-[12.5px] text-ink-2">
          {target ? `${target.window.process} · ${target.screenX}, ${target.screenY}` : "Nothing is clicked while you're picking."}
        </div>
        <div className="mt-2 text-[12.5px] text-ink-2">
          <Kbd>Ctrl</Kbd> to choose it, <Kbd>Esc</Kbd> to cancel
        </div>
      </div>
    </div>
  );
}
