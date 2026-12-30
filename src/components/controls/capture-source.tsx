import { Check, ChevronDown, CircleAlert, LayoutGrid, Mic, RotateCw, TriangleAlert, Volume2 } from "lucide-react";
import { DropdownMenu as Radix } from "radix-ui";
import { type ReactNode, useId, useState } from "react";
import { Badge } from "@/components/ui/badge";
import { FieldBoundary, useFieldProps } from "@/components/ui/field";
import { controlLook } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/progress";
import { sentenceGap, t } from "@/i18n";
import { fromBackend } from "@/i18n/backend";
import { cn } from "@/lib/cn";
import type { AsyncData } from "@/lib/useAsync";
import { useBackend } from "@/stores/backend";
import { useSession } from "@/stores/session";
import { useSection } from "@/stores/settings";
import type { AppError, AudioApp, AudioDevice, CaptureSource } from "@/types";
import { findApp, useAudioApps, useAudioDevices } from "./audio";
import { AppIcon, DeviceIcon } from "./device-icon";
import { Caution, type CompactProps, Setting } from "./setting";

interface Choice {
  /** Unique in the list. */
  key: string;
  source: CaptureSource;
  icon: ReactNode;
  label: string;
  /** Second line in the list. */
  detail?: ReactNode;
  isDefault?: boolean;
}

const allApplications = (): Choice => ({
  key: "system",
  source: { type: "system" },
  icon: <LayoutGrid aria-hidden />,
  label: t("All applications"),
  detail: t("Everything this computer plays"),
});

function describeApp({ peak, muted, volume, deviceName }: AudioApp): ReactNode {
  // Windows applies the volume of an application before LINGUA can hear it.
  if (muted || volume === 0) return <Caution>{t("Muted in Windows, so LINGUA cannot hear it")}</Caution>;
  if (peak === 0) return t("Silent right now");
  return deviceName ? t("Playing on {device}", { device: deviceName }) : t("Playing##an application");
}

const fromApp = (app: AudioApp): Choice => ({
  key: `app:${app.processId}`,
  source: { type: "application", processId: app.processId, executable: app.executable, name: app.name },
  icon: <AppIcon icon={app.icon} />,
  label: app.name,
  detail: describeApp(app),
});

function appChoices(apps: readonly AudioApp[], source: CaptureSource): Choice[] {
  const choices = apps.map(fromApp);
  if (source.type !== "application" || findApp(apps, source)) return choices;
  // The saved choice stays visible, also while the application is closed.
  const gone = { key: "app:gone", source, icon: <AppIcon icon={null} />, label: source.name };
  return [{ ...gone, detail: t("Not open, or it has not played anything yet") }, ...choices];
}

function deviceChoices(devices: readonly AudioDevice[], source: CaptureSource): Choice[] {
  const choices = devices
    .filter((device) => device.kind === "playback")
    .map((device): Choice => ({
      key: `device:${device.id}`,
      source: { type: "device", deviceId: device.id },
      icon: <DeviceIcon formFactor={device.formFactor} />,
      label: device.name,
      isDefault: device.isDefault,
    }));
  if (source.type !== "device" || choices.some(({ key }) => key === `device:${source.deviceId}`)) return choices;
  const gone = { key: `device:${source.deviceId}`, source, icon: <Volume2 aria-hidden />, label: t("Unknown device") };
  return [{ ...gone, detail: t("Not connected right now") }, ...choices];
}

function microphoneChoices(devices: readonly AudioDevice[], source: CaptureSource): Choice[] {
  const microphones = devices.filter((device) => device.kind === "recording");
  const icon = <Mic className="text-warning" aria-hidden />;
  const standard: Choice = {
    key: "microphone",
    source: { type: "microphone", deviceId: null },
    icon,
    label: t("Default microphone"),
    detail: microphones.find((device) => device.isDefault)?.name ?? t("The one that is chosen in Windows"),
  };
  const choices = microphones.map(({ id, name }): Choice => ({
    key: `microphone:${id}`,
    source: { type: "microphone", deviceId: id },
    icon,
    label: name,
  }));
  const saved = source.type === "microphone" ? source.deviceId : null;
  const known = saved === null || choices.some(({ key }) => key === `microphone:${saved}`);
  const gone = { key: `microphone:${saved}`, source, icon, label: t("Unknown microphone") };
  return [standard, ...(known ? [] : [{ ...gone, detail: t("Not connected right now") }]), ...choices];
}

function keyOf(source: CaptureSource, apps: readonly AudioApp[]): string {
  switch (source.type) {
    case "system":
      return "system";
    case "application":
      return `app:${findApp(apps, source)?.processId ?? "gone"}`;
    case "device":
      return `device:${source.deviceId}`;
    case "microphone":
      return source.deviceId === null ? "microphone" : `microphone:${source.deviceId}`;
  }
}

/** The name while the lists are still loading. */
function provisional(source: CaptureSource): Pick<Choice, "icon" | "label"> {
  switch (source.type) {
    case "system":
      return allApplications();
    case "application":
      return { icon: <AppIcon icon={null} />, label: source.name };
    case "device":
      return { icon: <Volume2 aria-hidden />, label: t("One playback device") };
    case "microphone":
      return { icon: <Mic className="text-warning" aria-hidden />, label: t("Microphone") };
  }
}

/** What the engine has to say about the source it uses now, for example that it had to take another one. */
const useCaptureWarning = () => {
  const { active } = useSession();
  const warning = useBackend((backend) => backend.status.capture?.warning ?? null);
  return active ? fromBackend(warning) : null;
};

/**
 * What LINGUA listens to, as a button with a list. Works in a bar, in a sidebar and in a row of the settings.
 * The lists are loaded again whenever they are opened. `label` is for a picker that stands alone, without a `Field`.
 */
export function CaptureSourcePicker({ label, className }: { label?: string; className?: string }) {
  const field = useFieldProps({ label, showsValue: true });
  const [{ source }, setAudio] = useSection("audio");
  const devices = useAudioDevices();
  const apps = useAudioApps();
  const [open, setOpen] = useState(false);
  const warning = useCaptureWarning();

  const groups = {
    apps: apps.data && appChoices(apps.data, source),
    devices: devices.data && deviceChoices(devices.data, source),
    microphones: devices.data && microphoneChoices(devices.data, source),
  };
  const all = allApplications();
  const choices = [all, ...(groups.apps ?? []), ...(groups.devices ?? []), ...(groups.microphones ?? [])];
  const selected = keyOf(source, apps.data ?? []);
  const shown = choices.find((choice) => choice.key === selected) ?? provisional(source);
  const name = field["aria-label"];

  return (
    <Radix.Root
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        if (!next) return;
        devices.reload();
        apps.reload();
      }}
    >
      <Radix.Trigger
        {...field}
        aria-label={name && t("{label}: {value}", { label: name, value: shown.label })}
        title={warning ?? undefined}
        className={cn(
          controlLook,
          "flex h-8.5 w-full min-w-0 items-center gap-2 rounded-md pr-2.5 pl-3 text-left text-sm",
          // A container has no width of its own, and in a bar the name decides how wide the button is.
          !label && "@container",
          className,
        )}
      >
        <span className="flex shrink-0 text-ink-2 [&_svg]:size-4">{shown.icon}</span>
        <span className="min-w-0 flex-1 truncate">{shown.label}</span>
        {source.type === "microphone" && !label && (
          // In a narrow place the name is more useful, and the icon says the same.
          <Badge tone="warning" className="hidden @xs:inline-flex">
            {t("Microphone")}
          </Badge>
        )}
        {warning && label && <TriangleAlert className="size-3.5 shrink-0 text-warning" aria-label={warning} />}
        <ChevronDown className="size-3.5 shrink-0 text-ink-3" aria-hidden />
      </Radix.Trigger>
      <Radix.Portal>
        <Radix.Content
          // The trigger has the id of its field, so Radix cannot name the list after it.
          aria-labelledby={undefined}
          aria-label={t("Audio sources")}
          align="start"
          sideOffset={6}
          collisionPadding={8}
          loop
          className="fade-in-0 zoom-in-98 z-50 max-h-[min(520px,var(--radix-dropdown-menu-content-available-height))] w-[max(340px,var(--radix-dropdown-menu-trigger-width))] max-w-[calc(100vw-16px)] animate-in overflow-y-auto rounded-lg bg-popup p-1 shadow-popup duration-120"
        >
          <FieldBoundary>
            {warning && (
              <p className="mx-1 mt-1 mb-1.5 rounded-md bg-warning/10 px-2.5 py-2 text-xs">
                <Caution>{warning}</Caution>
              </p>
            )}
            <Radix.RadioGroup
              value={selected}
              onValueChange={(key) => {
                const choice = choices.find((other) => other.key === key);
                if (choice) void setAudio({ source: choice.source });
              }}
            >
              <Row choice={all} />
              <Group
                title={t("One application")}
                choices={groups.apps}
                request={apps}
                empty={t("No application has played anything yet. Start the video, then open this list again.")}
              />
              <Group
                title={t("One playback device")}
                choices={groups.devices}
                request={devices}
                empty={t("Windows reports no playback device.")}
              />
              <Group
                title={t("Microphone")}
                hint={t("Hears the room instead of the video")}
                choices={groups.microphones}
                request={devices}
              />
            </Radix.RadioGroup>
          </FieldBoundary>
        </Radix.Content>
      </Radix.Portal>
    </Radix.Root>
  );
}

interface GroupProps {
  title: string;
  hint?: string;
  choices: Choice[] | undefined;
  request: Pick<AsyncData<unknown>, "error" | "reload">;
  empty?: string;
}

function Group({ title, hint, choices, request, empty }: GroupProps) {
  const titleId = useId();
  return (
    <Radix.Group aria-labelledby={titleId} className="mt-1 border-line border-t pt-1">
      <Radix.Label className="flex items-baseline justify-between gap-3 px-2.5 pt-1.5 pb-1 text-2xs text-ink-3">
        <span id={titleId} className="font-medium">
          {title}
        </span>
        {hint && <span className="truncate">{hint}</span>}
      </Radix.Label>
      {request.error && <Failure error={request.error} onRetry={request.reload} />}
      {!choices && !request.error && <Placeholder />}
      {choices?.length === 0 && <p className="px-2.5 pt-0.5 pb-2 text-ink-2 text-xs">{empty}</p>}
      {choices?.map((choice) => (
        <Row key={choice.key} choice={choice} />
      ))}
    </Radix.Group>
  );
}

/** The retry is an entry of the list, because the arrow keys reach nothing else in a menu. */
const Failure = ({ error, onRetry }: { error: AppError; onRetry: () => void }) => (
  <>
    <p role="alert" className="flex gap-2.5 px-2.5 pt-0.5 pb-1 text-xs">
      <CircleAlert className="mt-px size-4 shrink-0 text-danger" aria-hidden />
      <span className="min-w-0">
        {fromBackend(error.message)}
        {sentenceGap()}
        <span className="text-ink-2">{fromBackend(error.hint)}</span>
      </span>
    </p>
    <Radix.Item
      onSelect={(event) => {
        event.preventDefault();
        onRetry();
      }}
      className="flex min-h-8 select-none items-center gap-2.5 rounded-md px-2.5 text-sm outline-none data-highlighted:bg-hover"
    >
      <RotateCw className="size-4 text-ink-2" aria-hidden />
      {t("Try again")}
    </Radix.Item>
  </>
);

/** Appears only when the answer takes longer than a moment. */
const Placeholder = () => (
  <div className="fade-in-0 fill-mode-backwards animate-in px-2.5 py-2 [animation-delay:250ms]">
    <Skeleton className="h-4 w-3/5" />
  </div>
);

function Row({ choice: { key, icon, label, detail, isDefault } }: { choice: Choice }) {
  return (
    <Radix.RadioItem
      value={key}
      textValue={label}
      className="flex min-h-8 select-none items-center gap-2.5 rounded-md px-2.5 py-1.5 text-sm outline-none data-highlighted:bg-hover"
    >
      <span className="flex shrink-0 text-ink-2 [&_svg]:size-4">{icon}</span>
      <span className="min-w-0 flex-1">
        <span className="flex items-center gap-2">
          <span className="truncate">{label}</span>
          {isDefault && <Badge>{t("Default")}</Badge>}
        </span>
        {detail && <span className="block truncate text-ink-3 text-xs">{detail}</span>}
      </span>
      <Radix.ItemIndicator className="shrink-0 text-accent">
        <Check className="size-4" aria-hidden />
      </Radix.ItemIndicator>
    </Radix.RadioItem>
  );
}

function explain(source: CaptureSource): string {
  switch (source.type) {
    case "system":
      return t("Everything this computer plays, on every device. LINGUA leaves out its own voice.");
    case "application":
      return t("Only {application}. Every other sound is ignored.", { application: source.name });
    case "device":
      return t(
        "Everything that plays on this device. If LINGUA speaks on the same device, it listens to all applications instead, so that it does not hear itself.",
      );
    case "microphone":
      return t("Your voice and everything else in the room. LINGUA does not listen while it speaks itself.");
  }
}

/** The picker with its label and what the current choice means. */
export function CaptureSourceSetting({ compact }: CompactProps) {
  const [{ source }] = useSection("audio");
  const warning = useCaptureWarning();
  return (
    <Setting
      compact={compact}
      label={t("Listen to")}
      description={explain(source)}
      note={warning && <Caution>{warning}</Caution>}
      stacked
    >
      <CaptureSourcePicker className={compact ? undefined : "max-w-120"} />
    </Setting>
  );
}
