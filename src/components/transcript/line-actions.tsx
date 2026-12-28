import {
  AudioLines,
  BookA,
  Copy,
  Ellipsis,
  Languages,
  Pencil,
  Play,
  Square,
  UserRound,
} from "lucide-react";
import { IconButton, type IconButtonProps } from "@/components/ui/button";
import { DropdownMenu, type MenuAction } from "@/components/ui/dropdown-menu";
import { onFirstClick } from "@/lib/click";
import { cn } from "@/lib/cn";
import type { GlossaryInput, TranscriptSegment } from "@/types";
import { useControls, useHoldList, useListState } from "./controls";
import { copyText } from "./copy";
import { bothTexts, canRetranslate, canSpeak } from "./line";
import { usePreview } from "./line-state";

function MenuButton(props: IconButtonProps) {
  useHoldList(props["aria-expanded"] === true);
  return <IconButton {...props} />;
}

/** The selected text, if it lies in one of the two texts of this line. */
function selectedIn(line: TranscriptSegment): { text: string; from: string } | null {
  const selection = window.getSelection();
  const text = selection?.toString().trim();
  if (!selection || !text) return null;
  const partOf = (node: Node | null) => {
    const element = node instanceof Element ? node : node?.parentElement;
    const part = element?.closest<HTMLElement>("[data-part]");
    return part?.closest<HTMLElement>("[data-line]")?.dataset["line"] === line.id ? part.dataset["part"] : undefined;
  };
  const from = partOf(selection.anchorNode);
  return from && from === partOf(selection.focusNode) ? { text, from } : null;
}

/** Starts with the selected words, or with the whole line. */
function draftTerm(line: TranscriptSegment): Partial<GlossaryInput> {
  const languages = { sourceLanguage: line.sourceLanguage, targetLanguage: line.targetLanguage };
  // An entry has one row, a line may have several.
  const oneRow = (text: string) => text.replace(/\s+/g, " ");
  const selected = selectedIn(line);
  if (selected?.from === "original") return { ...languages, sourceTerm: oneRow(selected.text) };
  if (selected) return { ...languages, targetTerm: oneRow(selected.text) };
  return { ...languages, sourceTerm: oneRow(line.originalText), targetTerm: oneRow(line.translatedText ?? "") };
}

const present = <T,>(items: readonly (T | false)[]): T[] => items.filter((item): item is T => item !== false);

/** Buttons for the frequent actions and a menu with all of them. Only what makes sense for the state is offered. */
export function LineActions({ line, tabbable, className }: { line: TranscriptSegment; tabbable: boolean; className?: string }) {
  const controls = useControls();
  const busy = useListState((state) => state.translating.includes(line.id));
  const preview = usePreview(line.id);
  const { translatedText } = line;
  const speakable = canSpeak(line);
  const hasOriginal = line.originalText.trim() !== "";
  const tabIndex = tabbable ? 0 : -1;

  const edit = () => controls.openEditor(line.id);
  const copyTranslation = () => void copyText(translatedText ?? "", "Translation copied");
  const copyOriginal = () => void copyText(line.originalText, "Original copied");

  const groups: MenuAction[][] = [
    present<MenuAction>([
      { label: "Edit", icon: Pencil, shortcut: "Enter", onSelect: edit },
      canRetranslate(line) &&
        !busy && {
          label: translatedText ? "Translate again" : "Translate",
          icon: Languages,
          onSelect: () => controls.retranslate(line),
        },
      { label: "Change speaker…", icon: UserRound, onSelect: () => controls.openDialog({ kind: "speaker", line, addNew: false }) },
      hasOriginal && {
        label: "Add to glossary…",
        icon: BookA,
        onSelect: () => controls.openDialog({ kind: "term", line, draft: draftTerm(line) }),
      },
    ]),
    present<MenuAction>([
      preview !== null && { label: "Stop voice", icon: Square, shortcut: "Space", onSelect: controls.stop },
      speakable && preview === null && { label: "Play voice", icon: Play, shortcut: "Space", onSelect: () => controls.play(line) },
      speakable &&
        preview === null && { label: "Create voice again", icon: AudioLines, onSelect: () => controls.play(line, true) },
    ]),
    present<MenuAction>([
      translatedText !== null &&
        translatedText !== "" && { label: "Copy translation", icon: Copy, shortcut: "Ctrl+C", onSelect: copyTranslation },
      hasOriginal && { label: "Copy original", icon: Copy, onSelect: copyOriginal },
      hasOriginal &&
        Boolean(translatedText) && {
          label: "Copy both",
          icon: Copy,
          onSelect: () => void copyText(bothTexts(line), "Both texts copied"),
        },
    ]),
  ];
  const items = groups
    .filter((group) => group.length > 0)
    .flatMap((group, index) => (index === 0 ? group : (["separator", ...group] as const)));

  return (
    <div role="group" aria-label="Actions" className={cn("flex items-center", className)}>
      {preview !== null ? (
        <IconButton
          icon={Square}
          size="sm"
          label="Stop voice"
          shortcut="Space"
          tabIndex={tabIndex}
          onClick={onFirstClick(controls.stop)}
        />
      ) : (
        speakable && (
          <IconButton
            icon={Play}
            size="sm"
            label="Play voice"
            shortcut="Space"
            tabIndex={tabIndex}
            onClick={onFirstClick(() => controls.play(line))}
          />
        )
      )}
      {(translatedText || hasOriginal) && (
        <IconButton
          icon={Copy}
          size="sm"
          label={translatedText ? "Copy translation" : "Copy original"}
          shortcut="Ctrl+C"
          tabIndex={tabIndex}
          onClick={translatedText ? copyTranslation : copyOriginal}
        />
      )}
      <IconButton icon={Pencil} size="sm" label="Edit" shortcut="Enter" tabIndex={tabIndex} onClick={edit} />
      <DropdownMenu trigger={<MenuButton icon={Ellipsis} size="sm" label="More actions" tabIndex={tabIndex} />} items={items} />
    </div>
  );
}
