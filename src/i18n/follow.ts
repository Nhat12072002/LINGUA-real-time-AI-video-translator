/** Shows LINGUA in the language of the setting, and tells the parts that are not drawn by the page. */
import { ipc } from "@/lib/ipc";
import { appStore, patchBackend } from "@/stores/backend";
import { interfaceLanguage, onLanguage, t } from ".";
import { chosenLanguage } from "./languages";
import { showLanguage } from "./load";
import { nameLanguages } from "./names";

const REMEMBERED = "lingua.language";

/** Windows draws the menu beside the clock, so it needs the words. */
function translateTray() {
  const texts = {
    open: t("Open LINGUA"),
    start: t("Start translating"),
    stop: t("Stop translating"),
    subtitles: t("Show subtitles"),
    lock: t("Lock subtitles"),
    quit: t("Quit LINGUA"),
    listening: t("LINGUA is listening"),
  };
  ipc.setTrayTexts(texts).catch((error: unknown) => console.error("The menu beside the clock keeps its language.", error));
}

/** Follows the setting and Windows. Call it once and wait for it before the first render, or English flashes up. */
export async function followLanguage(): Promise<() => void> {
  // The settings arrive later. Until then the last language counts.
  let setting = localStorage.getItem(REMEMBERED);
  const follow = () => void showLanguage(chosenLanguage(setting));
  const stopSettings = appStore.subscribe(({ backend }) => {
    if (!backend || backend.settings.general.interfaceLanguage === setting) return;
    setting = backend.settings.general.interfaceLanguage;
    if (setting === null) localStorage.removeItem(REMEMBERED);
    else localStorage.setItem(REMEMBERED, setting);
    follow();
  });
  const stopLanguage = onLanguage(() => {
    patchBackend({ languages: nameLanguages() });
    translateTray();
  });
  window.addEventListener("languagechange", follow);
  await showLanguage(chosenLanguage(setting));
  // A page that is loaded again may find the menu in another language.
  if (interfaceLanguage() === "en") translateTray();
  return () => {
    stopSettings();
    stopLanguage();
    window.removeEventListener("languagechange", follow);
  };
}
