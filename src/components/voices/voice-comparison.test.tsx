import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { disconnect } from "@/stores/start";
import { refOf } from "@/stores/voices";
import { startApp } from "@/test/app";
import type { PreviewState } from "@/types";
import { testConnection, testVoice } from "./testVoice";
import { VoiceComparison } from "./voice-comparison";

afterEach(disconnect);

it("takes a double click on the button for the series for one click", async () => {
  const calm = testVoice("local", "Calm", { languages: ["vi"] });
  const linh = testVoice("local", "Linh", { languages: ["vi"] });
  const backend = await startApp({
    state: { connections: [testConnection("local", "local")] },
    commands: { list_voices: () => [calm, linh], preview_voice: () => null, stop_preview: () => null },
  });
  render(<VoiceComparison voices={[refOf(calm), refOf(linh)]} onChange={() => {}} language="vi" />, {
    wrapper: TooltipProvider,
  });
  const sample = (state: PreviewState) =>
    act(() => backend.emit({ type: "voice_preview", voice: refOf(calm), segmentId: null, state }));
  const press = async (name: string, detail: number) => {
    const button = await screen.findByRole("button", { name });
    await act(async () => fireEvent.click(button, { detail }));
  };

  await press("Play one after the other", 1);
  await waitFor(() => expect(backend.argsOf("preview_voice")).toHaveLength(1));
  await sample("playing");
  await press("Stop", 2);
  expect(backend.argsOf("stop_preview")).toEqual([]);

  await press("Stop", 1);
  expect(backend.argsOf("stop_preview")).toHaveLength(1);
  await sample("stopped");
  await press("Play one after the other", 2);
  expect(backend.argsOf("preview_voice")).toHaveLength(1);
});
