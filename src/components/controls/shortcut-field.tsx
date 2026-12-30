import { RotateCcw, X } from "lucide-react";
import { type KeyboardEvent, useEffect, useState } from "react";
import { IconButton } from "@/components/ui/button";
import { useFieldProps } from "@/components/ui/field";
import { controlLook } from "@/components/ui/input";
import { Kbd } from "@/components/ui/kbd";
import { SettingRow } from "@/components/ui/panel";
import { Spinner } from "@/components/ui/spinner";
import { sentences, t, tr } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { cn } from "@/lib/cn";
import { ipc, toAppError } from "@/lib/ipc";
import { getBackend } from "@/stores/backend";
import { receiveSettings, settingsSaved, useSettings } from "@/stores/settings";
import type { ShortcutAction } from "@/types";
import {
  DEFAULT_SHORTCUTS,
  heldModifiers,
  keysOf,
  readKeys,
  SHORTCUT_ACTIONS,
  SHORTCUT_TEXTS,
  usedBy,
  withKeys,
} from "./shortcuts";

/** Saves without the usual toast, because the field itself shows what went wrong. */
async function saveKeys(action: ShortcutAction, keys: string): Promise<string | null> {
  try {
    await settingsSaved();
    receiveSettings(await ipc.updateSettings({ shortcuts: withKeys(getBackend().settings.shortcuts, action, keys) }));
    return null;
  } catch (problem) {
    const { message, hint } = toAppError(problem);
    return sentences(fromBackend(message), fromBackend(hint));
  }
}

/** One shortcut: click it and press the new keys. */
export function ShortcutRow({ action }: { action: ShortcutAction }) {
  const shortcuts = useSettings((settings) => settings.shortcuts);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const keys = keysOf(shortcuts, action);
  const { label, description } = SHORTCUT_TEXTS[action];

  /** Resolves to false when the user has to try other keys. */
  const change = async (next: string): Promise<boolean> => {
    const other = next && usedBy(shortcuts, action, next);
    if (other) {
      const shortcut = tr(SHORTCUT_TEXTS[other].label);
      setError(t("{keys} already belongs to “{shortcut}”.", { keys: next, shortcut }));
      return false;
    }
    setSaving(true);
    const problem = next === keys ? null : await saveKeys(action, next);
    setSaving(false);
    setError(problem);
    return problem === null;
  };

  return (
    <SettingRow label={tr(label)} description={tr(description)} error={error}>
      <div className="flex items-center gap-1">
        <ShortcutField keys={keys} saving={saving} onChange={change} onProblem={setError} />
        <IconButton
          icon={RotateCcw}
          size="sm"
          label={
            keys === DEFAULT_SHORTCUTS[action]
              ? t("This is the default")
              : t("Reset to {keys}", { keys: DEFAULT_SHORTCUTS[action] })
          }
          disabled={saving || keys === DEFAULT_SHORTCUTS[action]}
          onClick={() => void change(DEFAULT_SHORTCUTS[action])}
        />
        <IconButton
          icon={X}
          size="sm"
          label={keys ? t("Switch this shortcut off") : t("This shortcut is off")}
          disabled={saving || !keys}
          onClick={() => void change("")}
        />
      </div>
    </SettingRow>
  );
}

interface FieldProps {
  keys: string;
  saving: boolean;
  onChange: (keys: string) => Promise<boolean>;
  onProblem: (problem: string | null) => void;
}

function ShortcutField({ keys, saving, onChange, onProblem }: FieldProps) {
  const field = useFieldProps({ showsValue: true });
  // The modifiers that are held down while recording, `null` otherwise.
  const [held, setHeld] = useState<string[] | null>(null);
  const recording = held !== null;
  useEffect(() => {
    if (!recording) return;
    const pause = (paused: boolean) => void ipc.pauseShortcuts(paused).catch(() => undefined);
    pause(true);
    return () => pause(false);
  }, [recording]);

  const stop = () => setHeld(null);

  const onKeyDown = (event: KeyboardEvent) => {
    if (!recording || saving) return;
    const plain = !event.ctrlKey && !event.altKey && !event.metaKey;
    // The keyboard must be able to leave the field.
    if (plain && event.key === "Tab") return stop();
    // Neither the button nor the application may react to the keys that are recorded.
    event.preventDefault();
    event.stopPropagation();
    if (event.repeat) return;
    if (plain && event.key === "Escape") {
      onProblem(null);
      return stop();
    }
    const reading = readKeys(event);
    if (reading.type === "incomplete") return setHeld(heldModifiers(event));
    if (reading.type === "refused") return onProblem(reading.reason);
    // A field that lost the focus meanwhile must not start to record again.
    void onChange(reading.keys).then((done) => setHeld((now) => (done || now === null ? null : [])));
  };

  const onKeyUp = (event: KeyboardEvent) => {
    if (!recording) return;
    // The space bar presses a button when it is released.
    event.preventDefault();
    if (!saving) setHeld(heldModifiers(event));
  };

  return (
    <button
      type="button"
      {...field}
      aria-pressed={recording}
      onClick={() => {
        if (saving) return;
        onProblem(null);
        setHeld(recording ? null : []);
      }}
      onKeyDown={onKeyDown}
      onKeyUp={onKeyUp}
      onBlur={stop}
      className={cn(
        controlLook,
        "flex h-8.5 w-44 items-center justify-center gap-2 rounded-md px-3 text-sm",
        recording && "border-accent bg-accent/8 aria-invalid:border-accent",
      )}
    >
      {saving && <Spinner label={t("Saving")} />}
      {!saving && recording && (
        <>
          {held.length > 0 && <Kbd keys={held.join("+")} />}
          <span className="text-accent text-xs">{held.length > 0 ? t("+ a key") : t("Press the keys")}</span>
        </>
      )}
      {!saving && !recording && keys && <Kbd keys={keys} />}
      {!saving && !recording && !keys && <span className="text-ink-3">{t("Off##a shortcut")}</span>}
    </button>
  );
}

/** All shortcuts, one row each. */
export const ShortcutRows = () => SHORTCUT_ACTIONS.map((action) => <ShortcutRow key={action} action={action} />);
