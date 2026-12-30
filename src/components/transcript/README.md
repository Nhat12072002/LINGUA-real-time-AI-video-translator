# Transcript parts

See them with `npm run preview:ui` under "Building blocks" and "Transcript parts".

A stored session (history, studio):

```tsx
const { data, error, reload, onChange, onSpeaker } = useStoredSession(sessionId);
const search = useTranscriptSearch();
if (error && !data) return <ErrorNotice error={error} onRetry={reload} />;
if (!data) return <TranscriptSkeleton />;
return (
  <>
    <TranscriptSearch search={search} />
    <ExportDialog sessionId={sessionId} trigger={<Button icon={Download}>{t("Export")}</Button>} />
    <div className="min-h-0 flex-1">
      <StoredTranscript segments={data.segments} speakers={data.speakers} {...{ search, onChange, onSpeaker }} />
    </div>
  </>
);
```

The running session (live translator): `<LiveTranscript search={search} />`. It reads the stores and needs no data.

| Component or hook | Props | Purpose |
| --- | --- | --- |
| `LiveTranscript` | `density?` (`"comfortable"`), `search?`, `empty?`, `onActiveChange?(id)`, `ref?` | Lines of the running or the last session. Follows the newest line until the user scrolls up |
| `StoredTranscript` | the same, `density?` (`"compact"`), and `segments`, `speakers`, `onChange(line)`, `onSpeaker(speaker)` | Lines from an array, in the order of the dialogue. It may be a part of the session |
| `TranscriptSkeleton` | | Place of a stored transcript that is loading |
| `useStoredSession(id)` | | Everything from `useAsync` with the `SessionDetail` as `data`, plus `onChange` and `onSpeaker`. Follows the events too, so a session that still runs stays current |
| `useTranscriptSearch()` | | Connects a search field with one list |
| `TranscriptSearch` | `search`, `className?` | Search field with the number of matching lines. Ctrl+F goes to it, Enter and Shift+Enter go from match to match |
| `ExportDialog` | `sessionId`, and `trigger?` or `open?` with `onOpenChange?(open)` | Format, content, preview, "Save file" and "Copy" |
| `SpeakerName` | `speaker`, `className?` | Name with a dot in the colour of the speaker |
| `speakerColor(number)` | | The colour alone. Use it only next to the name |

Good to know:

- A transcript fills its parent, which needs a height: `min-h-0 flex-1` in a column, or `Page layout="fill"`. In compact density the columns appear when the list itself is at least 672 px wide.
- Everything a user can do with a line is built in: copy, edit, translate again, play the voice, change the speaker, add to the glossary. Errors are shown in place or as a toast.
- `onChange` gets a line as the backend has saved it. Put it into your data, or the row keeps its old text. `useStoredSession` does that. A live transcript needs no callback, because its changes arrive as events.
- Keep the line objects of `segments`. A row draws only when its object is another one, so never copy all lines for one change.
- `onActiveChange` tells which row has the focus or had it last. The other way round, `ref.current.goTo(id)` brings a line on screen and gives its row the focus.
- Keys on a row: arrows, Home and End move, Enter or F2 edits, Space plays and stops the voice, Ctrl+C copies the translation.
