import { t } from "@/i18n";
import { cn } from "@/lib/cn";
import { formatClock } from "@/lib/format";
import { useElapsed } from "@/stores/session";

/** The running time of the session. Only this text renders every second. */
export function SessionClock({ className }: { className?: string }) {
  const elapsed = useElapsed();
  return (
    <time aria-label={t("Running time")} className={cn("tabular-nums", className)}>
      {formatClock(elapsed)}
    </time>
  );
}
