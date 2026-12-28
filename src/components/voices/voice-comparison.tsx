import { Check, Play, RotateCcw, Square, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Button, IconButton } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { Field } from "@/components/ui/field";
import { Textarea } from "@/components/ui/input";
import { onFirstClick } from "@/lib/click";
import { cn } from "@/lib/cn";
import { useBackend } from "@/stores/backend";
import { useLanguage } from "@/stores/hooks";
import { useSettings } from "@/stores/settings";
import {
  chooseVoice,
  findVoice,
  playSamples,
  refOf,
  sameVoice,
  stopSample,
  useSampleState,
  useVoices,
  voiceKey,
} from "@/stores/voices";
import type { Voice, VoiceRef } from "@/types";
import { ageName, genderName, toWords, typedVoice } from "./describe";
import { VoicePreviewButton } from "./preview-button";
import { SAMPLE_SENTENCES } from "./samples";
import { VoicePicker } from "./voice-picker";

export const COMPARISON_LIMIT = 4;
/** Enough for three sentences. A cloud provider charges for every letter. */
const TEXT_LIMIT = 300;

const NAME_WIDTH = 84;
/** Room for "Use this voice" and "Add a voice". */
const VOICE_WIDTH = 140;

export interface VoiceComparisonProps {
  /** Up to `COMPARISON_LIMIT` voices. The user can add and remove them here as well. */
  voices: readonly VoiceRef[];
  onChange: (voices: VoiceRef[]) => void;
  /** The language of the sentence, and the one the winner is chosen for. */
  language: string;
}

/** As wide as its longest text, so that no other button moves under the mouse when the text changes. */
const PLAY_LOOK = "min-w-44 [&_svg]:fill-current";

/** The same sentence with two to four voices, their facts side by side, and a button to choose the winner. */
export function VoiceComparison({ voices: refs, onChange, language }: VoiceComparisonProps) {
  const { voices: known } = useVoices();
  const voices = refs.map((ref) => findVoice(known, ref) ?? typedVoice(ref));
  const sample = SAMPLE_SENTENCES[language] ?? "";
  const [text, setText] = useState(sample);
  const [series, setSeries] = useState(false);
  const languageName = useLanguage(language)?.name ?? language;
  const spoken = text.trim() || null;

  // Only a series is ended with the page. A single sample is over in a moment.
  const running = useRef(false);
  running.current = series;
  useEffect(() => () => void (running.current && stopSample()), []);

  const playAll = async () => {
    setSeries(true);
    await playSamples(voices, language, spoken);
    setSeries(false);
  };

  return (
    <div className="flex min-w-0 flex-col gap-5">
      <Field
        label={`What the voices say in ${languageName}`}
        help={sample ? undefined : "Leave it empty to hear a sentence of LINGUA."}
      >
        <Textarea value={text} onChange={setText} maxLength={TEXT_LIMIT} lang={language} dir="auto" className="max-h-32 text-md" />
      </Field>
      <div className="-mt-3 flex items-center gap-2">
        {series ? (
          <Button size="sm" icon={Square} onClick={onFirstClick(() => void stopSample())} className={PLAY_LOOK}>
            Stop
          </Button>
        ) : (
          <Button size="sm" icon={Play} disabled={voices.length < 2} onClick={onFirstClick(() => void playAll())} className={PLAY_LOOK}>
            Play one after the other
          </Button>
        )}
        <Button size="sm" variant="ghost" icon={RotateCcw} disabled={text === sample} onClick={() => setText(sample)}>
          Original sentence
        </Button>
        <span className="ml-auto text-2xs text-ink-3 tabular-nums">
          {text.length} of {TEXT_LIMIT} letters
        </span>
      </div>
      <Table voices={voices} language={language} text={spoken} onChange={onChange} />
    </div>
  );
}

interface TableProps {
  voices: readonly Voice[];
  language: string;
  text: string | null;
  onChange: (voices: VoiceRef[]) => void;
}

function Table({ voices, language, text, onChange }: TableProps) {
  const connections = useBackend((backend) => backend.connections);
  const providers = useBackend((backend) => backend.providers);
  const languages = useBackend((backend) => backend.languages);
  const nameOf = (code: string) => languages.find((other) => other.code === code)?.name ?? code;
  const connectionOf = (voice: Voice) => connections.find(({ id }) => id === voice.connectionId);
  const languagesOf = ({ languages: codes }: Voice) => {
    if (codes.length === 0) return "Many languages";
    return codes.length > 3 ? `${codes.length} languages` : codes.map(nameOf).join(", ");
  };
  const words = (list: readonly string[], limit = 4) =>
    list.length > limit ? `${list.slice(0, limit).join(", ")} +${list.length - limit}` : list.join(", ") || null;

  const facts: [string, (voice: Voice) => string | null | undefined][] = [
    ["Provider", (voice) => connectionOf(voice)?.name],
    [
      "Runs",
      (voice) => {
        const kind = connectionOf(voice)?.kind;
        const provider = providers.find((descriptor) => descriptor.kind === kind);
        return provider && (provider.isLocal ? "On this computer" : "On a server");
      },
    ],
    ["Voice", (voice) => genderName(voice.gender)],
    ["Age", (voice) => voice.age && ageName(voice.age)],
    ["Accent", (voice) => voice.accent],
    ["Sounds", (voice) => words(voice.tags.map(toWords))],
    ["Styles", (voice) => words(voice.styles.map(toWords))],
    ["Languages", (voice) => languagesOf(voice)],
    ["Licence", (voice) => voice.license],
  ];
  // A row that says nothing about any voice only takes space.
  const rows = facts
    .map(([name, read]) => ({ name, values: voices.map((voice) => read(voice) || null) }))
    .filter(({ values }) => values.some((value) => value !== null));
  const canAdd = voices.length < COMPARISON_LIMIT;
  const columns = voices.length + Number(canAdd);

  return (
    <div className="min-w-0 overflow-x-auto rounded-lg border border-line">
      {/* In a narrow place the table scrolls, so that no button is cut off. */}
      <table
        className="w-full table-fixed border-collapse text-left text-xs"
        style={{ minWidth: NAME_WIDTH + columns * VOICE_WIDTH }}
      >
        <colgroup>
          <col style={{ width: NAME_WIDTH }} />
          {voices.map((voice) => (
            <col key={voiceKey(voice)} />
          ))}
          {canAdd && <col />}
        </colgroup>
        <tbody>
          <tr>
            <td />
            {voices.map((voice) => (
              <VoiceHead
                key={voiceKey(voice)}
                voice={voice}
                language={language}
                text={text}
                onRemove={() => onChange(voices.filter((other) => other !== voice).map(refOf))}
              />
            ))}
            {canAdd && (
              <td rowSpan={rows.length + 2} className="border-line border-l p-3 align-top">
                <VoicePicker
                  label="Add a voice"
                  placeholder="Add a voice"
                  language={language}
                  value={null}
                  exclude={voices}
                  onChange={(voice) => voice && onChange([...voices.map(refOf), voice])}
                />
                {voices.length < 2 && <p className="mt-2 text-ink-3 text-2xs">Choose at least two voices.</p>}
              </td>
            )}
          </tr>
          <tr>
            <td />
            {voices.map((voice) => (
              <td key={voiceKey(voice)} className="h-11 border-line border-l px-3 pb-3 align-top">
                <UseButton voice={voice} language={language} />
              </td>
            ))}
          </tr>
          {rows.map(({ name, values }) => (
            <tr key={name} className="border-line border-t">
              <th scope="row" className="px-3 py-1.5 align-top font-normal text-ink-3">
                {name}
              </th>
              {voices.map((voice, index) => (
                <td key={voiceKey(voice)} className="wrap-anywhere border-line border-l px-3 py-1.5 align-top">
                  {values[index] ?? <span className="text-ink-3">–</span>}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

interface VoiceHeadProps {
  voice: Voice;
  language: string;
  text: string | null;
  onRemove: () => void;
}

function VoiceHead({ voice, language, text, onRemove }: VoiceHeadProps) {
  const heard = useSampleState(voice) === "playing";
  return (
    <th
      scope="col"
      className={cn("border-line border-l p-3 align-top font-normal transition-colors duration-150", heard && "bg-teal/8")}
    >
      <div className="flex items-start justify-between">
        <VoicePreviewButton voice={voice} language={language} text={text} size="md" />
        <IconButton icon={X} label={`Remove ${voice.name}`} size="sm" onClick={onRemove} className="-mt-1 -mr-1.5 text-ink-3" />
      </div>
      <p className="wrap-anywhere mt-2 line-clamp-2 font-semibold text-sm" title={voice.name}>
        {voice.name}
      </p>
    </th>
  );
}

function UseButton({ voice, language }: { voice: Voice; language: string }) {
  const inUse = useSettings(({ dubbing }) => sameVoice(dubbing.voices[language], voice));
  if (inUse) {
    return (
      <span className="flex h-7 items-center gap-1.5 font-medium text-accent">
        <Check className="size-3.5" aria-hidden /> In use
      </span>
    );
  }
  return (
    <Button size="sm" disabled={!voice.installed} onClick={() => void chooseVoice(language, voice)} aria-label={`Use ${voice.name}`}>
      Use this voice
    </Button>
  );
}

export interface VoiceComparisonDialogProps extends VoiceComparisonProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

export function VoiceComparisonDialog({ open, onOpenChange, ...comparison }: VoiceComparisonDialogProps) {
  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      size="lg"
      title="Compare voices"
      description="Hear the same sentence with each voice, then keep the one you like."
      footer={<Button onClick={() => onOpenChange(false)}>Done</Button>}
    >
      <VoiceComparison key={comparison.language} {...comparison} />
    </Dialog>
  );
}
