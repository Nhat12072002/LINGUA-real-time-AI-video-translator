import { LoaderCircle } from "lucide-react";
import { cn } from "@/lib/cn";

/** Something is happening. `label` is read by screen readers; leave it out when a text next to it says the same. */
export function Spinner({ label, className }: { label?: string; className?: string }) {
  return (
    <span role={label ? "status" : undefined} className={cn("inline-flex shrink-0", className)}>
      <LoaderCircle className="size-4 animate-spin" aria-hidden />
      {label && <span className="sr-only">{label}</span>}
    </span>
  );
}
