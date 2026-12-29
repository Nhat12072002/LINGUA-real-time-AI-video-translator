import { useEffect, useState } from "react";
import { ErrorNotice } from "@/components/ui/error-notice";
import { Spinner } from "@/components/ui/spinner";
import { t } from "@/i18n";
import { appStore } from "@/stores/backend";
import { start } from "@/stores/start";
import { Logo } from "./Logo";

/** After this time the user should know that LINGUA has not frozen. */
const PATIENCE_MS = 6000;

function Waiting() {
  const [slow, setSlow] = useState(false);
  useEffect(() => {
    const timer = window.setTimeout(() => setSlow(true), PATIENCE_MS);
    return () => window.clearTimeout(timer);
  }, []);
  return (
    // Appears late, because a normal start is faster and should not flash.
    <div className="fade-in-0 fill-mode-backwards flex animate-in flex-col items-center gap-3 text-ink-2 delay-400 duration-200">
      <Spinner label={t("Starting LINGUA")} className="text-ink-3" />
      <p aria-hidden={!slow} className={slow ? undefined : "invisible"}>
        {t("This takes longer than usual.")}
      </p>
    </div>
  );
}

/** What the window shows until the backend has answered. */
export function StartScreen() {
  const error = appStore((state) => state.error);
  return (
    <main className="flex min-h-0 flex-1 flex-col items-center justify-center gap-7 px-8 pb-10">
      <div className="flex flex-col items-center gap-4">
        <Logo className="size-14" />
        <h1 className="font-semibold text-xl tracking-tight">{error ? t("LINGUA could not start") : "LINGUA"}</h1>
      </div>
      {error ? <ErrorNotice error={error} onRetry={() => void start()} className="w-full max-w-md" /> : <Waiting />}
    </main>
  );
}
