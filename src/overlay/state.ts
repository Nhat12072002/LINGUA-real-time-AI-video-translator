/** What the overlay knows, and how the events of the backend change it. */
import type { AppError, AppEvent, Bootstrap, EngineStatus, Settings, SpeakerProfile } from "@/types";
import { endSession, newSchedule, putSegment, removeSegment, type Schedule } from "./schedule";

export interface OverlayState {
  /** `null` until the backend answers. Nothing is drawn before that. */
  settings: Settings | null;
  /** Between START and the end of the last line. */
  running: boolean;
  /** The end of the last session that this window has seen, and what broke it off. `null` while one runs. */
  ended: { at: number; error: AppError | null } | null;
  speakers: readonly SpeakerProfile[];
  schedule: Schedule;
  /** The moment for which the lines are drawn. */
  now: number;
}

/** `now` is part of the action, so that the reducer stays pure. */
export type OverlayAction =
  | { type: "loaded"; bootstrap: Bootstrap; now: number }
  | { type: "event"; event: AppEvent; now: number }
  | { type: "tick"; now: number };

export const initialState: OverlayState = {
  settings: null,
  running: false,
  ended: null,
  speakers: [],
  schedule: newSchedule(null),
  now: 0,
};

export function reduce(state: OverlayState, action: OverlayAction): OverlayState {
  switch (action.type) {
    case "loaded":
      return load(state, action.bootstrap, action.now);
    case "tick":
      return { ...state, now: action.now };
    case "event":
      return handle(state, action.event, action.now);
  }
}

function load(state: OverlayState, bootstrap: Bootstrap, now: number): OverlayState {
  const { status, segments } = bootstrap;
  const sessionId = status.sessionId ?? segments.at(-1)?.sessionId ?? null;
  // Events that came in before this answer are newer. The revisions of the lines sort themselves out.
  let schedule = state.schedule.sessionId === null ? newSchedule(sessionId) : state.schedule;
  // The window may open in the middle of a session. Lines that are long over must not appear again.
  for (const segment of segments) schedule = putSegment(schedule, segment, Math.min(segment.updatedAt, now));
  const running = state.running || isRunning(status);
  return {
    settings: state.settings ?? bootstrap.settings,
    running,
    ended: state.ended,
    speakers: state.speakers.length > 0 ? state.speakers : bootstrap.speakers,
    schedule: running ? schedule : endSession(schedule, now),
    now,
  };
}

function handle(state: OverlayState, event: AppEvent, now: number): OverlayState {
  switch (event.type) {
    case "status": {
      const { sessionId, error } = event.status;
      const running = isRunning(event.status);
      const isNew = sessionId !== null && sessionId !== state.schedule.sessionId;
      const schedule = isNew ? newSchedule(sessionId) : state.schedule;
      const speakers = isNew ? [] : state.speakers;
      const ended = running ? null : state.running ? { at: now, error } : state.ended;
      return { ...state, running, ended, speakers, schedule: running ? schedule : endSession(schedule, now), now };
    }
    case "segment":
      return { ...state, schedule: putSegment(state.schedule, event.segment, now), now };
    case "segment_removed":
      return { ...state, schedule: removeSegment(state.schedule, event.segmentId), now };
    case "speakers":
      return { ...state, speakers: event.speakers, now };
    case "settings":
      return { ...state, settings: event.settings, now };
    default:
      // Metrics and activity arrive all the time and mean nothing here.
      return state;
  }
}

const isRunning = ({ state }: EngineStatus) => state === "starting" || state === "listening" || state === "stopping";
