import { GlossaryDialog } from "@/components/glossary/glossary-dialog";
import { ConfirmDialog } from "@/components/ui/dialog";
import { t } from "@/i18n";
import { showNotice } from "@/lib/notify";
import type { SpeakerProfile } from "@/types";
import { useControls, useListState } from "./controls";
import { canRetranslate } from "./line";
import { SpeakerDialog } from "./speaker-dialog";

/** The dialogs belong to the list, because a row disappears when it is scrolled away. */
export function LineDialogs({ speakers, onClosed }: { speakers: readonly SpeakerProfile[]; onClosed: (id: string) => void }) {
  const controls = useControls();
  const dialog = useListState((state) => state.dialog);
  if (!dialog) return null;
  const { line } = dialog;
  const close = () => {
    controls.closeDialog();
    // After the dialog has let go of the focus.
    window.setTimeout(() => onClosed(line.id));
  };

  switch (dialog.kind) {
    case "speaker":
      return <SpeakerDialog line={line} speakers={speakers} addNew={dialog.addNew} onClose={close} />;
    case "term":
      return (
        <GlossaryDialog
          open
          onOpenChange={(open) => !open && close()}
          draft={dialog.draft}
          onSaved={(_, hasEffect) =>
            showNotice(
              { level: "success", title: t("Added to the glossary"), message: null, code: null },
              hasEffect && canRetranslate(line)
                ? { label: t("Translate line again"), onClick: () => controls.retranslate(line) }
                : undefined,
            )
          }
        />
      );
    case "replace":
      return (
        <ConfirmDialog
          open
          onOpenChange={(open) => !open && close()}
          title={t("Replace your translation?")}
          description={t("You have written this translation yourself. A new one takes its place, and yours is lost.")}
          confirmLabel={t("Translate again")}
          onConfirm={() => void controls.translate(line)}
        />
      );
  }
}
