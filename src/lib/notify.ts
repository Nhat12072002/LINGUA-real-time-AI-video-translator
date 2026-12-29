/** Toasts. Every error that is not shown in place goes through `showError`. */
import { toast } from "sonner";
import { t } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { toAppError } from "@/lib/ipc";
import { appStore } from "@/stores/backend";
import { navigate, type Route, type SettingsSection } from "@/stores/router";
import type { AppError, ErrorCode, Notice } from "@/types";

export interface NoticeAction {
  label: string;
  onClick: () => void;
}

const open = (label: string, route: Route): NoticeAction => ({ label, onClick: () => navigate(route) });

/**
 * The settings section where the provider of the failed job is chosen. An error does not say which job
 * failed, but its text names the connection. A provider without a job is found in the general list.
 */
function providerSection(text: string): SettingsSection {
  const { backend } = appStore.getState();
  if (!backend) return "general";
  const { settings, connections, setup } = backend;
  const { translatedSubtitles, voice } = settings.features;
  const ownVoice = settings.dubbing.voices[settings.translation.targetLanguage]?.connectionId;
  const jobs = [
    { section: "recognition", needed: true, used: [settings.recognition.service.connectionId] },
    { section: "translation", needed: translatedSubtitles || voice, used: [settings.translation.service.connectionId] },
    // A chosen voice speaks through its own provider.
    { section: "speech", needed: voice, used: [ownVoice ?? settings.dubbing.service.connectionId] },
  ] as const;
  const needed = jobs.filter((job) => job.needed);

  const reported = needed.find(({ section }) => {
    const problem = setup.status?.[section].problem;
    return problem && text.includes(problem.message);
  });
  if (reported) return reported.section;

  const named = connections
    .filter(({ name }) => text.includes(name))
    // "OpenAI" is also a part of "OpenAI at work".
    .toSorted((a, b) => b.name.length - a.name.length)[0];
  const suspects = named ? [named] : connections.filter(({ builtin }) => !builtin);
  return needed.find(({ used }) => suspects.some(({ id }) => used.includes(id)))?.section ?? "general";
}

/** The place where the user can solve a problem, when there is one. `text` is what the error says. */
export function solutionFor(code: ErrorCode | null, text = ""): NoticeAction | undefined {
  switch (code) {
    case "missing_api_key":
    case "invalid_api_key":
    case "quota_exceeded":
      return {
        label: t("Check providers"),
        onClick: () => navigate({ page: "settings", section: providerSection(text) }),
      };
    case "provider_not_configured":
    case "model_not_installed":
      return open(t("Open setup"), { page: "setup" });
    case "no_audio_device":
    case "audio_device_lost":
    case "application_not_found":
    case "capture_blocked":
      return open(t("Audio settings"), { page: "settings", section: "audio" });
    case "shortcut_unavailable":
      return open(t("Change shortcut"), { page: "settings", section: "shortcuts" });
    default:
      return undefined;
  }
}

const READ_MS = { info: 5000, success: 4000, warning: 8000, error: 10_000 };
/** Slow readers need this long for one character. */
const CHARACTER_MS = 65;

/** `title` and `message` are the texts of the backend, or translated already. */
export function showNotice(
  { level, title, message, code }: Notice,
  action = solutionFor(code, `${title} ${message ?? ""}`),
) {
  // One toast per problem. The same failure for ten lines in a row must not fill the screen.
  const id = code ?? `${level}:${title}`;
  const duration = Math.max(READ_MS[level], CHARACTER_MS * (title.length + (message?.length ?? 0)));
  return toast[level](fromBackend(title), { id, description: fromBackend(message) ?? undefined, duration, action });
}

/** Takes a toast away that is not true any more. `showNotice` returns its id. */
export const closeNotice = (id: ReturnType<typeof showNotice>) => void toast.dismiss(id);

export const showSuccess = (title: string, message: string | null = null) =>
  showNotice({ level: "success", title, message, code: null });

/** Shows an error with its hint. Without `action`, a button leads to the place that solves the problem, if any. */
export function showError(error: unknown, action?: NoticeAction): AppError {
  const known = toAppError(error);
  // The user cancelled it, so there is nothing to tell.
  if (known.code === "cancelled") return known;
  if (known.code === "internal") console.error(error);
  showNotice({ level: "error", title: known.message, message: known.hint, code: known.code }, action);
  return known;
}
