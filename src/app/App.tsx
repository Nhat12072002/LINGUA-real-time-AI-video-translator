import { TooltipProvider } from "@/components/ui/tooltip";
import { Toaster } from "@/components/ui/toaster";
import { useInterfaceLanguage } from "@/i18n";
import { appStore } from "@/stores/backend";
import { Shell } from "./Shell";
import { StartScreen } from "./StartScreen";
import { TitleBar } from "./TitleBar";

export function App() {
  const ready = appStore((state) => state.phase === "ready");
  const language = useInterfaceLanguage();
  return (
    <TooltipProvider>
      {/* Another language draws everything again. */}
      <div key={language} className="flex h-full flex-col bg-frame">
        <TitleBar />
        {ready ? <Shell /> : <StartScreen />}
      </div>
      <Toaster />
    </TooltipProvider>
  );
}
