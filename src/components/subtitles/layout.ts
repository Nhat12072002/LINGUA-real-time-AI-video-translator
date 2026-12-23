/**
 * Fits the drawn lines into the view before the browser paints them. CSS alone cannot do this: it can neither
 * count rows, nor choose which line gives way, nor draw one box that hugs several rows.
 */
import { fitText } from "./fit";

const SPEED_MS = 180;
/** Translations are often longer than the original. Space that stays empty is better than a line that jumps. */
const TRANSLATION_GROWTH = 1.25;

/** What the view has to remember between two calls. */
export class LayoutMemory {
  /** The settings and the size that the rest belongs to. */
  key = "";
  /** Rows that were kept free for the translation of a line. */
  readonly reserved = new Map<string, number>();
  /** Lines that had to make room. They do not come back when a later line gets shorter again. */
  readonly gone = new Set<string>();
  /** Distance of every visible line from the lower edge. */
  offsets = new Map<string, number>();
}

export function layout(view: HTMLElement, maxRows: number, settingsKey: string, memory: LayoutMemory) {
  const lines = [...view.querySelectorAll<HTMLElement>("[data-line]")];
  const height = view.clientHeight;
  const key = `${view.clientWidth}x${height} ${settingsKey}`;
  const sameView = key === memory.key;
  if (!sameView) {
    memory.key = key;
    memory.reserved.clear();
    memory.gone.clear();
  }
  forgetOthers(lines, memory);

  for (const line of lines) {
    line.hidden = memory.gone.has(idOf(line));
    fitLine(line, maxRows, 1, memory);
  }
  const visible = () => lines.filter((line) => !line.hidden);
  const tooTall = () => visible().reduce((sum, line) => sum + line.offsetHeight, 0) > height;

  // A line without its whole translation gives way to the lines before it. Otherwise nobody would ever
  // read a translation while people keep talking, because the next original always arrives first.
  for (const line of lines.toReversed()) {
    if (!tooTall() || visible().length < 2 || !(isWaiting(line) || isWriting(line))) break;
    fitLine(line, 1, 1, memory, false);
    if (tooTall()) line.hidden = true;
  }
  for (const line of lines) {
    if (!tooTall() || visible().length < 2) break;
    if (line.hidden) continue;
    line.hidden = true;
    memory.gone.add(idOf(line));
  }
  // One line alone can still be too much for a very low window.
  const [last] = visible();
  if (last) {
    for (let rows = maxRows - 1; rows > 0 && tooTall(); rows -= 1) fitLine(last, rows, 1, memory);
    if (tooTall()) fitLine(last, 1, height / last.offsetHeight, memory);
  }

  for (const line of visible()) drawBox(line);
  moveSmoothly(visible(), memory, sameView);
}

const idOf = (line: HTMLElement) => line.dataset.line ?? "";
const isWaiting = (line: HTMLElement) => line.dataset.waiting !== undefined;
const isWriting = (line: HTMLElement) => line.querySelector("[data-writing]") !== null;

function forgetOthers(lines: HTMLElement[], memory: LayoutMemory) {
  const ids = new Set(lines.map(idOf));
  for (const id of memory.reserved.keys()) if (!ids.has(id)) memory.reserved.delete(id);
  for (const id of memory.gone) if (!ids.has(id)) memory.gone.delete(id);
}

/** `factor` makes everything smaller. It is 1 unless the window is too low for a single row. */
function fitLine(line: HTMLElement, maxRows: number, factor: number, memory: LayoutMemory, reserve = true) {
  line.style.setProperty("--factor", String(factor));
  for (const element of line.querySelectorAll<HTMLElement>("[data-text]")) {
    const isGrowing = element.closest("[data-speaking], [data-writing]") !== null;
    const show = (text: string, size: number) => {
      if (element.textContent !== text) element.textContent = text;
      element.style.setProperty("--fit", String(size));
    };
    const fitted = fitText(element.dataset.text ?? "", maxRows, isGrowing, (text, size) => {
      show(text, size);
      return Math.round(element.offsetHeight / parseFloat(getComputedStyle(element).lineHeight)) || 0;
    });
    show(fitted.text, fitted.size);
  }
  const id = idOf(line);
  if (isWaiting(line) && reserve) {
    memory.reserved.set(id, Math.max(memory.reserved.get(id) ?? 1, expectedRows(line)));
  }
  // The space stays when the translation is shorter than expected, until the next line moves everything anyway.
  const keep = reserve && (isWaiting(line) || isWriting(line) || line.nextElementSibling === null);
  line.style.setProperty("--reserved", String(keep ? Math.min(memory.reserved.get(id) ?? 0, maxRows) : 0));
}

/** How many rows the translation will probably need, judged by the length of the original. */
function expectedRows(line: HTMLElement): number {
  const original = line.querySelector<HTMLElement>("[data-text]");
  // Without a size there is nothing to measure, for example while the page is hidden.
  if (!original?.offsetWidth) return 1;
  const length = inkOf(original).reduce((sum, rect) => sum + rect.width, 0);
  const smaller = parseFloat(getComputedStyle(line).getPropertyValue("--original-size")) || 1;
  return Math.max(1, Math.ceil((length * TRANSLATION_GROWTH) / smaller / original.getBoundingClientRect().width) || 1);
}

/** The areas that are really covered by letters, one or more per row. */
function inkOf(element: HTMLElement): DOMRect[] {
  const range = document.createRange();
  range.selectNodeContents(element);
  return [...range.getClientRects()];
}

/** One rounded box around all texts of a line. A block of wrapped text is always as wide as the space it may use. */
function drawBox(line: HTMLElement) {
  const box = line.querySelector<HTMLElement>("[data-box]");
  const texts = [...line.querySelectorAll<HTMLElement>("[data-ink]")];
  const outer = line.getBoundingClientRect();
  if (!box || texts.length === 0 || outer.width === 0) return;
  // The view may be inside something that is scaled, for example a dialog that opens.
  const zoom = outer.width / line.offsetWidth;
  const ink = texts.flatMap(inkOf);
  const areas = texts.map((text) => text.getBoundingClientRect());
  const left = Math.min(...ink.map((rect) => rect.left));
  const right = Math.max(...ink.map((rect) => rect.right));
  const top = Math.min(...areas.map((area) => area.top));
  const bottom = Math.max(...areas.map((area) => area.bottom));
  box.style.left = `${(left - outer.left) / zoom}px`;
  box.style.top = `${(top - outer.top) / zoom}px`;
  box.style.width = `${(right - left) / zoom}px`;
  box.style.height = `${(bottom - top) / zoom}px`;
}

/** Lines that were visible before glide to their new place. */
function moveSmoothly(lines: HTMLElement[], memory: LayoutMemory, animate: boolean) {
  const offsets = new Map<string, number>();
  let offset = 0;
  for (const line of lines.toReversed()) {
    const id = idOf(line);
    const before = memory.offsets.get(id);
    offsets.set(id, offset);
    if (animate && before !== undefined && before !== offset && !prefersStillness()) {
      // Added to a movement that is still running, so a second change does not make the line jump.
      line.animate([{ transform: `translateY(${offset - before}px)` }, { transform: "none" }], {
        duration: SPEED_MS,
        easing: "ease-out",
        composite: "add",
      });
    }
    offset += line.offsetHeight;
  }
  memory.offsets = offsets;
}

const prefersStillness = () => window.matchMedia("(prefers-reduced-motion: reduce)").matches;
