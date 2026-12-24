import { ExternalLink } from "@/components/ui/external-link";
import { cn } from "@/lib/cn";
import { RULES_IN_SHORT, rulesOf } from "@/lib/model-rules";
import type { LocalModel } from "@/types";

/** Says before the download what the makers of a voice forbid. Nothing is drawn for models without such rules. */
export function UseRules({ models, className }: { models: readonly LocalModel[]; className?: string }) {
  const model = models.find(rulesOf);
  const rules = model && rulesOf(model);
  if (!rules) return null;
  return (
    <p className={cn("text-pretty text-ink-2 text-xs", className)}>
      With the download of {model.name} you accept its <ExternalLink href={rules}>rules of use</ExternalLink>.{" "}
      {RULES_IN_SHORT}
    </p>
  );
}
