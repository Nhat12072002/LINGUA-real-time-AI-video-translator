# Building blocks

They are made in the way of shadcn/ui: files of the project instead of a package, with the behaviour of Radix and the look of Tailwind. All of them share one interface, which shadcn/ui does not have.

See them all with `npm run preview:ui` under "Building blocks" (`?gallery`).
Take pictures with `node scripts/screenshots.mjs --scenario running --page live --out <folder>`; the first lines of the script list all options.

Every control takes `value` and `onChange(value)`, never an event. Inside `Field` or `SettingRow` a control finds its label by itself. Alone it needs `label`.

| Component | Purpose |
| --- | --- |
| `Button` | `variant`: `primary`, `secondary` (default), `ghost`, `danger`. `size`: `sm`, `md`, `lg`. `icon={Play}`, `busy` |
| `IconButton` | Button without text. `label` is the tooltip and the name. It explains itself also while `disabled` |
| `Input`, `Textarea` | Text. `start` and `end` take an icon or a unit |
| `SearchInput` | Search with a clear button. Escape clears it |
| `Field` | Label, help and error for one control in a form |
| `Select` | Up to about twelve choices. A value can be `null` |
| `Combobox` | Searchable list, for example models or fonts |
| `Switch` | On or off, with immediate effect |
| `Checkbox` | Takes part in what a button does later, for example what belongs to a download |
| `Slider` | `onChange` on release (save here), `onSlide` while it moves (preview), `format={(v) => `${v} px`}` |
| `SegmentedControl` | Two to four choices, all visible |
| `Tabs`, `TabPanel` | Views of the same subject |
| `Dialog` | `trigger` or `open`, `title`, `footer` |
| `ConfirmDialog` | Before anything that cannot be undone. Stays open until `onConfirm` has finished and shows its error |
| `Popover` | A few controls or details next to a button |
| `DropdownMenu` | `items={[{ label, icon, onSelect }, "separator", { label, danger: true, onSelect }]}` |
| `Tooltip` | Short explanation of one element that can take the focus |
| `Badge` | One or two words about a thing |
| `StatusDot` | State as a colour. Needs `label` when no text says the same |
| `Panel` | Surface with title and actions. `padded={false}` for rows and lists |
| `SettingRow` | One setting: `<Panel padded={false}><SettingRow label="…"><Switch …/></SettingRow></Panel>` |
| `StatTile` | One number with its name |
| `Progress` | `value` from 0 to 1, or `null` when the end is unknown |
| `Skeleton` | Place of content that is loading. Import it from `progress` |
| `Spinner` | Short waiting without a known size |
| `EmptyState` | Instead of an empty list: why it is empty, and what to do |
| `ExternalLink` | A page of a provider or a model, opened in the browser |
| `ErrorNotice` | An `AppError` in its place, with "Try again" or the way to the solution. It translates the texts of the backend |
| `Kbd` | `<Kbd keys="Ctrl+Shift+S"/>` |
| `ColorField` | Colour as `#RRGGBB`, with `presets` |
| `Toaster` | Mounted once by the application. Use `showError` and `showSuccess` |

Next to this folder: `Page` and `PageHeader` (frame of every page; `layout="fill"` for long lists), `LanguageSelect`, `LanguagePair`, `PairLabel`, `Flag`, `Avatar` (a speaker in a colour of its own), `Scene` (a film as decoration), `Waveform`, `LevelMeter`, `SessionClock`.

## State

| Need | Use |
| --- | --- |
| Read a setting | `useSettings((s) => s.general.theme)` |
| Read and change a section | `const [subtitles, setSubtitles] = useSection("subtitles")`, then `setSubtitles({ fontSize: 32 })` |
| Change several sections | `updateSettings((s) => ({ audio: { ...s.audio, … }, features: { … } }))` |
| Start, stop, state | `useSession()`. The running time is `<SessionClock/>` or `useElapsed()` |
| What is ready, what is missing or would help | `useSetup()`. It checks again on its own after every change |
| Lines on screen | `useLineIds()` for the list, `useLine(id)` inside each row, so that only a changed row renders |
| Anything else from the backend | `useBackend((b) => b.metrics)`. Return an existing value, or wrap the selector in `useShallow` |
| Data that is asked for | `useAsync(() => ipc.getSession(id), [id])`, with `{ keepData: true }` for searches |
| Open a page | `navigate({ page: "history", sessionId })`. The parameters are the props of the page component |
| Show an error without a place | `showError(error)`. Settings, start and stop do that already |

The setup page ends with `updateSection("general", { setupDone: true })` and `resetRouter({ page: "dashboard" })`.

## Rules

- **Surfaces**: `bg-bg` (page), `bg-surface` (panel), `bg-raised` (control), `bg-popup` (dialog, menu). Borders are `border-line`. No panel inside a panel.
- **Text**: `text-ink` for content, `text-ink-2` for descriptions, `text-ink-3` for details that may be missed.
- **Accent** (violet, `bg-accent-gradient` on the main button) marks the main action, the selection and the focus. One `primary` button in a view. **Teal** means that sound is live right now.
- **Colours of people**: `speakerColor(number)` and `colorOf(name)` in `avatar.tsx`, for speakers and voices only.
- `success`, `warning`, `danger` only for a state, never as decoration, and always with a word or an icon.
- **Sizes**: `text-sm` (13 px) is normal, `text-xs` for descriptions, `text-md` for panel titles and dialogue, `text-xl` for page titles. Nothing smaller than `text-2xs`. Only these sizes and the colours above exist.
- **Spacing**: 4 px grid. `gap-2` inside a group, `gap-4` between fields, `gap-5` between panels, `p-5` in a panel.
- **Corners**: `rounded-md` for controls, `rounded-lg` for panels, `rounded-xl` for dialogs.
- **Dialogue**: `<p lang={code} dir="auto" className="select-text">`. `lang` chooses the right font for Chinese and Japanese, `dir` handles Arabic. Text that a user would copy gets `select-text`.
- **Numbers that change** get `tabular-nums`. A missing measurement is `–` (`formatLatency(null)`), never zero.
- **Motion**: `duration-150 ease-out` for colours, nothing longer than 200 ms.
- **Words**: English, sentence case, no exclamation marks. A button says what it does: "Delete session", not "OK". Every text goes through `t` from `@/i18n`, and a component gets its labels translated.
