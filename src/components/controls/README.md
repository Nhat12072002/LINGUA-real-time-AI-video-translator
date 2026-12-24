# Session controls

Every control reads and saves its setting by itself, so a page only places it. See them all with `npm run preview:ui`
under "Building blocks", section "Session controls".

Each one has two shapes:

- **Row** (default) for the settings: `<Panel title="Sound" padded={false}><CaptureSourceSetting /></Panel>`
- **`compact`** for a narrow sidebar: `<div className="flex flex-col gap-3.5"><CaptureSourceSetting compact /></div>`.
  It leaves out what a setting does and keeps every limit that the user has to know.

| Component | Props | Purpose |
| --- | --- | --- |
| `CaptureSourcePicker` | `label`, `className` | Only the button with its list, for the top bar. Needs `label` when it stands alone |
| `CaptureSourceSetting` | `compact` | The same with its explanation and with the warnings of the running engine |
| `OutputDeviceSetting` | `compact` | Where the translated voice plays. Says so when the chosen device is not connected |
| `OriginalSoundSetting` | `compact` | Keep, lower or mute the original, and how loud it stays |
| `ModeControl` | `compact` | Three modes and three switches for the same `settings.features` |
| `LatencyModeSetting` | `compact` | Speed or accuracy |
| `VoiceSensitivitySetting` | `compact` | The opposite of `voiceThreshold`: more sensitivity hears quieter voices |
| `LivePreviewSetting` | `compact` | Off and explained while the recognition does not run on this computer |
| `SpeakersSetting` | `compact` | Tell speakers apart |
| `TranslationStyleSetting` | `compact` | Explains itself when the provider has no styles |
| `ContextLinesSetting` | `compact` | Earlier lines for the translator, 0 to 20. The model on this computer reads up to 6 |
| `OverlayControls` | `compact` | Show, lock, let clicks through, reset the position |
| `ShortcutRows` | | All shortcuts, one row each. There is no compact shape |
| `ShortcutRow` | `action` | One shortcut |

To build another control:

| Part | Props | Purpose |
| --- | --- | --- |
| `Setting` | `label`, `description`, `note`, `error`, `compact`, `inline`, `stacked` | One setting in both shapes. `note` is always visible, `description` only in a row |
| `Caution` | | A limit or a consequence, with a warning sign |
| `ChoiceCards` | `value`, `options`, `onChange`, `label`, `bleed`, `className` | Few choices with a picture each. `bleed` lets the picture reach the edges |
| `useAudioApps`, `useAudioDevices` | | The lists of Windows, read again when the window gets the focus |

Good to know:

- Shortcuts are read from `KeyboardEvent.keyCode`, because Windows registers a shortcut by this number. `code` names the
  place of a key, so on a German keyboard Ctrl+Z would be saved as Ctrl+Y.
- `OriginalSoundSetting` stays usable while the translated voice is off, and says that it has no effect then.
- `ShortcutRow` saves without `updateSettings`, because an error belongs in the row and not in a toast.

# Subtitle appearance

In `src/components/subtitles/`, next to `SubtitleView`, which draws all subtitles of LINGUA.

| Component | Props | Purpose |
| --- | --- | --- |
| `SubtitleAppearance` | `className` | The full form with presets and "Reset to default". Brings its own panels, so do not put it into one |
| `SubtitleQuickSettings` | | The most used settings for a sidebar, with the way to the full form |
| `SubtitlePresets` | `className` | Only the finished looks as pictures |
| `SubtitleStage` | `className` | The subtitles over a dark or bright film, with the line breaks of the subtitle window |
| `…Setting` in `fields.tsx` | some `compact` | The single settings, to arrange them in another way |

```tsx
<div className="grid grid-cols-2 items-start gap-5">
  <SubtitleAppearance />
  <SubtitleStage className="sticky top-5" />
</div>
```

- A slider shows its value in every `SubtitleStage` and `SubtitlePresets` while it moves, and saves it on release.
  `preview.ts` holds the value in between. The subtitle window itself changes on release.
- "Undo" after a preset brings back only what the preset changed. After "Reset to default" it brings back everything.
- A preset changes font, weight, colours, outline and background. Size, layout and timing stay, because they depend on the
  screen and the reader. Add a preset in `appearance.ts`; the tests check that its font has the weight.
- A new font needs all Vietnamese letters in every listed weight. Many Windows fonts lack some.
