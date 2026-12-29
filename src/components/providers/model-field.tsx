import { List, PenLine } from "lucide-react";
import { useState } from "react";
import { Button, IconButton } from "@/components/ui/button";
import { Combobox, type ComboboxOption } from "@/components/ui/combobox";
import { Input, type InputProps } from "@/components/ui/input";
import { t } from "@/i18n";
import type { ModelOption } from "@/types";

/** Cannot be the name of a model. */
const DEFAULT = " default";

export interface ModelInputProps {
  /** `null` stands for the default. */
  value: string | null;
  onChange: (model: string | null) => void;
  options: readonly ModelOption[];
  /** Name of the model that is used for `null`. Without it the user has to choose one. */
  defaultName?: string;
  label?: string;
  disabled?: boolean;
  /** Passes a typed name on when the field is left or with Enter. For settings, which are saved at once. */
  commitOnBlur?: boolean;
}

function NameInput({ value, onChange, commitOnBlur, ...props }: InputProps & { commitOnBlur: boolean }) {
  const [draft, setDraft] = useState(value);
  if (!commitOnBlur) return <Input value={value} onChange={onChange} {...props} />;
  const commit = () => {
    if (draft.trim() !== value) onChange(draft);
  };
  return (
    <Input
      value={draft}
      onChange={setDraft}
      onBlur={commit}
      onKeyDown={(event) => event.key === "Enter" && commit()}
      {...props}
    />
  );
}

/** A model from the list, or any name that the user types. Providers release models faster than LINGUA. */
export function ModelInput({ value, onChange, options, defaultName, label, disabled, commitOnBlur = false }: ModelInputProps) {
  const [typing, setTyping] = useState(false);

  if (typing || (options.length === 0 && defaultName === undefined)) {
    return (
      <NameInput
        commitOnBlur={commitOnBlur}
        label={label}
        value={value ?? ""}
        onChange={(text) => onChange(text.trim() || null)}
        placeholder={defaultName ? t("Default ({name})", { name: defaultName }) : t("Name of the model")}
        disabled={disabled}
        autoFocus={typing}
        // The list can arrive while somebody is typing, and must not take the field away.
        onFocus={() => setTyping(true)}
        end={
          typing && options.length > 0 ? (
            <IconButton icon={List} size="sm" label={t("Choose from the list")} onClick={() => setTyping(false)} />
          ) : undefined
        }
      />
    );
  }

  const rows: ComboboxOption[] = options.map(({ id, name, description }) => ({
    value: id,
    label: name,
    detail: description || (name === id ? undefined : id),
  }));
  if (defaultName !== undefined) rows.unshift({ value: DEFAULT, label: t("Default ({name})", { name: defaultName }) });
  if (value !== null && !options.some((option) => option.id === value)) {
    rows.push({ value, label: value, detail: t("Not in the list") });
  }
  return (
    <Combobox
      label={label}
      value={value ?? (defaultName === undefined ? null : DEFAULT)}
      options={rows}
      onChange={(next) => onChange(next === DEFAULT ? null : next)}
      placeholder={t("Choose a model")}
      searchLabel={t("Search models")}
      emptyText={t("No model in the list has this name")}
      disabled={disabled}
      footer={
        <Button variant="ghost" size="sm" icon={PenLine} className="-mx-2" onClick={() => setTyping(true)}>
          {t("Type a name")}
        </Button>
      }
    />
  );
}
