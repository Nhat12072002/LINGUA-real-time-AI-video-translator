import { BookA, Plus } from "lucide-react";
import type { ReactNode } from "react";
import { Flag } from "@/components/flag";
import { Button } from "@/components/ui/button";

/** Stands where the table would be: what a glossary is good for, shown with one line. */
export function Introduction({ onAdd }: { onAdd: () => void }) {
  return (
    <div className="flex h-full overflow-y-auto">
      <div className="m-auto flex w-full max-w-140 flex-col items-center py-4 text-center">
        <span className="flex size-11 items-center justify-center rounded-lg border border-line bg-raised text-ink-2 shadow-raised">
          <BookA className="size-5" aria-hidden />
        </span>
        <h2 className="mt-4 font-semibold text-lg">Your words, translated your way</h2>
        <p className="mt-1 max-w-110 text-balance text-ink-2">
          Add a name that has to stay as it is, or a term with the translation you want. LINGUA then uses it in every line.
        </p>
        <dl className="mt-6 w-full rounded-lg border border-line bg-surface text-left shadow-panel">
          <Line name="Example" country="US" lang="en">
            Will, meet me at Iron Harbor.
          </Line>
          <Line name="Without an entry" country="VN" lang="vi">
            Will, gặp tôi ở <mark className="bg-transparent text-warning">Cảng Sắt</mark> nhé.
          </Line>
          <Line name="“Iron Harbor” kept as it is" country="VN" lang="vi">
            Will, gặp tôi ở <mark className="bg-transparent text-success">Iron Harbor</mark> nhé.
          </Line>
        </dl>
        <Button variant="primary" icon={Plus} onClick={onAdd} className="mt-6">
          Add your first entry
        </Button>
        <p className="mt-3 text-balance text-ink-3 text-xs">
          You can also add a word from a transcript: “Add to glossary” is in the menu of every line.
        </p>
      </div>
    </div>
  );
}

function Line({ name, country, lang, children }: { name: string; country: string; lang: string; children: ReactNode }) {
  return (
    <div className="grid grid-cols-[180px_minmax(0,1fr)] items-center gap-4 border-line border-t px-5 py-3 first:border-t-0">
      <dt className="text-ink-2 text-xs">{name}</dt>
      <dd className="flex items-center gap-2.5 text-md" lang={lang}>
        <Flag country={country} />
        <span>{children}</span>
      </dd>
    </div>
  );
}
