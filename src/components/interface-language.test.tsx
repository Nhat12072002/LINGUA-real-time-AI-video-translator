import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setWords } from "@/i18n";
import { updateSection } from "@/stores/settings";
import { startApp } from "@/test/app";
import { defaultSettings } from "@/test/backend";
import type { Settings } from "@/types";
import { InterfaceLanguageSelect, LanguageOffer } from "./interface-language";

beforeEach(() => localStorage.clear());
afterEach(() => act(() => setWords("en", {})));

function start(change: (settings: Settings) => void = () => {}) {
  const settings = defaultSettings();
  settings.general.setupDone = true;
  change(settings);
  return startApp({ state: { settings } });
}

describe("the choice of the language", () => {
  it("lists every language by its own name and finds it by the English one", async () => {
    const backend = await start();
    const user = userEvent.setup();
    render(<InterfaceLanguageSelect label="Display language" />);
    const select = screen.getByRole("combobox", { name: /Display language/ });
    expect(select).toHaveTextContent("Like Windows");

    await user.click(select);
    const list = within(screen.getByRole("listbox"));
    expect(list.getAllByRole("option")).toHaveLength(17);
    await user.keyboard("vietnam");
    expect(list.getAllByRole("option")).toHaveLength(1);
    await user.click(list.getByRole("option", { name: /Tiếng Việt/ }));
    expect(select).toHaveTextContent("Tiếng Việt");
    await waitFor(() => expect(backend.argsOf("update_settings")).toHaveLength(1));
    expect(backend.argsOf("update_settings")[0]).toMatchObject({ patch: { general: { interfaceLanguage: "vi" } } });
  });

  it("goes back to the language of Windows", async () => {
    const backend = await start(({ general }) => (general.interfaceLanguage = "ja"));
    const user = userEvent.setup();
    render(<InterfaceLanguageSelect label="Display language" />);
    await user.click(screen.getByRole("combobox"));
    await user.click(screen.getByRole("option", { name: /Like Windows/ }));
    await waitFor(() =>
      expect(backend.argsOf("update_settings")[0]).toMatchObject({ patch: { general: { interfaceLanguage: null } } }),
    );
  });

  it("names the language on screen where nothing else explains the choice", async () => {
    await start();
    render(<InterfaceLanguageSelect concrete label="Display language" />);
    expect(screen.getByRole("combobox")).toHaveTextContent("English");
    await userEvent.click(screen.getByRole("combobox"));
    expect(screen.queryByRole("option", { name: /Like Windows/ })).toBeNull();
  });

  it("tells when the new language appears, and only then", async () => {
    await start();
    const onShown = vi.fn();
    const user = userEvent.setup();
    render(<InterfaceLanguageSelect label="Display language" onShown={onShown} />);
    // English is on screen already.
    await user.click(screen.getByRole("combobox"));
    await user.click(screen.getByRole("option", { name: "English" }));
    act(() => setWords("de", {}));
    expect(onShown).not.toHaveBeenCalled();

    await user.click(screen.getByRole("combobox"));
    await user.click(screen.getByRole("option", { name: /Tiếng Việt/ }));
    expect(onShown).not.toHaveBeenCalled();
    act(() => setWords("vi", {}));
    act(() => setWords("de", {}));
    expect(onShown).toHaveBeenCalledTimes(1);
  });
});

describe("the offer of the language that the user reads", () => {
  it("speaks that language and changes to it", async () => {
    const backend = await start(({ translation }) => (translation.targetLanguage = "vi"));
    render(<LanguageOffer />);
    expect(screen.getByText("LINGUA đã có tiếng Việt.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Dùng tiếng Việt" }));
    expect(screen.queryByText("LINGUA đã có tiếng Việt.")).toBeNull();
    await waitFor(() =>
      expect(backend.argsOf("update_settings")[0]).toMatchObject({ patch: { general: { interfaceLanguage: "vi" } } }),
    );
  });

  it("does not come back after a no", async () => {
    await start(({ translation }) => (translation.targetLanguage = "vi"));
    const { unmount } = render(<LanguageOffer />);
    await userEvent.click(screen.getByRole("button", { name: "No, thanks" }));
    expect(screen.queryByText("LINGUA đã có tiếng Việt.")).toBeNull();
    unmount();
    render(<LanguageOffer />);
    expect(screen.queryByText("LINGUA đã có tiếng Việt.")).toBeNull();

    // Another language is another question, and the first answer still counts after it.
    await act(() => updateSection("translation", { targetLanguage: "de" }));
    await userEvent.click(screen.getByRole("button", { name: "No, thanks" }));
    await act(() => updateSection("translation", { targetLanguage: "vi" }));
    expect(screen.queryByRole("button", { name: "No, thanks" })).toBeNull();
  });

  it.each<[string, (settings: Settings) => void]>([
    ["the language was chosen already", ({ general, translation }) => {
      general.interfaceLanguage = "en";
      translation.targetLanguage = "vi";
    }],
    ["LINGUA shows that language", ({ translation }) => void (translation.targetLanguage = "en")],
    ["LINGUA does not speak that language", ({ translation }) => void (translation.targetLanguage = "nl")],
  ])("stays away when %s", async (_, change) => {
    await start(change);
    const { container } = render(<LanguageOffer />);
    expect(container).toBeEmptyDOMElement();
  });
});
