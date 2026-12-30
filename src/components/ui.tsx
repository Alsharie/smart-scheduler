import clsx from "clsx";
import { Loader2, X } from "lucide-react";
import {
  type ButtonHTMLAttributes,
  type InputHTMLAttributes,
  type ReactNode,
  type SelectHTMLAttributes,
  type TextareaHTMLAttributes,
  forwardRef,
  useEffect,
  useId,
  useRef,
} from "react";
import type { RunStatus } from "../lib/types";
import { tr } from "../lib/i18n";

// ------------------------------------------------------------------ Button

type Variant = "primary" | "secondary" | "ghost" | "danger" | "danger-solid";

export const Button = forwardRef<
  HTMLButtonElement,
  ButtonHTMLAttributes<HTMLButtonElement> & { variant?: Variant; size?: "sm" | "md"; icon?: ReactNode; loading?: boolean }
>(function Button({ variant = "secondary", size = "md", icon, loading, className, children, disabled, ...rest }, ref) {
  return (
    <button
      ref={ref}
      disabled={disabled || loading}
      className={clsx(
        "inline-flex select-none items-center justify-center gap-1.5 whitespace-nowrap rounded-md font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-50",
        size === "md" ? "h-9 px-3.5 text-[13.5px]" : "h-7.5 px-2.5 text-[12.5px]",
        variant === "primary" && "bg-signal text-signal-ink hover:brightness-[1.04] active:brightness-95",
        variant === "secondary" && "border border-line bg-panel text-ink hover:border-line-strong hover:bg-sunken",
        variant === "ghost" && "text-ink-2 hover:bg-sunken hover:text-ink",
        variant === "danger" && "border border-line bg-panel text-bad hover:border-bad hover:bg-bad-soft",
        variant === "danger-solid" && "bg-bad text-white hover:brightness-110",
        className,
      )}
      {...rest}
    >
      {loading ? <Loader2 className="size-4 animate-spin" /> : icon}
      {children}
    </button>
  );
});

export function IconButton({
  label,
  className,
  children,
  tone,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { label: string; tone?: "danger" }) {
  return (
    <button
      aria-label={label}
      title={label}
      className={clsx(
        "inline-flex size-8 items-center justify-center rounded-md text-ink-2 transition-colors hover:bg-sunken hover:text-ink disabled:opacity-40",
        tone === "danger" && "hover:!text-bad",
        className,
      )}
      {...rest}
    >
      {children}
    </button>
  );
}

// ------------------------------------------------------------------ Inputs

export function Field({
  label,
  hint,
  error,
  children,
  className,
  htmlFor,
}: {
  label?: ReactNode;
  hint?: ReactNode;
  error?: string | null;
  children: ReactNode;
  className?: string;
  htmlFor?: string;
}) {
  return (
    <div className={clsx("flex min-w-0 flex-col gap-1.5", className)}>
      {label && (
        <label htmlFor={htmlFor} className="text-[12.5px] font-semibold text-ink-2">
          {label}
        </label>
      )}
      {children}
      {error ? <p className="text-[12px] text-bad">{error}</p> : hint ? <p className="text-[12px] text-ink-3">{hint}</p> : null}
    </div>
  );
}

export const Input = forwardRef<HTMLInputElement, InputHTMLAttributes<HTMLInputElement> & { mono?: boolean }>(
  function Input({ className, mono, ...rest }, ref) {
    return <input ref={ref} className={clsx("field-input", mono && "code", className)} spellCheck={false} {...rest} />;
  },
);

export function TextArea({ className, mono, ...rest }: TextareaHTMLAttributes<HTMLTextAreaElement> & { mono?: boolean }) {
  return <textarea className={clsx("field-input min-h-20 resize-y", mono && "code", className)} spellCheck={false} {...rest} />;
}

export function Select({ className, children, ...rest }: SelectHTMLAttributes<HTMLSelectElement>) {
  return (
    <select className={clsx("field-input appearance-auto pe-8", className)} {...rest}>
      {children}
    </select>
  );
}

export function NumberInput({
  value,
  onChange,
  min = 0,
  max,
  suffix,
  className,
  ...rest
}: Omit<InputHTMLAttributes<HTMLInputElement>, "value" | "onChange"> & {
  value: number;
  onChange: (n: number) => void;
  min?: number;
  max?: number;
  suffix?: string;
}) {
  return (
    <div className={clsx("relative", className)}>
      <input
        type="number"
        className={clsx("field-input num", suffix && "pe-12")}
        value={Number.isFinite(value) ? value : ""}
        min={min}
        max={max}
        onChange={(e) => {
          const n = e.target.valueAsNumber;
          onChange(Number.isFinite(n) ? Math.max(min, max !== undefined ? Math.min(max, n) : n) : min);
        }}
        {...rest}
      />
      {suffix && <span className="pointer-events-none absolute top-1/2 end-3 -translate-y-1/2 text-[12px] text-ink-3">{suffix}</span>}
    </div>
  );
}

export function Switch({
  checked,
  onChange,
  label,
  disabled,
  size = "md",
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  label: string;
  disabled?: boolean;
  size?: "sm" | "md";
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      title={label}
      disabled={disabled}
      onClick={(e) => {
        e.stopPropagation();
        onChange(!checked);
      }}
      className={clsx(
        "relative inline-flex shrink-0 items-center rounded-full transition-colors disabled:opacity-40",
        size === "md" ? "h-5.5 w-9.5" : "h-4.5 w-8",
        checked ? "bg-signal" : "bg-line-strong",
      )}
    >
      <span
        className={clsx(
          "inline-block rounded-full bg-white shadow transition-transform",
          size === "md" ? "size-4.5" : "size-3.5",
          checked ? (size === "md" ? "translate-x-[18px] rtl:-translate-x-[18px]" : "translate-x-[15px] rtl:-translate-x-[15px]") : "translate-x-[2px] rtl:-translate-x-[2px]",
        )}
      />
    </button>
  );
}

/** Label + description on the left, control on the right. */
export function SettingRow({ title, description, children }: { title: ReactNode; description?: ReactNode; children: ReactNode }) {
  return (
    <div className="flex items-center justify-between gap-6 py-3.5">
      <div className="min-w-0">
        <div className="text-[13.5px] font-medium text-ink">{title}</div>
        {description && <div className="mt-0.5 max-w-[60ch] text-[12.5px] text-ink-2">{description}</div>}
      </div>
      <div className="shrink-0">{children}</div>
    </div>
  );
}

export function Checkbox({ checked, onChange, children }: { checked: boolean; onChange: (v: boolean) => void; children: ReactNode }) {
  const id = useId();
  return (
    <label htmlFor={id} className="inline-flex cursor-pointer items-center gap-2 text-[13px] text-ink">
      <input id={id} type="checkbox" checked={checked} onChange={(e) => onChange(e.target.checked)} className="size-4 accent-[var(--signal)]" />
      {children}
    </label>
  );
}

export function Segmented<T extends string | number>({
  value,
  onChange,
  options,
  label,
}: {
  value: T;
  onChange: (v: T) => void;
  options: { value: T; label: ReactNode }[];
  label: string;
}) {
  return (
    <div role="radiogroup" aria-label={label} className="inline-flex rounded-md border border-line bg-sunken p-0.5">
      {options.map((o) => (
        <button
          key={String(o.value)}
          type="button"
          role="radio"
          aria-checked={value === o.value}
          onClick={() => onChange(o.value)}
          className={clsx(
            "rounded-[5px] px-2.5 py-1 text-[12.5px] font-medium transition-colors",
            value === o.value ? "bg-panel text-ink shadow-panel" : "text-ink-2 hover:text-ink",
          )}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}

// ---------------------------------------------------------------- Display

export function Panel({ className, children, ...rest }: { className?: string; children: ReactNode } & React.HTMLAttributes<HTMLDivElement>) {
  return (
    <section className={clsx("rounded-[10px] border border-line bg-panel", className)} {...rest}>
      {children}
    </section>
  );
}

export function PanelHeader({ title, action, sub }: { title: ReactNode; action?: ReactNode; sub?: ReactNode }) {
  return (
    <header className="flex items-center justify-between gap-4 border-b border-line px-5 py-3">
      <div className="min-w-0">
        <h2 className="text-[15px]">{title}</h2>
        {sub && <p className="text-[12.5px] text-ink-2">{sub}</p>}
      </div>
      {action}
    </header>
  );
}

const STATUS: Record<RunStatus, { label: string; cls: string; dot: string }> = {
  running: { label: tr("Running"), cls: "bg-run-soft text-run", dot: "bg-run" },
  success: { label: tr("Succeeded"), cls: "bg-ok-soft text-ok", dot: "bg-ok" },
  partial: { label: tr("Partly failed"), cls: "bg-signal-soft text-signal-text", dot: "bg-signal" },
  failed: { label: tr("Failed"), cls: "bg-bad-soft text-bad", dot: "bg-bad" },
  cancelled: { label: tr("Cancelled"), cls: "bg-sunken text-ink-2", dot: "bg-ink-3" },
  interrupted: { label: tr("Interrupted"), cls: "bg-bad-soft text-bad", dot: "bg-bad" },
};

export const statusDot = (s: RunStatus) => STATUS[s].dot;
export const statusLabel = (s: RunStatus) => STATUS[s].label;

export function StatusPill({ status }: { status: RunStatus }) {
  const s = STATUS[status];
  return (
    <span className={clsx("inline-flex items-center gap-1.5 rounded-full px-2 py-0.5 text-[12px] font-medium whitespace-nowrap", s.cls)}>
      <span className={clsx("size-1.5 rounded-full", s.dot, status === "running" && "pulse")} />
      {s.label}
    </span>
  );
}

export function Tag({ children, tone = "neutral", title }: { children: ReactNode; tone?: "neutral" | "signal" | "bad" | "ok"; title?: string }) {
  return (
    <span
      title={title}
      className={clsx(
        "inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11.5px] font-medium whitespace-nowrap",
        tone === "neutral" && "bg-sunken text-ink-2",
        tone === "signal" && "bg-signal-soft text-signal-text",
        tone === "bad" && "bg-bad-soft text-bad",
        tone === "ok" && "bg-ok-soft text-ok",
      )}
    >
      {children}
    </span>
  );
}

export function Empty({ icon, title, children, action }: { icon?: ReactNode; title: string; children?: ReactNode; action?: ReactNode }) {
  return (
    <div className="flex flex-col items-center px-6 py-12 text-center">
      {icon && <div className="mb-3 text-ink-3">{icon}</div>}
      <h3 className="text-[15px]">{title}</h3>
      {children && <p className="mt-1 max-w-[46ch] text-[13px] text-ink-2">{children}</p>}
      {action && <div className="mt-4">{action}</div>}
    </div>
  );
}

export function Kbd({ children }: { children: ReactNode }) {
  return <kbd className="rounded border border-line bg-sunken px-1.5 py-0.5 font-mono text-[11px] text-ink-2">{children}</kbd>;
}

// ------------------------------------------------------------------ Modal

export function Modal({
  open,
  onClose,
  title,
  children,
  footer,
  width = 560,
}: {
  open: boolean;
  onClose: () => void;
  title: ReactNode;
  children: ReactNode;
  footer?: ReactNode;
  width?: number;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const d = ref.current;
    if (!d) return;
    if (open && !d.open) d.showModal();
    if (!open && d.open) d.close();
  }, [open]);
  return (
    <dialog
      ref={ref}
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
      onClick={(e) => e.target === ref.current && onClose()}
      className="m-auto max-h-[85vh] rounded-xl border border-line bg-panel p-0 text-ink shadow-pop"
      style={{ width: `min(${width}px, calc(100vw - 48px))` }}
    >
      {open && (
        <div className="flex max-h-[85vh] flex-col">
          <header className="flex items-center justify-between gap-4 px-6 pt-5 pb-3">
            <h2 className="text-[17px]">{title}</h2>
            <IconButton label={tr("Close")} onClick={onClose}>
              <X className="size-4" />
            </IconButton>
          </header>
          <div className="min-h-0 overflow-y-auto px-6 pb-5">{children}</div>
          {footer && <footer className="flex justify-end gap-2 border-t border-line bg-sunken px-6 py-3.5">{footer}</footer>}
        </div>
      )}
    </dialog>
  );
}

export function ConfirmDialog({
  open,
  title,
  children,
  confirmLabel,
  cancelLabel = tr("Cancel"),
  tone = "danger",
  onConfirm,
  onClose,
  loading,
}: {
  open: boolean;
  title: string;
  children: ReactNode;
  confirmLabel: string;
  cancelLabel?: string;
  tone?: "danger" | "primary";
  onConfirm: () => void;
  onClose: () => void;
  loading?: boolean;
}) {
  return (
    <Modal
      open={open}
      onClose={onClose}
      title={title}
      width={460}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            {cancelLabel}
          </Button>
          <Button variant={tone === "danger" ? "danger-solid" : "primary"} onClick={onConfirm} loading={loading} autoFocus>
            {confirmLabel}
          </Button>
        </>
      }
    >
      <div className="text-[13.5px] text-ink-2">{children}</div>
    </Modal>
  );
}
