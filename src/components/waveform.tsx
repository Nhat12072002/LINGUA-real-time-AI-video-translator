import { useEffect, useRef } from "react";
import { cn } from "@/lib/cn";
import { onLevels } from "@/lib/events";
import { useTheme } from "@/lib/theme";
import { useReducedMotion } from "@/lib/useMediaQuery";
import type { AudioLevels } from "@/types";

/** Drawn slices per message. With 20 messages per second the picture moves by 40 bars per second. */
const BARS_PER_MESSAGE = 2;
/** New bars slide in over this time, which hides that messages do not arrive evenly. */
const SMOOTH_MS = 110;
/** Without a message for this long there is no sound to show, and the bars sink to zero. */
const SILENCE_MS = 350;
const SINK_MS = 110;
/** Every picture costs about 10 ms of the processor that recognition needs as well, so this makes 30 to 40 of them
 * in a second, also on a fast screen. */
const PICTURE_MS = 24;

interface Bar {
  level: number;
  speech: boolean;
}

/** Quiet speech should be visible, so the height follows the square root of the peak. */
const height = (peak: number) => Math.sqrt(Math.min(1, Math.max(0, peak)));

/** The highest peak of each part of a message. */
export function toBars({ bars, peak, speech }: AudioLevels): Bar[] {
  const source = bars.length > 0 ? bars : [peak];
  const size = Math.ceil(source.length / BARS_PER_MESSAGE);
  const result: Bar[] = [];
  for (let start = 0; start < source.length; start += size) {
    result.push({ level: height(Math.max(...source.slice(start, start + size))), speech });
  }
  return result;
}

interface Colors {
  speech: string;
  sound: string;
}

/** Draws the newest bar at the right. Draws nothing on its own: without messages the line is flat and the loop stops. */
class WaveformPainter {
  private readonly canvas: HTMLCanvasElement;
  private readonly barWidth: number;
  private readonly gap: number;
  private readonly smooth: boolean;
  private colors: Colors;
  private readonly context: CanvasRenderingContext2D | null;
  private bars: Bar[] = [];
  private incoming: Bar[] = [];
  private offset = 0;
  private lastFrame = 0;
  private lastMessage = 0;
  private frame = 0;
  private count = 0;

  constructor(
    canvas: HTMLCanvasElement,
    { barWidth, gap, smooth, colors }: { barWidth: number; gap: number; smooth: boolean; colors: Colors },
  ) {
    this.canvas = canvas;
    this.barWidth = barWidth;
    this.gap = gap;
    this.smooth = smooth;
    this.colors = colors;
    this.context = canvas.getContext("2d");
  }

  setColors(colors: Colors) {
    this.colors = colors;
    this.draw();
  }

  /** Follows the size of the element and the scaling of the screen. */
  resize() {
    const { clientWidth, clientHeight } = this.canvas;
    const ratio = window.devicePixelRatio;
    this.canvas.width = Math.round(clientWidth * ratio);
    this.canvas.height = Math.round(clientHeight * ratio);
    this.context?.setTransform(ratio, 0, 0, ratio, 0, 0);
    // One more than fits, for the bar that slides out.
    this.count = Math.ceil(clientWidth / (this.barWidth + this.gap)) + 1;
    this.draw();
  }

  push(levels: AudioLevels) {
    this.lastMessage = performance.now();
    this.incoming.push(...toBars(levels));
    // A hidden window draws no frames. What it missed is not interesting any more.
    if (this.incoming.length > this.count) this.incoming = this.incoming.slice(-this.count);
    if (this.frame === 0) {
      this.lastFrame = this.lastMessage;
      this.frame = requestAnimationFrame(this.tick);
    }
  }

  stop() {
    cancelAnimationFrame(this.frame);
    this.frame = 0;
  }

  private readonly tick = (now: number) => {
    if (now - this.lastFrame < PICTURE_MS) {
      this.frame = requestAnimationFrame(this.tick);
      return;
    }
    const elapsed = Math.min(100, now - this.lastFrame);
    this.lastFrame = now;
    this.offset += this.smooth ? (this.incoming.length - this.offset) * (elapsed / SMOOTH_MS) : this.incoming.length;
    while (this.offset >= 1) {
      const next = this.incoming.shift();
      if (!next) break;
      this.bars.push(next);
      this.offset -= 1;
    }
    this.bars = this.bars.slice(-this.count);

    const silent = now - this.lastMessage > SILENCE_MS;
    if (silent) {
      const rest = Math.exp(-elapsed / SINK_MS);
      for (const bar of [...this.bars, ...this.incoming]) bar.level *= rest;
      if (this.bars.every((bar) => bar.level < 0.01)) {
        this.bars = [];
        this.incoming = [];
        this.offset = 0;
      }
    }
    this.draw();
    this.frame = silent && this.bars.length === 0 ? 0 : requestAnimationFrame(this.tick);
  };

  private draw() {
    const { context, canvas, barWidth, gap } = this;
    if (!context) return;
    const { clientWidth: width, clientHeight: full } = canvas;
    const step = barWidth + gap;
    context.clearRect(0, 0, width, full);
    // The next bar is drawn as well while it slides in from the right.
    const shown = [...this.bars, ...this.incoming.slice(0, 1)];
    const lastX = width - barWidth + (this.incoming.length > 0 ? step * (1 - this.offset) : 0);
    for (let index = 0; index < this.count + 1; index += 1) {
      const bar = shown[shown.length - 1 - index];
      const x = lastX - index * step;
      const size = Math.max(barWidth, (bar?.level ?? 0) * full);
      context.fillStyle = bar?.speech ? this.colors.speech : this.colors.sound;
      context.globalAlpha = bar ? Math.min(1, 0.45 + bar.level) : 0.45;
      context.beginPath();
      context.roundRect(x, (full - size) / 2, barWidth, size, barWidth / 2);
      context.fill();
    }
  }
}

function readColors(element: Element): Colors {
  const style = getComputedStyle(element);
  return { speech: style.getPropertyValue("--accent"), sound: style.getPropertyValue("--ink-3") };
}

export interface WaveformProps {
  /** Set the height here, for example `h-16`. The width fills the parent. */
  className?: string;
  /** In pixels. */
  barWidth?: number;
  gap?: number;
}

/**
 * The sound that LINGUA hears right now: violet while the voice detector hears speech, grey for other sound.
 * Without real data it is flat. It never causes a render.
 */
export function Waveform({ className, barWidth = 3, gap = 2 }: WaveformProps) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const painter = useRef<WaveformPainter>(null);
  const theme = useTheme();
  const reducedMotion = useReducedMotion();

  useEffect(() => {
    const element = canvas.current;
    if (!element) return;
    const current = new WaveformPainter(element, {
      barWidth,
      gap,
      smooth: !reducedMotion,
      colors: readColors(element),
    });
    painter.current = current;
    current.resize();
    const observer = new ResizeObserver(() => current.resize());
    observer.observe(element);
    const stop = onLevels((levels) => current.push(levels));
    return () => {
      stop();
      observer.disconnect();
      current.stop();
      painter.current = null;
    };
  }, [barWidth, gap, reducedMotion]);

  useEffect(() => {
    if (canvas.current) painter.current?.setColors(readColors(canvas.current));
  }, [theme]);

  return <canvas ref={canvas} aria-hidden className={cn("block h-16 w-full", className)} />;
}

/** The waveform in the size of a line of text, for the title bar and small places. */
export const LevelMeter = ({ className }: { className?: string }) => (
  <Waveform className={cn("h-3.5 w-9", className)} barWidth={2} gap={2} />
);
