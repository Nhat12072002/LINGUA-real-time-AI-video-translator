import type { LucideIcon } from "lucide-react";
import type { ReactNode } from "react";

/** A fact between the settings. It looks like a `SettingRow`, but there is nothing to change. */
export function InfoRow({ icon: Icon, title, children }: { icon?: LucideIcon; title: string; children: ReactNode }) {
  return (
    <div className="flex gap-3 border-line border-t px-5 py-3.5 first:border-t-0">
      {Icon && <Icon className="mt-0.5 size-4 shrink-0 text-ink-2" aria-hidden />}
      <div className="min-w-0 flex-1">
        <h3 className="font-medium">{title}</h3>
        <div className="max-w-prose select-text text-pretty text-ink-2 text-xs">{children}</div>
      </div>
    </div>
  );
}
