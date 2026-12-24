import { render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { defaultSettings } from "@/test/backend";
import type { SubtitleSettings } from "@/types";
import { type SubtitleLine, SubtitleView } from "./SubtitleView";

const settingsWith = (change: Partial<SubtitleSettings> = {}) => ({ ...defaultSettings().subtitles, ...change });

function line(id: string, change: Partial<SubtitleLine> = {}): SubtitleLine {
  return {
    id,
    speaker: "Anna",
    translation: { text: "Xin chào", language: "vi" },
    original: { text: "Hello", language: "en" },
    missing: null,
    speaking: false,
    writing: false,
    ...change,
  };
}

const waiting = (id: string, text: string, speaking = false) =>
  line(id, { translation: null, original: { text, language: "en" }, missing: "waiting", speaking });

function draw(lines: SubtitleLine[], change: Partial<SubtitleSettings> = {}, scale?: number) {
  const view = render(<SubtitleView lines={lines} settings={settingsWith(change)} scale={scale} />);
  const root = view.container.firstElementChild as HTMLElement;
  return { ...view, root, texts: () => [...root.querySelectorAll("[data-text]")].map((text) => text.textContent) };
}

describe("the settings", () => {
  it("draws every appearance setting", () => {
    const { root } = draw([line("a")], {
      fontFamily: "Segoe UI",
      fontSize: 40,
      fontWeight: 800,
      textColor: "#FFEE00",
      originalColor: "#00FFEE",
      outlineColor: "#112233",
      outlineWidth: 3,
      backgroundColor: "#445566",
      backgroundOpacity: 0.25,
      align: "right",
      maxWidth: 70,
    });
    expect(root.style.fontFamily).toMatch(/^"?Segoe UI/);
    expect(root.style.fontWeight).toBe("800");
    expect(root.dataset.align).toBe("right");
    const variables = {
      "--font-size": "40px",
      "--text-color": "#FFEE00",
      "--original-color": "#00FFEE",
      "--outline-color": "#112233",
      "--outline": "3px",
      "--background-color": "#445566",
      "--background-opacity": "0.25",
      "--max-width": "70%",
    };
    for (const [name, value] of Object.entries(variables)) expect(root.style.getPropertyValue(name)).toBe(value);
  });

  it("scales letters and outline for a small preview", () => {
    const { root } = draw([line("a")], { fontSize: 40, outlineWidth: 2 }, 0.5);
    expect(root.style.getPropertyValue("--font-size")).toBe("20px");
    expect(root.style.getPropertyValue("--outline")).toBe("1px");
  });

  it("puts the wanted text on top", () => {
    expect(draw([line("a")], { translationFirst: true }).texts()).toEqual(["Xin chào", "Hello"]);
    expect(draw([line("a")], { translationFirst: false }).texts()).toEqual(["Hello", "Xin chào"]);
  });

  it("shows the speaker once per line, and only when wanted", () => {
    expect(draw([line("a")], { showSpeakers: false }).queryByText("Anna")).toBeNull();
    for (const translationFirst of [true, false]) {
      const { root, unmount } = draw([line("a"), waiting("b", "And")], { showSpeakers: true, translationFirst });
      expect(root.querySelectorAll(".subtitles-speaker")).toHaveLength(2);
      unmount();
    }
  });
});

describe("the texts", () => {
  it("knows the direction and the language of each text", () => {
    const { root } = draw([
      line("a", { translation: { text: "OK، مرحبا", language: "ar" }, original: { text: "Hi", language: null } }),
    ]);
    const [arabic, unknown] = root.querySelectorAll<HTMLElement>("[data-text]");
    expect([arabic?.dir, arabic?.lang]).toEqual(["rtl", "ar"]);
    expect([unknown?.dir, unknown?.lang]).toEqual(["auto", ""]);
  });

  it("says that a translation is not available", () => {
    const { getByText, queryByText, rerender } = draw([line("a", { translation: null, missing: "unavailable" })]);
    expect(getByText("Translation unavailable")).toBeInTheDocument();
    rerender(<SubtitleView lines={[line("a")]} settings={settingsWith()} />);
    expect(queryByText("Translation unavailable")).toBeNull();
  });

  it("leaves the rows alone when a translation that grew word by word is complete", () => {
    const { root, rerender } = draw([line("a", { writing: true })]);
    const slot = () => root.querySelector("[data-role=translation]");
    expect(slot()).toHaveAttribute("data-writing");
    rerender(<SubtitleView lines={[line("a"), line("b")]} settings={settingsWith()} />);
    expect(slot()).not.toHaveAttribute("data-writing");
    expect(slot()).toHaveAttribute("data-steady");
    expect(root.querySelector("[data-line=b] [data-steady]")).toBeNull();
  });

  it("leaves the rows of the original alone when somebody has finished speaking it", () => {
    const { root, rerender } = draw([waiting("a", "Hello and", true)]);
    const steady = () => [...root.querySelectorAll<HTMLElement>("[data-steady]")].map((slot) => slot.dataset.role);
    expect(steady()).toEqual(["original"]);
    // The translation arrives as a whole, so its rows may be balanced.
    rerender(<SubtitleView lines={[line("a")]} settings={settingsWith()} />);
    expect(steady()).toEqual(["original"]);
  });

  it("keeps the size of the original when the translation arrives", () => {
    const { root, rerender } = draw([waiting("a", "Hello")]);
    const small = () => root.querySelector('[data-role="original"]')?.hasAttribute("data-small");
    expect(small()).toBe(true);
    rerender(<SubtitleView lines={[line("a")]} settings={settingsWith()} />);
    expect(small()).toBe(true);
  });
});

/** jsdom has no layout. Here a row holds 20 letters and is 10 high, and nothing else needs space. */
describe("when there is not enough room", () => {
  let height = 0;

  function rowsOf(text: string) {
    const rows = [""];
    for (const word of text.split(" ")) {
      const longer = `${rows.at(-1)} ${word}`.trim();
      if (longer.length > 20) rows.push(word);
      else rows[rows.length - 1] = longer;
    }
    return rows.length;
  }

  function heightOf(element: HTMLElement): number {
    if (element.hidden) return 0;
    if (element.dataset.text !== undefined) return rowsOf(element.textContent) * 10;
    if (element.dataset.role === undefined && element.dataset.line === undefined) return 0;
    const content = [...element.children].reduce((sum, child) => sum + heightOf(child as HTMLElement), 0);
    if (element.dataset.role !== "translation") return content;
    const reserved = element.closest<HTMLElement>("[data-line]")?.style.getPropertyValue("--reserved");
    return Math.max(content, Number(reserved) * 10);
  }

  beforeEach(() => {
    vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockImplementation(() => height);
    vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockImplementation(function (this: HTMLElement) {
      return heightOf(this);
    });
    const style = window.getComputedStyle.bind(window);
    vi.spyOn(window, "getComputedStyle").mockImplementation((element) =>
      Object.assign(style(element), { lineHeight: "10px" }),
    );
  });
  afterEach(() => vi.restoreAllMocks());

  const visible = (root: HTMLElement) =>
    [...root.querySelectorAll<HTMLElement>("[data-line]")].filter((item) => !item.hidden).map((i) => i.dataset.line);

  it("shows all lines that fit", () => {
    height = 40;
    expect(visible(draw([line("a"), line("b")]).root)).toEqual(["a", "b"]);
  });

  it("gives up the oldest line first", () => {
    height = 39;
    expect(visible(draw([line("a"), line("b")]).root)).toEqual(["b"]);
  });

  it("lets a new original wait until the translation before it was read", () => {
    height = 39;
    expect(visible(draw([line("a"), waiting("b", "And then", true)]).root)).toEqual(["a", "b"]);
    expect(visible(draw([line("a"), line("b", { writing: true, original: null })]).root)).toEqual(["a", "b"]);
    height = 29;
    expect(visible(draw([line("a"), waiting("b", "And then", true)]).root)).toEqual(["a"]);
    expect(visible(draw([line("a"), line("b", { writing: true })]).root)).toEqual(["a"]);
    expect(visible(draw([line("a"), line("b")]).root)).toEqual(["b"]);
  });

  it("does not bring a line back when the next one gets shorter", () => {
    height = 25;
    const spoken = (text: string) =>
      line("b", { translation: null, original: { text, language: "en" }, speaking: true });
    const { root, rerender } = draw([line("a"), spoken("twelve letters and more")]);
    expect(visible(root)).toEqual(["b"]);
    rerender(<SubtitleView lines={[line("a"), spoken("a")]} settings={settingsWith()} />);
    expect(visible(root)).toEqual(["b"]);
  });

  it("keeps the space of the translation while a line waits for it", () => {
    height = 100;
    const { root, rerender } = draw([waiting("a", "Hello")]);
    const full = heightOf(root.querySelector("[data-line]") as HTMLElement);
    rerender(<SubtitleView lines={[line("a")]} settings={settingsWith()} />);
    expect(heightOf(root.querySelector("[data-line]") as HTMLElement)).toBe(full);
  });

  it("limits the rows and shows the end of a text that is too long", () => {
    height = 100;
    const text = Array.from({ length: 30 }, (_, index) => `word${index}`).join(" ");
    const long = line("a", { translation: { text, language: "en" }, original: null });
    for (const maxLines of [1, 2, 4]) {
      const { texts, unmount } = draw([long], { maxLines });
      expect(texts()[0]).toMatch(/^…\s.*word29$/);
      expect(rowsOf(texts()[0] ?? "")).toBe(maxLines);
      unmount();
    }
  });

  it("uses fewer rows in a very low window", () => {
    height = 20;
    const text = "one two three four five six seven";
    const { root, texts } = draw([
      line("a", { translation: { text, language: "en" }, original: { text, language: "en" } }),
    ]);
    expect(texts().map((item) => rowsOf(item ?? ""))).toEqual([1, 1]);
    expect(visible(root)).toEqual(["a"]);
  });
});
