import "@testing-library/jest-dom/vitest";
import { clearMocks } from "@tauri-apps/api/mocks";
import { cleanup, configure } from "@testing-library/react";
import { afterEach, vi } from "vitest";

// On a computer that is busy with something else a test can take many times longer.
vi.setConfig({ testTimeout: 30_000, hookTimeout: 30_000 });
configure({ asyncUtilTimeout: 10_000 });

// Taken now, so that fake timers of a test do not stop it.
const { setImmediate } = globalThis;

afterEach(async () => {
  cleanup();
  // A component that is gone removes its listeners a moment later and needs the mocked backend for that.
  await new Promise((resolve) => setImmediate(resolve));
  clearMocks();
});

// Browser features that jsdom lacks and that Radix or the layout code need.
class NoObserver {
  observe() {}
  unobserve() {}
  disconnect() {}
  takeRecords() {
    return [];
  }
}
vi.stubGlobal("ResizeObserver", NoObserver);
vi.stubGlobal("IntersectionObserver", NoObserver);
window.matchMedia ??= (query) => ({
  matches: false,
  media: query,
  onchange: null,
  addEventListener() {},
  removeEventListener() {},
  addListener() {},
  removeListener() {},
  dispatchEvent: () => false,
});
Element.prototype.scrollIntoView ??= () => {};
Element.prototype.hasPointerCapture ??= () => false;
Element.prototype.setPointerCapture ??= () => {};
Element.prototype.releasePointerCapture ??= () => {};
// A toast waits while its window is hidden. Otherwise it is gone before a slow test gets to its button.
Object.defineProperty(document, "hidden", { value: true, configurable: true });
