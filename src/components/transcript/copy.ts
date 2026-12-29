import { t } from "@/i18n";
import { showNotice, showSuccess } from "@/lib/notify";

/** Puts text into the clipboard and tells the user, also when that fails. */
export async function copyText(text: string, done: string) {
  try {
    await navigator.clipboard.writeText(text);
    showSuccess(done);
  } catch (error) {
    console.error(error);
    showNotice({ level: "error", title: t("The text could not be copied."), message: null, code: null });
  }
}
