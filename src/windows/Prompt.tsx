import { MessageCircleQuestionMark } from "lucide-react";
import { useEffect, useState } from "react";
import { useTheme } from "../App";
import { Button } from "../components/ui";
import { api } from "../lib/api";
import type { PromptRequest } from "../lib/types";
import { tr } from "../lib/i18n";

function remainingSecs(p: PromptRequest): number | null {
  if (!p.timeoutSecs) return null;
  const elapsed = (Date.now() - new Date(p.createdAt).getTime()) / 1000;
  return Math.max(0, Math.ceil(p.timeoutSecs - elapsed));
}

const clock = (s: number) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;

/** The window an "Ask me" step opens. Answering (or closing it) resumes the run. */
export function PromptWindow({ id }: { id: string }) {
  useTheme();
  const [prompt, setPrompt] = useState<PromptRequest | null | undefined>(undefined);
  const [text, setText] = useState("");
  const [left, setLeft] = useState<number | null>(null);
  const [sent, setSent] = useState(false);

  useEffect(() => {
    api.getPrompt(id).then((p) => {
      setPrompt(p);
      if (p?.input) setText(p.defaultAnswer);
    });
  }, [id]);

  useEffect(() => {
    if (!prompt?.timeoutSecs) return;
    const tick = () => setLeft(remainingSecs(prompt));
    tick();
    const t = window.setInterval(tick, 500);
    return () => window.clearInterval(t);
  }, [prompt]);

  const answer = (a: string | null) => {
    if (sent) return;
    setSent(true);
    api.answerPrompt(id, a);
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && answer(null);
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  if (prompt === undefined) return <div className="h-full bg-panel" />;
  if (prompt === null) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-4 bg-panel p-6 text-center text-ink">
        <p className="text-[14px] text-ink-2">{tr("This question isn’t waiting for an answer any more.")}</p>
        <Button onClick={() => answer(null)}>{tr("Close")}</Button>
      </div>
    );
  }

  const countdown = left !== null ? clock(left) : null;
  return (
    <div className="flex h-full flex-col bg-panel text-ink">
      <div className="flex min-h-0 flex-1 gap-3.5 overflow-y-auto px-6 pt-6 pb-4">
        <MessageCircleQuestionMark className="mt-0.5 size-6 shrink-0 text-signal-text" strokeWidth={1.8} />
        <div className="min-w-0 flex-1">
          <h1 className="text-[17px] leading-snug font-semibold [overflow-wrap:anywhere]">{prompt.title}</h1>
          {prompt.message && <p className="mt-1.5 text-[13.5px] [overflow-wrap:anywhere] whitespace-pre-wrap text-ink-2">{prompt.message}</p>}
          {prompt.input && (
            <form
              className="mt-4"
              onSubmit={(e) => {
                e.preventDefault();
                answer(text);
              }}
            >
              <input autoFocus className="field-input" value={text} onChange={(e) => setText(e.target.value)} aria-label={tr("Your answer")} />
            </form>
          )}
        </div>
      </div>
      <div className="border-t border-line bg-sunken px-6 py-3">
        <div className="flex flex-wrap items-center justify-end gap-2">
          {prompt.input ? (
            <>
              <Button disabled={sent} onClick={() => answer(null)}>
                {tr("Cancel")}
              </Button>
              <Button variant="primary" disabled={sent} onClick={() => answer(text)}>
                {tr("OK{0}", countdown && prompt.defaultAnswer ? ` (${countdown})` : "")}
              </Button>
            </>
          ) : (
            prompt.choices.map((c, i) => {
              const isDefault = c === prompt.defaultAnswer;
              return (
                <Button key={c} variant={isDefault || (!prompt.defaultAnswer && i === 0) ? "primary" : "secondary"} disabled={sent} autoFocus={prompt.defaultAnswer ? isDefault : i === 0} onClick={() => answer(c)}>
                  {c}
                  {isDefault && countdown ? ` (${countdown})` : ""}
                </Button>
              );
            })
          )}
        </div>
        <p className="mt-2 text-end text-[11.5px] text-ink-3">
          {tr("From “{0}”{1} · Esc to dismiss", prompt.taskName, countdown && !prompt.defaultAnswer ? tr(" · stops in {0} without an answer", countdown) : "")}
        </p>
      </div>
    </div>
  );
}
