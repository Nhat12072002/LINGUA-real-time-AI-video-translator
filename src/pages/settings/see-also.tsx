import { ENTRIES } from "./entries";
import { jumpTo } from "./jump";

/** Settings of the same subject that have their place in another section. */
export function SeeAlso({ labels }: { labels: readonly string[] }) {
  const entries = labels.flatMap((label) => ENTRIES.find((entry) => entry.label === label) ?? []);
  return (
    <p className="flex flex-wrap items-center gap-x-4 gap-y-1 px-1 text-ink-3 text-xs">
      See also
      {entries.map((entry) => (
        <button
          key={entry.label}
          type="button"
          onClick={() => jumpTo(entry)}
          className="rounded-sm text-ink-2 underline decoration-line-strong underline-offset-3 transition-colors duration-150 hover:text-ink"
        >
          {entry.label}
        </button>
      ))}
    </p>
  );
}
