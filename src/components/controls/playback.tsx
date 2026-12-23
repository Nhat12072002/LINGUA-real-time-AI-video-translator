/** Where the translated voice plays, and what happens to the original sound meanwhile. */
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Select, type SelectOption } from "@/components/ui/select";
import { Slider } from "@/components/ui/slider";
import { useSection, useSettings } from "@/stores/settings";
import type { OriginalAudio } from "@/types";
import { useAudioDevices } from "./audio";
import { DeviceIcon } from "./device-icon";
import { Caution, type CompactProps, Setting } from "./setting";

export function OutputDeviceSetting({ compact }: CompactProps) {
  const [{ outputDeviceId }, setAudio] = useSection("audio");
  const { data, error, reload } = useAudioDevices();
  const devices = data?.filter((device) => device.kind === "playback");
  const standard = devices?.find((device) => device.isDefault);
  const missing = devices !== undefined && outputDeviceId !== null && !devices.some(({ id }) => id === outputDeviceId);

  const options: SelectOption<string | null>[] = [
    {
      value: null,
      label: "Windows default",
      description: standard ? `Now: ${standard.name}` : undefined,
      icon: <DeviceIcon formFactor={standard?.formFactor ?? "other"} />,
    },
    ...(devices ?? []).map(({ id, name, formFactor }) => ({
      value: id,
      label: name,
      icon: <DeviceIcon formFactor={formFactor} />,
    })),
  ];
  if (missing) options.push({ value: outputDeviceId, label: "Unknown device", icon: <DeviceIcon formFactor="other" /> });

  return (
    <Setting
      compact={compact}
      label="Play the voice on"
      description="The device for the translated voice. The video keeps its own."
      note={missing && <Caution>This device is not connected. The voice uses the Windows default instead.</Caution>}
      error={error?.message}
    >
      {/* The list has no event for "opened". It always gets the focus first. */}
      <div className="w-full min-w-0" onFocus={reload}>
        <Select
          value={outputDeviceId}
          options={options}
          onChange={(id) => void setAudio({ outputDeviceId: id })}
          placeholder="One playback device"
        />
      </div>
    </Setting>
  );
}

const CHOICES: { value: OriginalAudio; label: string }[] = [
  { value: "keep", label: "Keep" },
  { value: "duck", label: "Lower" },
  { value: "mute", label: "Mute" },
];

const MEANING: Record<OriginalAudio, string> = {
  keep: "The original stays as loud as it is, and the voice plays on top.",
  duck: "The original gets quieter only while LINGUA speaks.",
  mute: "You hear only LINGUA, from start to stop. It still understands the original.",
};

/** The volume mixer of Windows is the only way, and it does not reach everything. */
const LIMIT =
  "Programs that use a device exclusively, and sound from outside, for example over HDMI, keep their volume.";

const UNUSED = "This only matters while the translated voice is switched on.";

const percent = (value: number) => `${value}%`;

export function OriginalSoundSetting({ compact }: CompactProps) {
  const [{ source, originalAudio, duckLevel }, setAudio] = useSection("audio");
  const voice = useSettings((settings) => settings.features.voice);
  const choice = (disabled: boolean) => (
    <SegmentedControl
      value={originalAudio}
      options={CHOICES}
      onChange={(next) => void setAudio({ originalAudio: next })}
      disabled={disabled}
      stretch={compact}
      size={compact ? "sm" : "md"}
    />
  );
  if (source.type === "microphone") {
    return (
      <Setting compact={compact} label="Original sound" note="LINGUA cannot change how loud a room is, only programs.">
        {choice(true)}
      </Setting>
    );
  }
  const meaning = MEANING[originalAudio];
  const note = [!voice && UNUSED, compact && voice && meaning, originalAudio !== "keep" && LIMIT].filter(Boolean);
  return (
    <>
      <Setting
        compact={compact}
        label="Original sound"
        description={meaning}
        note={note.join(" ")}
      >
        {choice(false)}
      </Setting>
      {originalAudio === "duck" && (
        <Setting compact={compact} label="Lowered volume" description="How loud the original stays while LINGUA speaks.">
          <Slider
            value={Math.round(duckLevel * 100)}
            min={0}
            max={90}
            step={5}
            onChange={(value) => void setAudio({ duckLevel: value / 100 })}
            format={percent}
          />
        </Setting>
      )}
    </>
  );
}
