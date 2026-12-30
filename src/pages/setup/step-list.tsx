import { TotalProgress, useModelSet } from "@/components/models/download-panel";
import { t } from "@/i18n";
import { cn } from "@/lib/cn";

export interface StepEntry<T extends string> {
  id: T;
  label: string;
  /** What is chosen there right now. */
  summary: string;
  /** The summary names something that is still missing. */
  open?: boolean;
}

interface StepListProps<T extends string> {
  steps: readonly StepEntry<T>[];
  current: T;
  onChange: (step: T) => void;
}

/** All steps with what is chosen in them. Every step can be opened at any time. */
export function StepList<T extends string>({ steps, current, onChange }: StepListProps<T>) {
  return (
    <ol aria-label={t("Steps of the setup")} className="flex flex-col gap-1">
      {steps.map(({ id, label, summary, open }, index) => (
        <li key={id}>
          <button
            type="button"
            aria-current={id === current ? "step" : undefined}
            onClick={() => onChange(id)}
            className="group flex w-full items-start gap-3 rounded-md px-2.5 py-2 text-left transition-colors duration-150 ease-out hover:bg-ink/5 aria-[current=step]:bg-ink/9"
          >
            <span
              aria-hidden
              className="mt-px flex size-5 shrink-0 items-center justify-center rounded-full border border-line-strong font-medium text-2xs text-ink-2 tabular-nums group-aria-[current=step]:border-accent-solid group-aria-[current=step]:bg-accent-solid group-aria-[current=step]:text-white"
            >
              {index + 1}
            </span>
            <span className="min-w-0 flex-1">
              <span className="block font-medium text-ink-2 group-hover:text-ink group-aria-[current=step]:text-ink">
                {label}
              </span>
              <span className={cn("block text-pretty text-xs", open ? "text-warning" : "text-ink-3")}>{summary}</span>
            </span>
          </button>
        </li>
      ))}
    </ol>
  );
}

/** Keeps the progress in view on the steps that do not show the download themselves. */
export function DownloadNote({ models }: { models: string[] }) {
  const { sum } = useModelSet(models);
  if (sum.active === 0) return null;
  return (
    <section aria-label={t("Download in the background")} className="px-2.5">
      <p className="mb-2 font-medium text-xs">{t("Downloading in the background")}</p>
      <TotalProgress sum={sum} />
    </section>
  );
}
