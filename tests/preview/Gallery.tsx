/** Every building block in its states, to compare them side by side. */
import { Captions, Copy, Download, Ellipsis, FileText, Gauge, Mic, Pencil, Play, Star, Trash2, Volume2 } from "lucide-react";
import { type ReactNode, useState } from "react";
import { createRoot } from "react-dom/client";
import { LanguagePair } from "@/components/language-pair";
import { LanguageSelect } from "@/components/language-select";
import { Badge, StatusDot } from "@/components/ui/badge";
import { Button, IconButton } from "@/components/ui/button";
import { ColorField } from "@/components/ui/color-field";
import { Combobox } from "@/components/ui/combobox";
import { ConfirmDialog, Dialog } from "@/components/ui/dialog";
import { DropdownMenu } from "@/components/ui/dropdown-menu";
import { EmptyState } from "@/components/ui/empty-state";
import { ErrorNotice } from "@/components/ui/error-notice";
import { Field } from "@/components/ui/field";
import { Input, SearchInput, Textarea } from "@/components/ui/input";
import { Kbd } from "@/components/ui/kbd";
import { Panel, SettingRow, StatTile } from "@/components/ui/panel";
import { Popover } from "@/components/ui/popover";
import { Progress, Skeleton } from "@/components/ui/progress";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Select } from "@/components/ui/select";
import { Slider } from "@/components/ui/slider";
import { Spinner } from "@/components/ui/spinner";
import { Switch } from "@/components/ui/switch";
import { TabPanel, Tabs } from "@/components/ui/tabs";
import { Toaster } from "@/components/ui/toaster";
import { Tooltip, TooltipProvider } from "@/components/ui/tooltip";
import { showError, showSuccess } from "@/lib/notify";
import { followTheme } from "@/lib/theme";
import { start } from "@/stores/start";
import { appError } from "@/test/backend";
import { ControlsGallery } from "./ControlsGallery";
import { PROVIDER_SECTIONS } from "./ProvidersGallery";
import { TranscriptGallery } from "./TranscriptGallery";

const FONTS = ["Be Vietnam Pro", "Inter", "Segoe UI", "Arial", "Georgia"].map((name) => ({ value: name, label: name }));
const missingKey = appError("missing_api_key", "OpenAI needs an API key.", "Enter the key in the settings of LINGUA, under this provider.");

function Forms() {
  const [text, setText] = useState("https://api.example.com/v1");
  const [note, setNote] = useState("Nhân vật chính, luôn giữ nguyên tên riêng.");
  const [query, setQuery] = useState("lighthouse");
  const [font, setFont] = useState("Be Vietnam Pro");
  const [device, setDevice] = useState<string | null>(null);
  const [language, setLanguage] = useState<string | null>("de");
  return (
    <Panel title="Form" description="Fields find their label, help and error by themselves." className="col-span-1">
      <div className="flex flex-col gap-4">
        <SearchInput label="Search the transcript" value={query} onChange={setQuery} />
        <Field label="Endpoint" help="The address of a server that speaks the OpenAI interface.">
          <Input value={text} onChange={setText} />
        </Field>
        <Field label="API key" error="The key is too short.">
          <Input type="password" value="abc" onChange={() => {}} placeholder="Paste your key" />
        </Field>
        <Field label="Note" optional>
          <Textarea value={note} onChange={setNote} />
        </Field>
        <div className="grid grid-cols-2 gap-4">
          <Field label="Output device">
            <Select
              value={device}
              onChange={setDevice}
              options={[
                { value: null, label: "Follow Windows", description: "Changes with the default device" },
                { value: "a", label: "Speakers (Realtek High Definition Audio)" },
                { value: "b", label: "Headphones" },
              ]}
            />
          </Field>
          <Field label="Font">
            <Combobox value={font} onChange={setFont} options={FONTS} searchLabel="Search fonts" />
          </Field>
        </div>
        <Field label="Language">
          <LanguageSelect value={language} onChange={setLanguage} none={{ label: "Any language" }} />
        </Field>
      </div>
    </Panel>
  );
}

function SettingsRows() {
  const [on, setOn] = useState(true);
  const [size, setSize] = useState(30);
  const [mode, setMode] = useState("balanced");
  const [color, setColor] = useState("#FFFFFF");
  return (
    <Panel title="Settings" padded={false}>
      <SettingRow label="Live preview" description="Show the original text while a sentence is still being spoken.">
        <Switch checked={on} onChange={setOn} />
      </SettingRow>
      <SettingRow label="Tell speakers apart" icon={Mic} description="Works on this computer for every provider.">
        <Switch checked={false} onChange={() => {}} />
      </SettingRow>
      <SettingRow label="Text size">
        <Slider value={size} min={14} max={72} onChange={setSize} format={(value) => `${value} px`} />
      </SettingRow>
      <SettingRow label="Speed or accuracy">
        <SegmentedControl
          value={mode}
          onChange={setMode}
          size="sm"
          options={[
            { value: "low_latency", label: "Fast" },
            { value: "balanced", label: "Balanced" },
            { value: "accuracy", label: "Accurate" },
          ]}
        />
      </SettingRow>
      <SettingRow label="Text colour">
        <ColorField value={color} onChange={setColor} presets={["#FFFFFF", "#FFE08A", "#A8F0E6"]} />
      </SettingRow>
      <SettingRow label="Shortcut" description="Press a key combination to change it.">
        <Kbd keys="Ctrl+Shift+S" />
      </SettingRow>
      <SettingRow label="Languages" stacked>
        <LanguagePair className="w-full" />
      </SettingRow>
    </Panel>
  );
}

function Row({ children }: { children: ReactNode }) {
  return <div className="flex flex-wrap items-center gap-3">{children}</div>;
}

function Buttons() {
  return (
    <Panel title="Buttons and marks">
      <div className="flex flex-col gap-4">
        <Row>
          <Button variant="primary" icon={Play} size="lg">
            Start translating
          </Button>
          <Button variant="primary">Save</Button>
          <Button icon={Download}>Export</Button>
          <Button variant="ghost">Cancel</Button>
          <Button variant="danger" icon={Trash2}>
            Delete
          </Button>
        </Row>
        <Row>
          <Button variant="primary" size="sm" busy>
            Testing
          </Button>
          <Button size="sm" icon={Copy}>
            Copy
          </Button>
          <Button disabled>Disabled</Button>
          <IconButton icon={Star} label="Add to favourites" pressed={false} />
          <IconButton icon={Pencil} label="Edit" variant="secondary" shortcut="F2" />
          <IconButton icon={Trash2} label="Nothing to delete" disabled />
          <Tooltip label="Opens and closes" shortcut="Ctrl+Shift+H">
            <Button size="sm">Tooltip</Button>
          </Tooltip>
          <DropdownMenu
            trigger={<IconButton icon={Ellipsis} label="More" />}
            items={[
              { label: "Rename", icon: Pencil, shortcut: "F2", onSelect: () => {} },
              { label: "Show speakers", checked: true, onSelect: () => {} },
              "separator",
              { label: "Delete", icon: Trash2, danger: true, onSelect: () => {} },
            ]}
          />
          <Popover label="Details" trigger={<Button size="sm">Popover</Button>}>
            Measured over the last 50 lines.
          </Popover>
        </Row>
        <Row>
          <Badge>Local</Badge>
          <Badge tone="accent">Recommended</Badge>
          <Badge tone="teal">Playing</Badge>
          <Badge tone="success">Installed</Badge>
          <Badge tone="warning">Needs a key</Badge>
          <Badge tone="danger">Failed</Badge>
          <StatusDot tone="success" label="Ready" />
          <StatusDot tone="teal" active label="Listening" />
          <StatusDot tone="danger" label="Failed" />
          <Spinner label="Loading" />
          <Kbd keys="Ctrl+Shift+S" />
        </Row>
        <Progress value={0.42} label="Supertonic 3" />
        <Progress value={null} label="Unpacking" />
        <div className="flex items-center gap-3">
          <Skeleton className="size-9 rounded-full" />
          <div className="flex flex-1 flex-col gap-2">
            <Skeleton className="h-3 w-2/5" />
            <Skeleton className="h-3 w-4/5" />
          </div>
        </div>
      </div>
    </Panel>
  );
}

function Messages() {
  const [tab, setTab] = useState("lines");
  const [open, setOpen] = useState(false);
  return (
    <Panel title="Messages and views">
      <div className="flex flex-col gap-4">
        <Row>
          <Button onClick={() => showError(missingKey)}>Error toast</Button>
          <Button onClick={() => showSuccess("Subtitles exported", "Documents\\LINGUA\\The Lighthouse Keeper.srt")}>
            Success toast
          </Button>
          <Dialog
            trigger={<Button>Dialog</Button>}
            title="Add a provider"
            description="The key stays in Windows Credential Manager."
            footer={
              <>
                <Button variant="ghost">Test connection</Button>
                <Button variant="primary">Save</Button>
              </>
            }
          >
            <div className="flex flex-col gap-4">
              <Field label="Name">
                <Input value="OpenAI" onChange={() => {}} />
              </Field>
              <Field label="Language">
                <LanguageSelect value="vi" onChange={() => {}} />
              </Field>
            </div>
          </Dialog>
          <Button onClick={() => setOpen(true)}>Confirm</Button>
          <ConfirmDialog
            open={open}
            onOpenChange={setOpen}
            title="Delete this session?"
            description="The transcript of “The Lighthouse Keeper, part 2” is deleted. This cannot be undone."
            confirmLabel="Delete session"
            danger
            onConfirm={() => Promise.reject(appError("database", "The database is locked.", "Try again in a moment."))}
          />
        </Row>
        <ErrorNotice error={missingKey} onRetry={() => {}} />
        <Tabs
          label="Views"
          value={tab}
          onChange={setTab}
          items={[
            { value: "lines", label: "Lines", icon: FileText, count: 214 },
            { value: "speakers", label: "Speakers", count: 3 },
            { value: "export", label: "Export" },
          ]}
        >
          <TabPanel value={tab}>
            <EmptyState
              icon={Captions}
              title="No lines yet"
              description="Start translating, and the dialogue appears here while you watch."
              action={<Button variant="primary">Open Live Translator</Button>}
              className="py-6"
            />
          </TabPanel>
        </Tabs>
      </div>
    </Panel>
  );
}

function Gallery() {
  const [transcript, setTranscript] = useState(false);
  if (transcript) return <TranscriptGallery />;
  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto max-w-300 px-8 pt-8">
        <Button size="sm" onClick={() => setTranscript(true)}>
          Transcript parts
        </Button>
      </div>
      <div className="mx-auto grid max-w-300 grid-cols-2 items-start gap-5 p-8">
        <div className="col-span-2 grid grid-cols-4 gap-4">
          <StatTile icon={Gauge} label="Average delay" value="1.4 s" hint="From speech to subtitle" />
          <StatTile icon={Volume2} label="Listening time" value="14 h 22 min" hint="In 23 sessions" />
          <StatTile label="Lines" value="5,312" />
          <StatTile label="Donaudampfschifffahrtsgesellschaft" value="41,870 Übersetzungen" hint="Một dòng chữ rất dài để thử" />
        </div>
        <Forms />
        <SettingsRows />
        <Buttons />
        <Messages />
      </div>
      <ControlsGallery />
    </div>
  );
}

/** Parts that no page uses yet, about as wide as the settings: `?gallery&section=models`. */
const SECTIONS: Record<string, ReactNode> = { ...PROVIDER_SECTIONS };

function Section({ children }: { children: ReactNode }) {
  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto flex max-w-190 flex-col gap-5 p-8">{children}</div>
    </div>
  );
}

/** The language list needs the stores, so they run here as well. */
export async function showGallery() {
  followTheme();
  await start();
  const root = document.getElementById("root");
  if (!root) return;
  const section = SECTIONS[new URLSearchParams(window.location.search).get("section") ?? ""];
  createRoot(root).render(
    <TooltipProvider>
      {section ? <Section>{section}</Section> : <Gallery />}
      <Toaster />
    </TooltipProvider>,
  );
}
