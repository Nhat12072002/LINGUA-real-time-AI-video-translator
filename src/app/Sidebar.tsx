import {
  AudioLines,
  BookA,
  Captions,
  History,
  LayoutDashboard,
  type LucideIcon,
  MicVocal,
  Settings,
} from "lucide-react";
import { IconButton } from "@/components/ui/button";
import { StatusDot } from "@/components/ui/badge";
import { Tooltip } from "@/components/ui/tooltip";
import { type Message, msg, t, tr } from "@/i18n";
import { cn } from "@/lib/cn";
import { useMediaQuery } from "@/lib/useMediaQuery";
import { useBackend } from "@/stores/backend";
import { navigate, type PageName, useRoute } from "@/stores/router";
import { useSession } from "@/stores/session";
import { ServiceStatus } from "./ServiceStatus";

/** Below this width the sidebar shows only icons. */
const NARROW = "(max-width: 1119px)";

const ITEMS: { page: Exclude<PageName, "setup">; label: Message; icon: LucideIcon }[] = [
  { page: "dashboard", label: msg("Dashboard"), icon: LayoutDashboard },
  { page: "live", label: msg("Live Translator"), icon: AudioLines },
  { page: "voices", label: msg("Voice Library"), icon: MicVocal },
  { page: "history", label: msg("Translation History"), icon: History },
  { page: "studio", label: msg("Subtitle Studio"), icon: Captions },
  { page: "glossary", label: msg("Glossary"), icon: BookA },
  { page: "settings", label: msg("Settings"), icon: Settings },
];

export function Sidebar() {
  const { page: current } = useRoute();
  const { running } = useSession();
  const version = useBackend((backend) => backend.version);
  const narrow = useMediaQuery(NARROW);
  return (
    <aside className={cn("flex shrink-0 flex-col justify-between pt-2 pb-3", narrow ? "w-15 px-2.5" : "w-60 px-3")}>
      <nav aria-label={t("Pages")}>
        <ul className="flex flex-col gap-1">
          {ITEMS.map(({ page, label, icon: Icon }) => (
            <li key={page}>
              <Tooltip label={narrow && tr(label)} side="right">
                <button
                  type="button"
                  aria-label={tr(label)}
                  aria-current={page === current ? "page" : undefined}
                  onClick={() => navigate({ page })}
                  className={cn(
                    "group relative flex h-9.5 w-full items-center gap-3 rounded-md font-medium text-ink-2 transition-colors duration-150 ease-out hover:bg-ink/5 hover:text-ink aria-[current=page]:bg-accent/14 aria-[current=page]:text-ink",
                    narrow ? "justify-center" : "px-3",
                  )}
                >
                  {page === current && (
                    <span aria-hidden className="absolute inset-y-2.5 left-0 w-0.75 rounded-full bg-accent" />
                  )}
                  <span className="relative">
                    <Icon className="size-4.5 group-aria-[current=page]:text-accent" strokeWidth={1.8} aria-hidden />
                    {narrow && page === "live" && running && (
                      <StatusDot tone="teal" className="-top-0.5 -right-1 absolute size-1.5" />
                    )}
                  </span>
                  {!narrow && <span className="flex-1 text-left">{tr(label)}</span>}
                  {!narrow && page === "live" && running && <StatusDot tone="teal" label={t("Listening")} />}
                </button>
              </Tooltip>
            </li>
          ))}
        </ul>
      </nav>
      <div className="flex flex-col gap-2">
        <ServiceStatus compact={narrow} />
        <div className={cn("flex items-center text-ink-3 text-xs", narrow ? "justify-center" : "justify-between pl-3")}>
          {!narrow && <span>{t("Version {version}", { version })}</span>}
          <IconButton
            icon={Settings}
            size="sm"
            // The only place for the version when there is no room for its text.
            label={narrow ? t("Open settings, version {version}", { version }) : t("Open settings")}
            side={narrow ? "right" : "top"}
            onClick={() => navigate({ page: "settings" })}
          />
        </div>
      </div>
    </aside>
  );
}
