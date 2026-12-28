# Glossary parts

| Component | Props | Purpose |
| --- | --- | --- |
| `GlossaryDialog` | `open`, `onOpenChange(open)`, `entry?`, `draft?`, `onSaved?(entry, hasEffect)` | Creates an entry, or edits `entry`. `draft` fills the fields of a new one, for example the selected words and their languages |
| `kindLabel(kind)` | | The name of a kind, as the dialog shows it |
| `toInput(entry)` | | What `ipc.saveGlossaryEntry` takes to save a changed entry again |

- The dialog saves through `save_glossary_entry`, shows errors itself and closes when the entry is saved. `onSaved` gets the entry as the backend has stored it, and whether translations use it now.
- It returns the focus to the element that had it before.
- Every opening starts with fresh fields. Set `entry` before or together with `open`.
- An entry of the kind `keep_original` has no field for the translation. Its `targetTerm` is the same as its `sourceTerm`.
