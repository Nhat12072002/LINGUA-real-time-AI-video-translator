import { t, tr } from "@/i18n";
import { ENTRIES, type Label } from "./entries";
import { jumpTo } from "./jump";

/** Settings of the same subject that have their place in another section. */
export function SeeAlso({ labels }: { labels: readonly Label[] }) {
  const entries = labels.flatMap((label) => ENTRIES.find((entry) => entry.label.english === label) ?? []);
  return (
    <p className="flex flex-wrap items-center gap-x-4 gap-y-1 px-1 text-ink-3 text-xs">
      {t("See also")}
      {entries.map((entry) => (
        <button
          key={entry.label.english}
          type="button"
          onClick={() => jumpTo(entry)}
          className="rounded-sm text-ink-2 underline decoration-line-strong underline-offset-3 transition-colors duration-150 hover:text-ink"
        >
          {tr(entry.label)}
        </button>
      ))}
    </p>
  );
}
