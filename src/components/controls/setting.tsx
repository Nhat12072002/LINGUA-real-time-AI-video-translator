import { TriangleAlert } from "lucide-react";
import type { ReactNode } from "react";
import { Field } from "@/components/ui/field";
import { SettingRow } from "@/components/ui/panel";
import { cn } from "@/lib/cn";

export interface CompactProps {
  /** For a narrow sidebar: a small field with only the texts that matter there. Otherwise a row for `Panel`. */
  compact?: boolean;
}

interface SettingProps extends CompactProps {
  label: string;
  /** What the setting does. A sidebar leaves it out. */
  description?: ReactNode;
  /** Why the control is off, or a limit that the user has to know. Always visible. */
  note?: ReactNode;
  error?: string | null;
  /** Keeps a small control, such as a switch, beside its label in a sidebar. */
  inline?: boolean;
  /** Puts a wide control below the text of the row. */
  stacked?: boolean;
  children: ReactNode;
}

/** One setting in its two shapes, so that a page and a sidebar can never say different things. */
export function Setting({ compact, label, description, note, error, inline, stacked, children }: SettingProps) {
  if (!compact) {
    const texts = (
      <>
        {description}
        {note && <div className={cn(Boolean(description) && "mt-1")}>{note}</div>}
      </>
    );
    return (
      <SettingRow label={label} description={description || note ? texts : undefined} error={error} stacked={stacked}>
        {children}
      </SettingRow>
    );
  }
  if (inline) {
    return (
      <SettingRow label={label} description={note} error={error} className="gap-x-3 border-t-0 px-0 py-0">
        {children}
      </SettingRow>
    );
  }
  return (
    <Field label={label} help={note} error={error}>
      {children}
    </Field>
  );
}

/** A limit or a consequence in the place where the choice is made. */
export function Caution({ children }: { children: ReactNode }) {
  return (
    <span className="flex gap-1.5 text-warning">
      <TriangleAlert className="mt-0.5 size-3.5 shrink-0" aria-hidden />
      <span className="min-w-0">{children}</span>
    </span>
  );
}
