import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it, vi } from "vitest";
import { tr } from "@/i18n";
import { getBackend } from "@/stores/backend";
import { settingsSaved } from "@/stores/settings";
import { disconnect } from "@/stores/start";
import { exampleStatus, startApp } from "@/test/app";
import { allLanguages, defaultSettings } from "@/test/backend";
import { LanguagePair } from "./language-pair";
import { AUTO_DETECT, LanguageSelect } from "./language-select";
import { TooltipProvider } from "./ui/tooltip";

afterEach(disconnect);

const CODES = ["vi", "en", "zh-Hans", "zh-Hant", "ja", "ko", "fr", "de", "es"];
const autoDetect = { label: tr(AUTO_DETECT.label), detail: tr(AUTO_DETECT.detail) };

async function open(props: Partial<Parameters<typeof LanguageSelect>[0]> = {}) {
  const settings = defaultSettings();
  Object.assign(settings.general, { favoriteLanguages: ["ko"], recentLanguages: ["ja", "ko"], setupDone: true });
  // A short list, because jsdom needs long for hundreds of elements.
  const languages = allLanguages().filter((language) => CODES.includes(language.code));
  await startApp({ state: { settings, languages } });
  const onChange = vi.fn();
  render(<LanguageSelect label="Language" value="vi" onChange={onChange} {...props} />);
  await userEvent.click(screen.getByRole("combobox", { name: "Language" }));
  return onChange;
}

const codes = () => screen.getAllByRole("option").map((option) => option.getAttribute("data-value"));

it("puts auto detect, favourites and recent languages first, each language once", async () => {
  await open({ none: autoDetect });
  expect(codes().slice(0, 4)).toEqual(["none", "ko", "ja", "vi"]);
  expect(new Set(codes()).size).toBe(codes().length);
});

it.each([
  ["tieng viet", "vi"],
  ["Tiếng Việt", "vi"],
  ["germ", "de"],
  ["espanol", "es"],
  ["traditional", "zh-Hant"],
  ["日本", "ja"],
])("finds a language with %s", async (query, code) => {
  await open();
  await userEvent.paste(query);
  expect(codes()).toEqual([code]);
});

it("remembers the choice as recent", async () => {
  const onChange = await open();
  await userEvent.keyboard("fren{Enter}");
  expect(onChange).toHaveBeenCalledExactlyOnceWith("fr");
  await act(settingsSaved);
  expect(getBackend().settings.general.recentLanguages).toEqual(["fr", "ja", "ko"]);
});

it("answers null for auto detect", async () => {
  const onChange = await open({ none: autoDetect });
  await userEvent.keyboard("auto{Enter}");
  expect(onChange).toHaveBeenCalledExactlyOnceWith(null);
});

it("toggles a favourite with the star and with Ctrl+D, without choosing the language", async () => {
  const onChange = await open();
  await userEvent.click(screen.getByRole("button", { name: "Add French to favourites" }));
  expect(getBackend().settings.general.favoriteLanguages).toEqual(["ko", "fr"]);
  await userEvent.type(screen.getByPlaceholderText("Search languages"), "korean{Control>}d{/Control}");
  await act(settingsSaved);
  expect(getBackend().settings.general.favoriteLanguages).toEqual(["fr"]);
  expect(onChange).not.toHaveBeenCalled();
});

it("does not let the user choose an unsupported language", async () => {
  const onChange = await open({ supported: ["vi", "en"] });
  await userEvent.click(screen.getByRole("option", { name: /French/ }));
  expect(onChange).not.toHaveBeenCalled();
});

it("swaps the languages in one save", async () => {
  const settings = defaultSettings();
  settings.recognition.sourceLanguage = "en";
  const backend = await startApp({ state: { settings } });
  render(<LanguagePair />, { wrapper: TooltipProvider });
  await userEvent.click(screen.getByRole("button", { name: "Swap languages" }));
  await act(settingsSaved);
  expect(getBackend().settings.recognition.sourceLanguage).toBe("vi");
  expect(getBackend().settings.translation.targetLanguage).toBe("en");
  expect(backend.argsOf("update_settings")).toHaveLength(1);
});

it("swaps with auto detect only after a language was heard", async () => {
  await startApp();
  const view = render(<LanguagePair />, { wrapper: TooltipProvider });
  expect(screen.getByRole("button", { name: /Choose two different/ })).toHaveAttribute("aria-disabled", "true");
  view.unmount();
  await startApp({ state: { status: exampleStatus("listening", { detectedLanguage: "en" }) } });
  render(<LanguagePair />, { wrapper: TooltipProvider });
  expect(screen.getByRole("button", { name: "Swap languages" })).toBeEnabled();
});
