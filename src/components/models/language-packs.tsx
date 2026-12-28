import { Check, Download, X } from "lucide-react";
import { onFirstClick } from "@/lib/click";
import { cn } from "@/lib/cn";
import { IconButton } from "@/components/ui/button";
import { ErrorNotice } from "@/components/ui/error-notice";
import { ExternalLink } from "@/components/ui/external-link";
import { formatBytes, formatLanguage } from "@/lib/format";
import { useBackend } from "@/stores/backend";
import type { LocalModel } from "@/types";
import { DeleteModel } from "./delete-model";
import { describeDownload } from "./describe";
import { cancelDownload, isActive, useDownload, useStartDownloads } from "./store";

interface PackProps {
  pack: LocalModel;
  language: string;
  /** One of the two languages that are chosen right now. */
  chosen: boolean;
  others: readonly LocalModel[];
}

function Pack({ pack, language, chosen, others }: PackProps) {
  const download = useDownload(pack.id);
  const { starting, start } = useStartDownloads();
  const active = !pack.installed && isActive(download);
  const percent =
    active && download.state === "downloading" && download.totalBytes > 0
      ? `${Math.floor((download.downloadedBytes / download.totalBytes) * 100)} %`
      : null;
  return (
    <li className="flex min-h-13 items-center gap-3 border-line border-t px-5 py-1.5 odd:border-r nth-[-n+2]:border-t-0">
      <Check className={cn("size-4 shrink-0", pack.installed ? "text-success" : "invisible")} aria-hidden />
      <div className="min-w-0 flex-1">
        <h3 className="truncate font-medium">{language}</h3>
        <p className="truncate text-ink-3 text-xs tabular-nums">
          {active
            ? (percent ?? describeDownload(download))
            : `${formatBytes(pack.downloadBytes)}${pack.installed ? ", installed" : chosen ? ", for your languages" : ""}`}
        </p>
      </div>
      {pack.installed ? (
        <DeleteModel model={pack} others={others} />
      ) : active ? (
        <IconButton
          icon={X}
          label={`Cancel the download of ${pack.name}`}
          onClick={onFirstClick(() => void cancelDownload(pack.id))}
        />
      ) : (
        <IconButton
          icon={Download}
          label={`Download ${pack.name}`}
          busy={starting}
          className={chosen ? "text-accent" : undefined}
          onClick={onFirstClick(() => void start([pack.id]))}
        />
      )}
    </li>
  );
}

function Failure({ pack }: { pack: LocalModel }) {
  const download = useDownload(pack.id);
  const { start } = useStartDownloads();
  if (pack.installed || download?.state !== "failed" || !download.error) return null;
  return <ErrorNotice compact error={download.error} onRetry={() => void start([pack.id])} className="mx-5 mt-3" />;
}

/**
 * The packs of the quick translation. They differ only in their language, so each gets a small cell instead of a row.
 * `others` are the installed models that translate without them.
 */
export function LanguagePacks({ packs, others }: { packs: readonly LocalModel[]; others: readonly LocalModel[] }) {
  const languages = useBackend((backend) => backend.languages);
  const source = useBackend((backend) => backend.settings.recognition.sourceLanguage);
  const target = useBackend((backend) => backend.settings.translation.targetLanguage);
  const cells = packs
    .map((pack) => {
      const code = pack.languages[0] ?? "en";
      return { pack, language: formatLanguage(code, languages), chosen: code === source || code === target };
    })
    // An installed pack stays where it is, so that nothing jumps when a download ends.
    .toSorted((a, b) => Number(b.chosen) - Number(a.chosen) || a.language.localeCompare(b.language, "en"));
  const [first] = packs;
  return (
    <>
      <ul className="grid grid-cols-2">
        {cells.map((cell) => (
          <Pack key={cell.pack.id} {...cell} others={others} />
        ))}
      </ul>
      <div className="border-line border-t pb-3">
        {packs.map((pack) => (
          <Failure key={pack.id} pack={pack} />
        ))}
        {first && (
          <p className="flex flex-wrap gap-x-4 px-5 pt-3 text-ink-3 text-xs">
            <span>Trained by Mozilla for the translation in Firefox</span>
            <span>{first.license}</span>
            <ExternalLink href={first.sourceUrl} className="text-ink-3 transition-colors duration-150 hover:text-ink">
              About these models
            </ExternalLink>
          </p>
        )}
      </div>
    </>
  );
}
