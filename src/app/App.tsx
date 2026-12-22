import { TooltipProvider } from "@/components/ui/tooltip";
import { Toaster } from "@/components/ui/toaster";
import { appStore } from "@/stores/backend";
import { Shell } from "./Shell";
import { StartScreen } from "./StartScreen";
import { TitleBar } from "./TitleBar";

export function App() {
  const ready = appStore((state) => state.phase === "ready");
  return (
    <TooltipProvider>
      <div className="flex h-full flex-col bg-frame">
        <TitleBar />
        {ready ? <Shell /> : <StartScreen />}
      </div>
      <Toaster />
    </TooltipProvider>
  );
}
