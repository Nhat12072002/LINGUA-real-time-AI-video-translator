/**
 * Mounts the real application on sample data. The address chooses what is shown:
 * `?scenario=running&page=live&theme=light`, with `sessionId` or `section` where the page takes one.
 * `?scenario=running&page=overlay` shows the subtitle window over a drawn film.
 * Without a scenario there is a list to choose from, `?gallery` shows the building blocks
 * and `?gallery=voices` the voice parts.
 */
import { createRoot } from "react-dom/client";
import { appStore } from "@/stores/backend";
import { navigate, type PageName, type Route, SETTINGS_SECTIONS } from "@/stores/router";
import { installPreviewBackend } from "./backend";
import { isScenario, SCENARIOS } from "./scenarios";
import "./preview.css";

const PAGES: PageName[] = ["dashboard", "live", "voices", "history", "studio", "glossary", "settings", "setup"];
const params = new URLSearchParams(window.location.search);

function requestedRoute(): Route | null {
  const page = PAGES.find((name) => name === params.get("page"));
  const sessionId = params.get("sessionId") ?? undefined;
  if (!page) return null;
  if (page === "history" || page === "studio") return { page, sessionId };
  if (page === "settings") return { page, section: SETTINGS_SECTIONS.find((name) => name === params.get("section")) };
  return { page };
}

async function openApplication(scenario: keyof typeof SCENARIOS) {
  const theme = params.get("theme");
  installPreviewBackend(SCENARIOS[scenario], theme === "light" || theme === "system" || theme === "dark" ? theme : null);
  await import("@/main");
  const route = requestedRoute();
  const open = () => {
    if (appStore.getState().phase !== "ready") return false;
    // After the application has chosen its own first page.
    if (route) queueMicrotask(() => navigate(route, { replace: true }));
    return true;
  };
  if (!open()) {
    const stop = appStore.subscribe(() => open() && stop());
  }
}

function Choices() {
  return (
    <div className="h-full overflow-auto p-10">
      <h1 className="font-semibold text-xl">LINGUA preview</h1>
      <p className="mt-1 text-ink-2">
        The real interface with sample data. <a className="text-accent underline" href="?gallery">Building blocks</a>
      </p>
      <table className="mt-6 border-separate border-spacing-x-5 border-spacing-y-2 text-left">
        <tbody>
          {Object.entries(SCENARIOS).map(([name, { description }]) => (
            <tr key={name}>
              <th className="font-medium">{name}</th>
              <td className="text-ink-2">{description}</td>
              {[...PAGES, "overlay"].map((page) => (
                <td key={page}>
                  <a className="text-accent hover:underline" href={`?scenario=${name}&page=${page}`}>
                    {page}
                  </a>
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

const scenario = params.get("scenario");
const theme = params.get("theme") === "light" ? "light" : null;
if (params.get("gallery") === "voices") {
  installPreviewBackend(SCENARIOS[isScenario(scenario) ? scenario : "running"], theme);
  const { showVoices } = await import("./VoicesGallery");
  await showVoices(params.get("part"));
} else if (params.has("gallery")) {
  installPreviewBackend(SCENARIOS[isScenario(scenario) ? scenario : "running"], theme);
  const { showGallery } = await import("./Gallery");
  await showGallery();
} else if (isScenario(scenario) && params.get("page") === "overlay") {
  installPreviewBackend(SCENARIOS[scenario], theme);
  const { showOverlay } = await import("./FilmPreview");
  showOverlay(scenario === "subtitles-hidden");
} else if (isScenario(scenario)) {
  await openApplication(scenario);
} else {
  if (scenario) console.error(`There is no scenario "${scenario}".`);
  const root = document.getElementById("root");
  if (root) createRoot(root).render(<Choices />);
}
