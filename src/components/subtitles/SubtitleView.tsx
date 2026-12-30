import { Languages } from "lucide-react";
import { type CSSProperties, memo, useEffect, useEffectEvent, useLayoutEffect, useRef, useState } from "react";
import { t } from "@/i18n";
import type { SubtitleSettings } from "@/types";
import { LayoutMemory, layout } from "./layout";
import "./subtitles.css";

export interface SubtitleText {
  text: string;
  /** LINGUA code. Decides the direction, the letter shapes and the line breaks. */
  language: string | null;
}

/** What to draw for one line of the dialogue. */
export interface SubtitleLine {
  id: string;
  /** Drawn only when the settings ask for speaker names. */
  speaker: string | null;
  translation: SubtitleText | null;
  original: SubtitleText | null;
  /** Why the translation is missing although the user wants one. */
  missing: "waiting" | "unavailable" | null;
  /** The original will still change. */
  speaking: boolean;
  /** The translation still gets longer. */
  writing: boolean;
}

interface Props {
  /** In dialogue order. The last line is at the bottom. */
  lines: readonly SubtitleLine[];
  settings: SubtitleSettings;
  /** 1 draws the sizes of the settings. A small preview passes less. */
  scale?: number;
}

const RIGHT_TO_LEFT = new Set(["ar", "fa", "he", "ur"]);

/**
 * Draws subtitles at the lower edge of its parent and fills it completely. The parent decides the size.
 * When there is not enough room, older lines disappear first.
 */
export const SubtitleView = memo(function SubtitleView({ lines, settings, scale = 1 }: Props) {
  const view = useRef<HTMLDivElement>(null);
  const [memory] = useState(() => new LayoutMemory());
  const arrange = useEffectEvent(() => {
    if (view.current) layout(view.current, settings.maxLines, `${scale} ${JSON.stringify(settings)}`, memory);
  });

  useLayoutEffect(() => arrange());

  useEffect(() => {
    const again = () => arrange();
    const observer = new ResizeObserver(again);
    if (view.current) observer.observe(view.current);
    // Another font has other widths, so the rows change when it arrives.
    document.fonts?.addEventListener("loadingdone", again);
    return () => {
      observer.disconnect();
      document.fonts?.removeEventListener("loadingdone", again);
    };
  }, []);

  return (
    <div ref={view} className="subtitles" data-align={settings.align} style={styleOf(settings, scale)}>
      {lines.map((line) => (
        <Line key={line.id} line={line} settings={settings} />
      ))}
    </div>
  );
});

function styleOf(settings: SubtitleSettings, scale: number): CSSProperties {
  const variables: Record<`--${string}`, string | number> = {
    "--font-size": `${settings.fontSize * scale}px`,
    "--outline": `${settings.outlineWidth * scale}px`,
    "--outline-color": settings.outlineColor,
    "--text-color": settings.textColor,
    "--original-color": settings.originalColor,
    "--background-color": settings.backgroundColor,
    "--background-opacity": settings.backgroundOpacity,
    "--max-width": `${settings.maxWidth}%`,
  };
  return {
    ...variables,
    fontFamily: `${JSON.stringify(settings.fontFamily)}, "Segoe UI", system-ui, sans-serif`,
    fontWeight: settings.fontWeight,
  };
}

function Line({ line, settings }: { line: SubtitleLine; settings: SubtitleSettings }) {
  const { translation, original, missing } = line;
  const speaker = settings.showSpeakers ? line.speaker : null;
  // The original is the smaller one whenever a translation belongs to the line, also before it arrives.
  // Otherwise it would change its size in front of the reader.
  const small = translation !== null || missing !== null;

  // Balancing the rows at the end would move words that somebody is reading.
  const translationGrew = useEver(line.writing);
  const originalGrew = useEver(line.speaking);

  // The name belongs to the text that is on top at the moment.
  const nameOnTranslation = translation !== null && (settings.translationFirst || original === null);
  const upper = (
    <div
      key="translation"
      className="subtitles-slot"
      data-role="translation"
      data-writing={line.writing || undefined}
      data-steady={translationGrew || undefined}
    >
      {nameOnTranslation && <Speaker name={speaker} />}
      {translation && <Text content={translation} />}
      {missing === "unavailable" && (
        <span className="subtitles-missing">
          <Languages aria-hidden />
          {t("Translation unavailable")}
        </span>
      )}
    </div>
  );
  const lower = original && (
    <div
      key="original"
      className="subtitles-slot"
      data-role="original"
      data-small={small || undefined}
      data-steady={originalGrew || undefined}
    >
      {!nameOnTranslation && <Speaker name={speaker} />}
      <Text content={original} />
    </div>
  );

  return (
    <div
      className="subtitles-line"
      data-line={line.id}
      data-speaking={line.speaking || undefined}
      data-waiting={missing === "waiting" || undefined}
      data-order={settings.translationFirst ? "translation" : "original"}
    >
      <div className="subtitles-box" data-box />
      {settings.translationFirst ? [upper, lower] : [lower, upper]}
    </div>
  );
}

/** Whether something has been true at any time since the line appeared. */
function useEver(value: boolean): boolean {
  const [ever, setEver] = useState(value);
  if (value && !ever) setEver(true);
  return ever;
}

/** The layout writes the text into the page, because it may have to shorten it before the first paint. */
function Text({ content }: { content: SubtitleText }) {
  const { text, language } = content;
  const direction = language === null ? "auto" : RIGHT_TO_LEFT.has(language) ? "rtl" : "ltr";
  return <div className="subtitles-text" data-ink data-text={text} dir={direction} lang={language ?? undefined} />;
}

function Speaker({ name }: { name: string | null }) {
  if (name === null) return null;
  return (
    <div className="subtitles-speaker" data-ink dir="auto">
      {name}
    </div>
  );
}
