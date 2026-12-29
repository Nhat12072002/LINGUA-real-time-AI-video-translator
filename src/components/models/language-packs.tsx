import { Check, Download, X } from "lucide-react";
import { onFirstClick } from "@/lib/click";
import { cn } from "@/lib/cn";
import { IconButton } from "@/components/ui/button";
import { ExternalLink } from "@/components/ui/external-link";
import { interfaceLanguage, t } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { formatBytes, formatLanguage } from "@/lib/format";
import { useBackend } from "@/stores/backend";
import type { LocalModel } from "@/types";
import { DeleteModel } from "./delete-model";
import { describeDownload } from "./describe";
import { FailedDownload } from "./failed-download";
import { cancelDownload, isActive, useDownload, useStartDownloads } from "./store";

interface PackProps {
  pack: LocalModel;
  language: string;
  /** One of the two languages that are chosen right now. */
  chosen: boolean;
}

function Pack({ pack, language, chosen }: PackProps) {
  const download = useDownload(pack.id);
  const { starting, start } = useStartDownloads();
  const active = !pack.installed && isActive(download);
  const percent =
    active && download.state === "downloading" && download.totalBytes > 0
      ? t("{percent} %", { percent: Math.floor((download.downloadedBytes / download.totalBytes) * 100) })
      : null;
  const size = formatBytes(pack.downloadBytes);
  const name = fromBackend(pack.name);
  return (
    <li className="flex min-h-13 items-center gap-3 border-line border-t px-5 py-1.5 odd:border-r nth-[-n+2]:border-t-0">
      <Check className={cn("size-4 shrink-0", pack.installed ? "text-success" : "invisible")} aria-hidden />
      <div className="min-w-0 flex-1">
        <h3 className="truncate font-medium">{language}</h3>
        <p className="truncate text-ink-3 text-xs tabular-nums">
          {active
            ? (percent ?? describeDownload(download))
            : pack.installed
              ? t("{size}, installed", { size })
              : chosen
                ? t("{size}, for your languages", { size })
                : size}
        </p>
      </div>
      {pack.installed ? (
        <DeleteModel model={pack} />
      ) : active ? (
        <IconButton
          icon={X}
          label={t("Cancel the download of {name}", { name })}
          onClick={onFirstClick(() => void cancelDownload(pack.id))}
        />
      ) : (
        <IconButton
          icon={Download}
          label={t("Download {name}", { name })}
          busy={starting}
          className={chosen ? "text-accent" : undefined}
          onClick={onFirstClick(() => void start([pack.id]))}
        />
      )}
    </li>
  );
}

/** The packs of the quick translation. They differ only in their language, so each gets a small cell instead of a row. */
export function LanguagePacks({ packs }: { packs: readonly LocalModel[] }) {
  const languages = useBackend((backend) => backend.languages);
  const source = useBackend((backend) => backend.settings.recognition.sourceLanguage);
  const target = useBackend((backend) => backend.settings.translation.targetLanguage);
  const cells = packs
    .map((pack) => {
      const code = pack.languages[0] ?? "en";
      return { pack, language: formatLanguage(code, languages), chosen: code === source || code === target };
    })
    // An installed pack stays where it is, so that nothing jumps when a download ends.
    .toSorted(
      (a, b) => Number(b.chosen) - Number(a.chosen) || a.language.localeCompare(b.language, interfaceLanguage()),
    );
  const [first] = packs;
  return (
    <>
      <ul className="grid grid-cols-2">
        {cells.map((cell) => (
          <Pack key={cell.pack.id} {...cell} />
        ))}
      </ul>
      <div className="border-line border-t pb-3">
        {packs.map((pack) => (
          <FailedDownload key={pack.id} model={pack} named className="mx-5 mt-3" />
        ))}
        {first && (
          <p className="flex flex-wrap gap-x-4 px-5 pt-3 text-ink-3 text-xs">
            <span>{t("Trained by Mozilla for the translation in Firefox")}</span>
            <span>{first.license}</span>
            <ExternalLink href={first.sourceUrl} className="text-ink-3 transition-colors duration-150 hover:text-ink">
              {t("About these models")}
            </ExternalLink>
          </p>
        )}
      </div>
    </>
  );
}
