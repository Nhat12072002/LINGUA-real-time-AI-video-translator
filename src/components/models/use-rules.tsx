import { ExternalLink } from "@/components/ui/external-link";
import { cn } from "@/lib/cn";
import type { LocalModel } from "@/types";

/** Licences of this family oblige everybody who passes a model on to bind the users to its rules. */
const hasRules = ({ license, licenseUrl }: LocalModel) => license.startsWith("OpenRAIL") && licenseUrl !== null;

/** Says before the download what the makers of a voice forbid. Nothing is drawn for models without such rules. */
export function UseRules({ models, className }: { models: readonly LocalModel[]; className?: string }) {
  const [model] = models.filter(hasRules);
  if (!model?.licenseUrl) return null;
  return (
    <p className={cn("text-pretty text-ink-2 text-xs", className)}>
      With the download of {model.name} you accept its{" "}
      <ExternalLink href={model.licenseUrl}>rules of use</ExternalLink>. For example, do not imitate people without their
      consent, and say that a machine speaks when you pass the sound on.
    </p>
  );
}
