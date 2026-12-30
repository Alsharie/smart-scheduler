import { useQuery, useQueryClient } from "@tanstack/react-query";
import { RotateCcw, Trash2 } from "lucide-react";
import { toast } from "sonner";
import { api, errorText } from "../lib/api";
import { relative } from "../lib/format";
import { keys } from "../lib/queries";
import { Button, IconButton, Modal } from "./ui";
import { tr } from "../lib/i18n";

export const useDeletedTasks = () => useQuery({ queryKey: keys.deleted, queryFn: api.listDeletedTasks });

/** Deleted tasks, which can be brought back for 30 days. */
export function DeletedTasksDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const qc = useQueryClient();
  const { data = [] } = useDeletedTasks();
  const act = async (work: Promise<unknown>, done: string) => {
    try {
      await work;
      toast.success(done);
    } catch (e) {
      toast.error(errorText(e));
    }
    qc.invalidateQueries({ queryKey: keys.tasks });
  };
  return (
    <Modal open={open} onClose={onClose} title={tr("Recently deleted")} width={560}>
      <p className="mb-3 text-[13px] text-ink-2">{tr("Deleted tasks are kept for 30 days. Bringing one back restores its schedule and steps as they were.")}</p>
      {data.length === 0 ? (
        <p className="py-6 text-center text-[13px] text-ink-2">{tr("Nothing here.")}</p>
      ) : (
        <ul className="divide-y divide-line rounded-lg border border-line">
          {data.map((t) => (
            <li key={t.id} className="flex items-center gap-3 py-2 ps-4 pe-2">
              <div className="min-w-0 flex-1">
                <div className="truncate text-[13.5px] font-semibold">{t.name}</div>
                <div className="text-[12px] text-ink-3">{tr("Deleted {0}", relative(t.deletedAt))}</div>
              </div>
              <Button size="sm" icon={<RotateCcw className="size-3.5" />} onClick={() => act(api.undeleteTask(t.id), tr("Brought back “{0}”", t.name))}>
                {tr("Bring back")}
              </Button>
              <IconButton label={tr("Remove “{0}” for good", t.name)} tone="danger" onClick={() => act(api.purgeTask(t.id), tr("Removed “{0}” for good", t.name))}>
                <Trash2 className="size-4" />
              </IconButton>
            </li>
          ))}
        </ul>
      )}
    </Modal>
  );
}
