import { CircleAlert } from "lucide-react";
import { createContext, type ReactNode, useContext, useId } from "react";
import { t } from "@/i18n";
import { cn } from "@/lib/cn";

interface FieldIds {
  id: string;
  labelId: string;
  describedBy: string | undefined;
  invalid: boolean;
}

const FieldContext = createContext<FieldIds | null>(null);

/** Popups are drawn by a control but do not belong to its label, so they start without one. */
export const FieldBoundary = ({ children }: { children: ReactNode }) => (
  <FieldContext value={null}>{children}</FieldContext>
);

/**
 * Connects a control with the label, help and error of the `Field` or `SettingRow` around it.
 * `label` names a control that stands alone. `showsValue` is for buttons whose text is the chosen value:
 * a screen reader then says "Model, Whisper" instead of only "Model".
 */
export function useFieldProps({ id, label, showsValue }: { id?: string; label?: string; showsValue?: boolean } = {}) {
  const field = useContext(FieldContext);
  const ownId = useId();
  const controlId = id ?? field?.id ?? ownId;
  const labelledBy = showsValue ? `${field?.labelId} ${controlId}` : field?.labelId;
  return {
    id: controlId,
    "aria-label": label,
    "aria-labelledby": label || !field ? undefined : labelledBy,
    "aria-describedby": field?.describedBy,
    "aria-invalid": field?.invalid || undefined,
  };
}

/** Creates the ids for a label, its texts and its control. */
export function useFieldIds(hasHelp: boolean, hasError: boolean) {
  const id = useId();
  const [labelId, helpId, errorId] = [`${id}-label`, `${id}-help`, `${id}-error`];
  const describedBy = [hasError && errorId, hasHelp && helpId].filter(Boolean).join(" ") || undefined;
  return { id, labelId, helpId, errorId, describedBy, invalid: hasError };
}

export function FieldProvider({ ids, children }: { ids: FieldIds; children: ReactNode }) {
  return <FieldContext value={ids}>{children}</FieldContext>;
}

export interface FieldProps {
  label: string;
  /** Shown below the control. */
  help?: ReactNode;
  error?: string | null;
  /** Adds "Optional" next to the label. */
  optional?: boolean;
  className?: string;
  /** One control. It finds its label by itself. */
  children: ReactNode;
}

/** A labelled control in a form. In settings use `SettingRow`. */
export function Field({ label, help, error, optional, className, children }: FieldProps) {
  const ids = useFieldIds(Boolean(help), Boolean(error));
  return (
    <div className={cn("flex min-w-0 flex-col gap-1.5", className)}>
      <div className="flex items-baseline justify-between gap-3">
        <label id={ids.labelId} htmlFor={ids.id} className="font-medium text-ink">
          {label}
        </label>
        {optional && <span className="text-ink-3 text-xs">{t("Optional")}</span>}
      </div>
      <FieldProvider ids={ids}>{children}</FieldProvider>
      {error && (
        <p id={ids.errorId} role="alert" className="flex items-start gap-1.5 text-danger text-xs">
          <CircleAlert className="mt-0.5 size-3.5 shrink-0" aria-hidden />
          {error}
        </p>
      )}
      {help && (
        <div id={ids.helpId} className="text-ink-3 text-xs">
          {help}
        </div>
      )}
    </div>
  );
}
