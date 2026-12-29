import { act, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { allLanguages } from "@/test/backend";
import {
  interfaceLanguage,
  msg,
  onLanguage,
  plural,
  rich,
  sentences,
  setWords,
  t,
  tr,
  useInterfaceLanguage,
} from ".";
import { fromBackend, setBackendTexts } from "./backend";
import { chosenLanguage, INTERFACE_LANGUAGES, matchLanguage } from "./languages";
import { inSentence, nameLanguages, translateName } from "./names";

afterEach(() => setWords("en", {}));

describe("the texts", () => {
  it("are English without a translation, and leave out the note for translators", () => {
    expect(t("Open")).toBe("Open");
    expect(t("Open##the lid")).toBe("Open");
    expect(t("Delete {title}?", { title: "My film" })).toBe("Delete My film?");
  });

  it("follow the language", () => {
    setWords("vi", { Open: "Mở", "Open##the lid": "Mở nắp", "Delete {title}?": "Xoá {title}?" });
    expect(t("Open")).toBe("Mở");
    expect(t("Open##the lid")).toBe("Mở nắp");
    expect(t("Delete {title}?", { title: "Phim" })).toBe("Xoá Phim?");
    expect(tr(msg("Delete {title}?"), { title: "Phim" })).toBe("Xoá Phim?");
    expect(t("Not translated yet")).toBe("Not translated yet");
    expect(document.documentElement.lang).toBe("vi");
  });

  it("do not take braces in a value for a placeholder", () => {
    expect(t("Delete {title}?", { title: "{title}" })).toBe("Delete {title}?");
    expect(t("{a} and {b}", { a: "{b}", b: "x" })).toBe("{b} and x");
  });

  it("have the plural forms of the language", () => {
    const lines = (count: number) => plural(count, "{count} line", "{count} lines");
    expect([lines(1), lines(2), lines(1234)]).toEqual(["1 line", "2 lines", "1,234 lines"]);
    setWords("ru", { "{count} lines": { one: "{count} строка", few: "{count} строки", many: "{count} строк", other: "{count} строки" } });
    expect([1, 3, 5, 21, 1.5].map(lines)).toEqual(["1 строка", "3 строки", "5 строк", "21 строка", "1,5 строки"]);
    setWords("vi", { "{count} lines": "{count} dòng" });
    expect([lines(1), lines(2)]).toEqual(["1 dòng", "2 dòng"]);
  });

  it("stand behind each other the way the language does it", () => {
    expect(sentences("No internet.", null, false, "Try again.")).toBe("No internet. Try again.");
    setWords("ja", {});
    expect(sentences("接続がありません。", "もう一度お試しください。")).toBe("接続がありません。もう一度お試しください。");
    setWords("ko", {});
    expect(sentences("연결이 없습니다.", "다시 시도하세요.")).toBe("연결이 없습니다. 다시 시도하세요.");
  });

  it("take elements into a sentence, in the order of the language", () => {
    const Line = () => <p>{rich("Press {keys} to {goal}.", { keys: <kbd>Esc</kbd>, goal: <b>stop</b> })}</p>;
    const { rerender, container } = render(<Line />);
    expect(container).toHaveTextContent("Press Esc to stop.");
    setWords("ja", { "Press {keys} to {goal}.": "{goal}するには{keys}を押します。" });
    rerender(<Line key="ja" />);
    expect(container).toHaveTextContent("stopするにはEscを押します。");
    expect(screen.getByText("Esc").tagName).toBe("KBD");
  });
});

it("draws a root again when the language changes", () => {
  const Root = () => <p key={useInterfaceLanguage()}>{t("Open")}</p>;
  render(<Root />);
  act(() => setWords("vi", { Open: "Mở" }));
  expect(screen.getByText("Mở")).toBeInTheDocument();
});

it("tells who wants to know about another language, until they stop", () => {
  const listener = vi.fn();
  const stop = onLanguage(listener);
  setWords("de", {});
  stop();
  setWords("fr", {});
  expect(listener).toHaveBeenCalledTimes(1);
  expect(interfaceLanguage()).toBe("fr");
});

describe("the language of Windows", () => {
  it.each([
    [["vi-VN", "en-US"], "vi"],
    [["zh-CN"], "zh-Hans"],
    [["zh-TW"], "zh-Hant"],
    [["zh-HK"], "zh-Hant"],
    [["pt-PT"], "pt"],
    [["nl-NL", "de-DE"], "de"],
    [["nl-NL"], "en"],
    [["not a language"], "en"],
    [[], "en"],
  ])("%j is shown as %s", (tags, expected) => expect(matchLanguage(tags)).toBe(expected));

  it("counts only when nothing else is chosen", () => {
    vi.spyOn(navigator, "languages", "get").mockReturnValue(["fr-FR"]);
    expect(chosenLanguage("vi")).toBe("vi");
    expect(chosenLanguage(null)).toBe("fr");
    // A newer version may have known it.
    expect(chosenLanguage("eo")).toBe("fr");
  });
});

describe("the names of languages", () => {
  it("are those of the backend in English", () => {
    expect(nameLanguages(allLanguages())).toEqual(allLanguages());
  });

  it("begin with a capital letter in a list and with a small one in a sentence", () => {
    nameLanguages(allLanguages());
    setWords("fr", {});
    const french = Object.fromEntries(nameLanguages().map(({ code, name }) => [code, name]));
    expect(french.vi).toBe("Vietnamien");
    expect(inSentence(french.vi ?? "")).toBe("vietnamien");
    expect(translateName("Vietnamese")).toBe("vietnamien");
    setWords("de", {});
    expect(translateName("Vietnamese")).toBe("Vietnamesisch");
    expect(translateName("Something else")).toBeUndefined();
  });

  it.each(INTERFACE_LANGUAGES.map(({ code }) => code))("are all known in %s", (code) => {
    setWords(code, {});
    const names = nameLanguages(allLanguages());
    const english = allLanguages();
    // A few names are the same everywhere, such as "Hindi" or "Urdu".
    const same = names.filter(({ name }, index) => name === english[index]?.name).length;
    expect(same).toBeLessThan(code === "en" ? Infinity : 20);
  });
});

describe("the sentences of the backend", () => {
  const keys = ["Try again.", "{name} needs a key.", "{name} did not answer: {problem}", "{name}: {problem}", "This model does not know {language}."];
  const words = {
    "Try again.": "Hãy thử lại.",
    "{name} needs a key.": "{name} cần có khoá.",
    "{name} did not answer: {problem}": "{name} không trả lời: {problem}",
    "{name}: {problem}": "{name}: {problem}",
    "This model does not know {language}.": "Mô hình này không biết {language}.",
  };

  it("stay as they are in English", () => {
    expect(fromBackend("DeepL needs a key.")).toBe("DeepL needs a key.");
    expect(fromBackend(null)).toBeNull();
  });

  it("are translated with everything that was put into them", () => {
    nameLanguages(allLanguages());
    setBackendTexts(keys, words);
    setWords("vi", words);
    expect(fromBackend("Try again.")).toBe("Hãy thử lại.");
    expect(fromBackend("DeepL needs a key.")).toBe("DeepL cần có khoá.");
    expect(fromBackend("DeepL did not answer: Try again.")).toBe("DeepL không trả lời: Hãy thử lại.");
    expect(fromBackend("This model does not know Vietnamese.")).toBe("Mô hình này không biết tiếng Việt.");
    expect(fromBackend("A sentence that nobody knows.")).toBe("A sentence that nobody knows.");
  });

  it("are translated when a message and its hint arrive in one text", () => {
    nameLanguages(allLanguages());
    setBackendTexts(keys, words);
    setWords("vi", words);
    expect(fromBackend("DeepL needs a key. Try again.")).toBe("DeepL cần có khoá. Hãy thử lại.");
    // The answer of a server is in no list. The hint behind it is.
    expect(fromBackend("Quota exceeded. See the docs. Try again.")).toBe("Quota exceeded. See the docs. Hãy thử lại.");
    expect(fromBackend("DeepL did not answer: Quota exceeded. Try again.")).toBe(
      "DeepL không trả lời: Quota exceeded. Hãy thử lại.",
    );
  });
});
