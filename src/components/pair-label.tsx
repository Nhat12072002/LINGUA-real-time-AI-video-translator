import { ArrowRight, WandSparkles } from "lucide-react";
import { Flag } from "@/components/flag";
import { t } from "@/i18n";
import { languagePair } from "@/i18n/names";
import { cn } from "@/lib/cn";
import { useLanguage } from "@/stores/hooks";

/** "English to Vietnamese" with flags. A source of `null` was detected automatically. */
export function PairLabel({ source, target, className }: { source: string | null; target: string; className?: string }) {
  const from = useLanguage(source ?? "");
  const to = useLanguage(target);
  const sourceName = source === null ? t("Auto detect") : (from?.name ?? source);
  const targetName = to?.name ?? target;
  const sentence = languagePair(source === null ? null : sourceName, targetName);
  return (
    <span className={cn("inline-flex min-w-0 items-center", className)}>
      {/* One sentence for screen readers: they would run the pieces below together. */}
      <span className="sr-only">{sentence}</span>
      {/* A narrow list cuts long names off. The mouse still finds them. */}
      <span aria-hidden title={sentence} className="inline-flex min-w-0 items-center gap-1.5">
        {source === null ? <WandSparkles className="size-3.5 shrink-0 text-ink-2" /> : <Flag country={from?.flag} />}
        <span className="truncate">{sourceName}</span>
        <ArrowRight className="size-3! shrink-0 text-ink-3" />
        <Flag country={to?.flag} />
        <span className="truncate">{targetName}</span>
      </span>
    </span>
  );
}
