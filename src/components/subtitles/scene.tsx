import { useMemo } from "react";
import { cn } from "@/lib/cn";
import { useTheme } from "@/lib/theme";
import { sampleLine } from "@/overlay/samples";
import { useSettings } from "@/stores/settings";
import { SubtitleView } from "./SubtitleView";
import "./stage.css";

/** A film as decoration. With `sample` it carries an example subtitle in the languages and the look of the user. */
export function Scene({ sample = false, className }: { sample?: boolean; className?: string }) {
  const theme = useTheme();
  const settings = useSettings((all) => all);
  const line = useMemo(() => (sample ? sampleLine(settings) : null), [sample, settings]);
  return (
    <div aria-hidden className={cn("stage", className)} data-scene={theme === "light" ? "bright" : "dark"}>
      {line && (
        <div className="absolute right-3 bottom-3 left-1/4 h-28">
          <SubtitleView lines={[line]} settings={settings.subtitles} scale={0.55} />
        </div>
      )}
    </div>
  );
}
