import { ExternalLink as Icon } from "lucide-react";
import type { ReactNode } from "react";
import { cn } from "@/lib/cn";
import { ipc } from "@/lib/ipc";
import { showError } from "@/lib/notify";

/** A page of a provider or a model. It opens in the browser, never inside LINGUA. */
export function ExternalLink({ href, className, children }: { href: string; className?: string; children: ReactNode }) {
  return (
    <button
      type="button"
      role="link"
      title={href}
      className={cn("inline-flex items-center gap-1 rounded-sm text-accent hover:underline", className)}
      onClick={() => void ipc.openUrl(href).catch(showError)}
    >
      {children}
      <Icon className="size-3 shrink-0" aria-hidden />
    </button>
  );
}
