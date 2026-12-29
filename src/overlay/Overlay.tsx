import { getCurrentWindow } from "@tauri-apps/api/window";
import { AArrowDown, AArrowUp, CircleAlert, EyeOff, Lock, LockOpen } from "lucide-react";
import { type MouseEvent, type PointerEvent, type ReactNode, useEffect, useRef, useState } from "react";
import { SubtitleView } from "@/components/subtitles/SubtitleView";
import { useInterfaceLanguage } from "@/i18n";
import { onFirstClick } from "@/lib/click";
import { ipc } from "@/lib/ipc";
import { useMouseArea } from "./useMouseArea";
import { useFontSize, useOverlay } from "./useOverlay";
import "./overlay.css";

type Model = NonNullable<ReturnType<typeof useOverlay>>;

export function Overlay() {
  const model = useOverlay();
  const language = useInterfaceLanguage();
  return model && <OverlayWindow key={language} {...model} />;
}

function OverlayWindow({ settings, lines, problem, applySettings }: Model) {
  const { locked, clickThrough } = settings.overlay;
  const size = useFontSize(settings, applySettings);
  const mouse = useMouseActivity();
  const overlay = useRef<HTMLDivElement>(null);
  // The frame and its corners reach to the edge of the window.
  useMouseArea(overlay, mouse.active && !locked);
  const subtitles = { ...settings.subtitles, fontSize: size.fontSize };
  const { fontFamily, fontWeight } = subtitles;

  // Fetches the font before the first line needs it. Letters that change their shape on the screen look broken.
  useEffect(() => {
    document.fonts
      ?.load(`${fontWeight} 16px ${JSON.stringify(fontFamily)}`, "aộ")
      .catch((error: unknown) => console.error("The subtitle font could not be loaded.", error));
  }, [fontFamily, fontWeight]);

  function drag(event: PointerEvent) {
    if (locked || event.button !== 0 || (event.target as Element).closest("button, [data-edge]")) return;
    run("The overlay could not be moved.", getCurrentWindow().startDragging());
  }

  return (
    <div
      ref={overlay}
      className="overlay"
      data-testid="overlay"
      data-locked={locked || undefined}
      data-active={mouse.active || undefined}
      onPointerDown={drag}
      {...mouse.handlers}
    >
      {problem === null ? (
        <SubtitleView lines={lines} settings={subtitles} />
      ) : (
        <p className="overlay-problem" role="alert">
          <CircleAlert aria-hidden />
          <span>LINGUA has stopped. {problem}</span>
        </p>
      )}
      {!locked && (
        <>
          <div className="overlay-frame" />
          {mouse.active && (
            <div className="overlay-tools" role="toolbar" aria-label="Subtitle overlay">
              <ToolButton label="Smaller text" onClick={size.smaller} disabled={!size.canShrink}>
                <AArrowDown />
              </ToolButton>
              <output className="overlay-size" aria-label="Text size">
                {size.fontSize}
              </output>
              <ToolButton label="Larger text" onClick={size.larger} disabled={!size.canGrow}>
                <AArrowUp />
              </ToolButton>
              <span className="overlay-divider" />
              <ToolButton label="Lock position" onClick={() => setLocked(true)}>
                <Lock />
              </ToolButton>
              {/* It appears where "Unlock position" has been, under the mouse. */}
              <ToolButton label="Hide subtitles" onClick={onFirstClick(hide)}>
                <EyeOff />
              </ToolButton>
            </div>
          )}
          {EDGES.map((edge) => (
            <ResizeEdge key={edge} edge={edge} />
          ))}
        </>
      )}
      {locked && !clickThrough && mouse.active && (
        <div className="overlay-tools">
          <ToolButton label="Unlock position" onClick={() => setLocked(false)}>
            <LockOpen />
          </ToolButton>
        </div>
      )}
    </div>
  );
}

const setLocked = (locked: boolean) => run("The overlay lock could not be changed.", ipc.setOverlayLocked(locked));
const hide = () => run("The overlay could not be hidden.", ipc.hideOverlay());

/** A failure of the window itself is no use to a viewer, so it goes to the console. */
function run(problem: string, action: Promise<unknown>) {
  action.catch((error: unknown) => console.error(problem, error));
}

function ToolButton(props: { label: string; onClick: (event: MouseEvent) => void; disabled?: boolean; children: ReactNode }) {
  const { label, children, ...button } = props;
  return (
    <button type="button" className="overlay-button" aria-label={label} title={label} {...button}>
      {children}
    </button>
  );
}

const EDGES = ["North", "South", "West", "East", "NorthWest", "NorthEast", "SouthWest", "SouthEast"] as const;

function ResizeEdge({ edge }: { edge: (typeof EDGES)[number] }) {
  return (
    <div
      className="overlay-edge"
      data-edge={edge}
      onPointerDown={(event) => {
        if (event.button !== 0) return;
        run("The overlay could not be resized.", getCurrentWindow().startResizeDragging(edge));
      }}
    />
  );
}

const QUIET_MS = 2500;
/** Long enough to think about the buttons. */
const QUIET_ON_CONTROLS_MS = 6000;

/**
 * True while the mouse moves over the window. A mouse that was left lying on the video does not count, because
 * the controls would then cover the picture for the whole film.
 */
function useMouseActivity() {
  const [active, setActive] = useState(false);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);

  useEffect(() => () => clearTimeout(timer.current), []);

  function wake(event: PointerEvent) {
    clearTimeout(timer.current);
    setActive(true);
    const onControls = (event.target as Element).closest(".overlay-tools") !== null;
    timer.current = setTimeout(() => setActive(false), onControls ? QUIET_ON_CONTROLS_MS : QUIET_MS);
  }

  function rest() {
    clearTimeout(timer.current);
    setActive(false);
  }

  return { active, handlers: { onPointerMove: wake, onPointerDownCapture: wake, onPointerLeave: rest } };
}
