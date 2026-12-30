import { Captions } from "lucide-react";
import { type RefObject, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { t } from "@/i18n";
import { cn } from "@/lib/cn";
import { sampleLine } from "@/overlay/samples";
import { updateSection, useSettings } from "@/stores/settings";
import type { OverlaySettings } from "@/types";
import { LONG_SAMPLES } from "./longSamples";
import { useShownSubtitles } from "./preview";
import { type SubtitleLine, type SubtitleText, SubtitleView } from "./SubtitleView";
import "./stage.css";

/** Used until the user has resized the subtitle window. */
const FIRST_WINDOW = { width: 960, height: 220 };
/** The space that the subtitle window leaves around its lines, as in `overlay.css`. */
const PADDING = { x: 14, y: 10 };
/** Distance of the window from the edges of the picture. */
const MARGIN = 12;

/** The settings count the real pixels of the screen, a page does not. */
const windowSize = ({ width, height }: OverlaySettings) => ({
  width: width === null ? FIRST_WINDOW.width : width / window.devicePixelRatio,
  height: height === null ? FIRST_WINDOW.height : height / window.devicePixelRatio,
});

function useSize(element: RefObject<HTMLElement | null>) {
  const [size, setSize] = useState({ width: 0, height: 0 });
  useLayoutEffect(() => {
    const { current } = element;
    if (!current) return;
    const measure = () => setSize({ width: current.clientWidth, height: current.clientHeight });
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(current);
    return () => observer.disconnect();
  }, [element]);
  return size;
}

const longer = (text: SubtitleText | null) =>
  text && { ...text, text: LONG_SAMPLES[text.language ?? ""] ?? text.text };

/** The sample of the subtitle window, short or long. `null` while all subtitles are switched off. */
function useSample(long: boolean): SubtitleLine | null {
  const settings = useSettings((all) => all);
  return useMemo(() => {
    const line = sampleLine(settings);
    if (!line || !long) return line;
    return { ...line, translation: longer(line.translation), original: longer(line.original) };
  }, [settings, long]);
}

type Scene = "dark" | "bright";
type Length = "short" | "long";

/**
 * The subtitles over a film, exactly as the subtitle window draws them: the same component, the same width and
 * the same line breaks. A window that is wider than the stage is shown smaller as a whole.
 */
export function SubtitleStage({ className }: { className?: string }) {
  const subtitles = useShownSubtitles();
  const overlay = useSettings((settings) => settings.overlay);
  const stage = useRef<HTMLDivElement>(null);
  const size = useSize(stage);
  const [scene, setScene] = useState<Scene>("dark");
  const [length, setLength] = useState<Length>("short");
  const line = useSample(length === "long");

  const real = windowSize(overlay);
  const scale = size.width > 0 ? Math.min(1, (size.width - 2 * MARGIN) / real.width) : 1;
  const percent = Math.round(scale * 100);

  return (
    <figure aria-label={t("Preview of the subtitles")} className={cn("flex min-w-0 flex-col gap-3", className)}>
      <div ref={stage} className="stage aspect-video max-h-105 w-full rounded-lg" data-scene={scene}>
        {line ? (
          <div
            className="stage-window"
            style={{
              bottom: MARGIN,
              width: real.width * scale,
              height: size.height > 0 ? Math.min(real.height * scale, size.height - 2 * MARGIN) : real.height,
              padding: `${PADDING.y * scale}px ${PADDING.x * scale}px`,
            }}
          >
            <SubtitleView lines={[line]} settings={subtitles} scale={scale} />
          </div>
        ) : (
          <SwitchedOff />
        )}
      </div>
      <figcaption className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <SegmentedControl
          label={t("Scene")}
          size="sm"
          value={scene}
          onChange={setScene}
          options={[
            { value: "dark", label: t("Dark scene") },
            { value: "bright", label: t("Bright scene") },
          ]}
        />
        <SegmentedControl
          label={t("Length of the sample")}
          size="sm"
          value={length}
          onChange={setLength}
          options={[
            { value: "short", label: t("Short line") },
            { value: "long", label: t("Long line") },
          ]}
        />
        <span className="ml-auto text-ink-3 text-xs tabular-nums">
          {percent < 100 ? t("Shown at {percent}% of the real size", { percent }) : t("Shown in the real size")}
        </span>
      </figcaption>
    </figure>
  );
}

function SwitchedOff() {
  return (
    <div className="stage-message">
      <Captions className="size-5" aria-hidden />
      <p>{t("All subtitles are switched off, so the window above the video is empty.")}</p>
      <Button size="sm" onClick={() => void updateSection("features", { translatedSubtitles: true })}>
        {t("Show translated subtitles")}
      </Button>
    </div>
  );
}
