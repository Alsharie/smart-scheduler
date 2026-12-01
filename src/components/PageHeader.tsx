import type { ReactNode } from "react";

export function PageHeader({ title, description, actions }: { title: string; description?: ReactNode; actions?: ReactNode }) {
  return (
    <header className="flex flex-wrap items-end justify-between gap-4 px-8 pt-7 pb-6">
      <div className="min-w-0">
        <h1 className="text-[26px] leading-tight">{title}</h1>
        {description && <p className="mt-1 max-w-[70ch] text-[13.5px] text-ink-2">{description}</p>}
      </div>
      {actions && <div className="flex items-center gap-2">{actions}</div>}
    </header>
  );
}

export function Page({ children }: { children: ReactNode }) {
  return <div className="mx-auto max-w-[1280px] pb-12">{children}</div>;
}
