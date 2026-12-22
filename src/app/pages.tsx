/** Every page is loaded when it is needed. The props of a page are the parameters of its route. */
import { type ComponentType, lazy } from "react";
import type { Route, RouteParams } from "@/stores/router";

const loaders = {
  dashboard: () => import("@/pages/dashboard"),
  live: () => import("@/pages/live"),
  voices: () => import("@/pages/voices"),
  history: () => import("@/pages/history"),
  studio: () => import("@/pages/studio"),
  glossary: () => import("@/pages/glossary"),
  settings: () => import("@/pages/settings"),
  setup: () => import("@/pages/setup"),
};

const Dashboard = lazy(loaders.dashboard);
const Live = lazy(loaders.live);
const Voices = lazy(loaders.voices);
const History: ComponentType<RouteParams<"history">> = lazy(loaders.history);
const Studio: ComponentType<RouteParams<"studio">> = lazy(loaders.studio);
const Glossary = lazy(loaders.glossary);
const Settings: ComponentType<RouteParams<"settings">> = lazy(loaders.settings);
const Setup = lazy(loaders.setup);

export function PageView({ route }: { route: Route }) {
  switch (route.page) {
    case "dashboard":
      return <Dashboard />;
    case "live":
      return <Live />;
    case "voices":
      return <Voices />;
    case "history":
      return <History sessionId={route.sessionId} />;
    case "studio":
      return <Studio sessionId={route.sessionId} />;
    case "glossary":
      return <Glossary />;
    case "settings":
      return <Settings section={route.section} />;
    case "setup":
      return <Setup />;
  }
}

/** Loads the other pages while nothing else happens, so that the first visit is instant as well. */
export async function preloadPages() {
  // A failure is not lost: the page reports it when it is opened.
  await Promise.allSettled(Object.values(loaders).map((load) => load()));
}
