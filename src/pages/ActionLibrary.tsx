import { groupLabel, tr } from "../lib/i18n";
import clsx from "clsx";
import { CalendarPlus, Play, Search } from "lucide-react";
import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { toast } from "sonner";
import { Page, PageHeader } from "../components/PageHeader";
import { RunDrawer } from "../components/RunDrawer";
import { SystemOpFields } from "../components/SystemOpFields";
import { Button, IconButton, Modal } from "../components/ui";
import { api, errorText } from "../lib/api";
import { useSettings } from "../lib/queries";
import { PERMISSION_LABEL, SYSTEM_GROUPS, SYSTEM_OPS, describeSystemOp, systemPermission } from "../lib/systemActions";
import type { SystemOp, SystemOpKind } from "../lib/types";

const RISK_NOTE: Partial<Record<string, string>> = {
  disruptive: tr("Interrupts work"),
  destructive: tr("Deletes data"),
};

/** Verb for the confirm button, so it says exactly what happens. */
function runLabel(op: SystemOp): string {
  switch (op.kind) {
    case "shutdown":
      return tr("Shut down in {0} s", op.delaySecs);
    case "restart":
      return tr("Restart in {0} s", op.delaySecs);
    case "sleep":
      return tr("Sleep now");
    case "hibernate":
      return tr("Hibernate now");
    case "signOut":
      return tr("Sign out now");
    case "lockScreen":
      return tr("Lock now");
    case "emptyRecycleBin":
      return tr("Empty the Recycle Bin");
    case "clearTempFiles":
      return tr("Clear temporary files");
    default:
      return tr("Run now");
  }
}

export function ActionLibrary() {
  const navigate = useNavigate();
  const { data: settings } = useSettings();
  const [query, setQuery] = useState("");
  const [pending, setPending] = useState<SystemOp | null>(null);
  const [busy, setBusy] = useState(false);
  const [openRun, setOpenRun] = useState<number | null>(null);
  const q = query.trim().toLowerCase();

  const run = async (op: SystemOp) => {
    setBusy(true);
    try {
      const runId = await api.runQuickAction({ type: "system", op });
      setPending(null);
      toast.success(tr("Started: {0}", describeSystemOp(op)), runId ? { action: { label: tr("View log"), onClick: () => setOpenRun(runId) } } : undefined);
    } catch (e) {
      toast.error(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  const start = (kind: SystemOpKind) => {
    const meta = SYSTEM_OPS[kind];
    const op = meta.make();
    if (meta.configurable || meta.risk === "disruptive" || meta.risk === "destructive") setPending(op);
    else run(op);
  };

  const blocked = (kind: SystemOpKind) => {
    const need = systemPermission(kind);
    return need && settings && !settings.permissions[need] ? PERMISSION_LABEL[need] : null;
  };

  const groups = SYSTEM_GROUPS.map((g) => ({
    group: g,
    kinds: (Object.keys(SYSTEM_OPS) as SystemOpKind[]).filter(
      (k) => SYSTEM_OPS[k].group === g && (!q || SYSTEM_OPS[k].label.toLowerCase().includes(q) || SYSTEM_OPS[k].hint.toLowerCase().includes(q)),
    ),
  })).filter((g) => g.kinds.length);

  const pendingMeta = pending ? SYSTEM_OPS[pending.kind] : null;

  return (
    <Page>
      <PageHeader
        title={tr("Action library")}
        description={tr("Ready-made actions that need no commands or scripts. Run one now, schedule it, or add it as a step in any workflow.")}
        actions={
          <div className="relative w-72">
            <Search className="pointer-events-none absolute top-1/2 start-3 size-4 -translate-y-1/2 text-ink-3" />
            <input className="field-input ps-9" placeholder={tr("Search actions")} value={query} onChange={(e) => setQuery(e.target.value)} />
          </div>
        }
      />
      <div className="space-y-8 px-8">
        {groups.map(({ group, kinds }) => (
          <section key={group}>
            <h2 className="mb-3 text-[16px]">{groupLabel(group)}</h2>
            <div className="grid grid-cols-1 gap-3 md:grid-cols-2 2xl:grid-cols-3">
              {kinds.map((k) => {
                const m = SYSTEM_OPS[k];
                const off = blocked(k);
                return (
                  <article key={k} className="flex items-center gap-3 rounded-[10px] border border-line bg-panel py-3 pe-2 ps-3 transition-colors hover:border-line-strong">
                    <div
                      title={RISK_NOTE[m.risk]}
                      className={clsx(
                        "flex size-9 shrink-0 items-center justify-center rounded-lg",
                        m.risk === "destructive" ? "bg-bad-soft text-bad" : m.risk === "disruptive" ? "bg-signal-soft text-signal-text" : "bg-sunken text-ink-2",
                      )}
                    >
                      <m.icon className="size-[18px]" strokeWidth={1.8} />
                    </div>
                    <div className="min-w-0 flex-1">
                      <h3 className="truncate font-sans text-[13.5px] font-semibold">{m.label}</h3>
                      <p className={clsx("truncate text-[12.5px]", off ? "text-bad" : "text-ink-2")} title={off ? tr("Turned off in Settings: {0}", off) : m.hint}>
                        {off ? tr("Off in Settings: {0}", off) : m.hint}
                      </p>
                    </div>
                    <Button size="sm" icon={<Play className="size-3.5" />} disabled={!!off} onClick={() => start(k)}>
                      {tr("Run")}
                    </Button>
                    <IconButton label={tr("Schedule “{0}”", m.label)} onClick={() => navigate(`/create?system=${k}`)}>
                      <CalendarPlus className="size-4" />
                    </IconButton>
                  </article>
                );
              })}
            </div>
          </section>
        ))}
        {groups.length === 0 && <p className="py-10 text-center text-[13px] text-ink-2">{tr("No action matches “{0}”.", query)}</p>}
      </div>

      <Modal
        open={!!pending}
        onClose={() => setPending(null)}
        title={pendingMeta?.label ?? ""}
        width={500}
        footer={
          pending && (
            <>
              <Button variant="ghost" onClick={() => setPending(null)}>
                {tr("Cancel")}
              </Button>
              <Button
                variant={pendingMeta?.risk === "destructive" || pendingMeta?.risk === "disruptive" ? "danger-solid" : "primary"}
                loading={busy}
                onClick={() => run(pending)}
                autoFocus
              >
                {runLabel(pending)}
              </Button>
            </>
          )
        }
      >
        {pending && <SystemOpFields op={pending} onChange={setPending} showKind={false} />}
      </Modal>
      <RunDrawer runId={openRun} onClose={() => setOpenRun(null)} />
    </Page>
  );
}
