import { AppWindow, Cloud, Laptop, Server, ShieldCheck } from "lucide-react";
import { cn } from "@/lib/cn";
import { Badge } from "@/components/ui/badge";
import { t } from "@/i18n";
import type { ProviderKind } from "@/types";

const ICONS = { local: Laptop, windows: AppWindow, open_ai_compatible: Server };
const hasIcon = (kind: ProviderKind): kind is keyof typeof ICONS => kind in ICONS;

/** A small tile that makes a provider easy to find again. The logos of the providers belong to them. */
export function ProviderMark({ kind, name, className }: { kind: ProviderKind; name: string; className?: string }) {
  const Icon = hasIcon(kind) ? ICONS[kind] : null;
  return (
    <span
      aria-hidden
      className={cn(
        "flex size-9 shrink-0 items-center justify-center rounded-md border border-line bg-raised font-semibold text-ink-2 text-md shadow-raised",
        className,
      )}
    >
      {Icon ? <Icon className="size-4.5" /> : name.charAt(0).toUpperCase()}
    </span>
  );
}

/** Whether lines and sound leave this computer. The connection "This computer" says it with its name. */
export function PlaceBadge({ kind, local }: { kind: ProviderKind; local: boolean }) {
  if (kind === "local") return null;
  return local ? <Badge icon={Laptop}>{t("On this computer")}</Badge> : <Badge icon={Cloud}>{t("Cloud")}</Badge>;
}

/** The sentence of the provider about what is sent where. */
export function PrivacyNote({ local, text, className }: { local: boolean; text: string; className?: string }) {
  const Icon = local ? ShieldCheck : Cloud;
  return (
    <span className={cn("flex items-start gap-2 text-pretty text-ink-2 text-xs", className)}>
      <Icon className="mt-0.5 size-3.5 shrink-0" aria-hidden />
      {text}
    </span>
  );
}
