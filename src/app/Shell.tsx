import { Suspense, useEffect } from "react";
import { cn } from "@/lib/cn";
import { useRoute } from "@/stores/router";
import { useSettings } from "@/stores/settings";
import { PageBoundary } from "./PageBoundary";
import { PageView, preloadPages } from "./pages";
import { Sidebar } from "./Sidebar";

export function Shell() {
  const route = useRoute();
  const setupDone = useSettings((settings) => settings.general.setupDone);
  // Nothing should distract from the first setup.
  const showSidebar = setupDone || route.page !== "setup";

  useEffect(() => {
    const timer = window.setTimeout(() => void preloadPages(), 300);
    return () => window.clearTimeout(timer);
  }, []);

  return (
    <div className="flex min-h-0 flex-1">
      {showSidebar && <Sidebar />}
      <main
        className={cn("relative min-w-0 flex-1 overflow-hidden border-line border-t bg-page", showSidebar && "rounded-tl-xl border-l")}
      >
        <PageBoundary resetKey={JSON.stringify(route)}>
          <Suspense>
            <div key={route.page} className="fade-in-0 h-full animate-in duration-150">
              <PageView route={route} />
            </div>
          </Suspense>
        </PageBoundary>
      </main>
    </div>
  );
}
