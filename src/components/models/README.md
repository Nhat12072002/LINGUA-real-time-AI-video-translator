# Models on this computer

Download, delete and choose the models that run inside LINGUA. All components share one list of models, which is loaded
when the first of them appears and stays up to date after downloads. See them with `?gallery&section=models` and
`?gallery&section=needs` in the preview.

| Component | Props | Purpose |
| --- | --- | --- |
| `LocalModels` (`local-models`) | none | The whole page part: used space, every model grouped by job, download, progress, delete. It brings its own panels, so do not put it into one |
| `DownloadPanel` (`download-panel`) | `modelIds`, `optionalIds?`, `className?` | "LINGUA needs 3 models, 2.1 GB" with one button for all of them. Give it `useSetup().missingModels` and `optionalModels`. The user can leave out the optional ones. It remembers finished models, so keep it mounted while the list gets shorter. Draws nothing for empty lists |
| `DownloadProgress` (`download-progress`) | `download`, `name`, `className?` | Bar, numbers and "cancel" of one active download |
| `FailedDownload` (`failed-download`) | `model`, `named?`, `className?` | Why the download of a model has failed, with "Try again" and "Remove". Draws nothing otherwise |
| `LanguagePacks` (`language-packs`) | `packs` | The packs of the quick translation as a compact list. The languages that the user has chosen come first |
| `SpeedOffer` (`speed-offer`) | `className?` | Offers with one click the models that work while somebody is still speaking, instant text and the packs for the chosen languages, and a voice that speaks nearly at once. Draws nothing when they are installed or do not exist, and stays away after "No, thanks" |
| `ModelFacts` (`model-facts`) | `model` | Size, languages, speed, quality, licence and origin in one line |

| Hook or function | Result |
| --- | --- |
| `useLocalModels()` (`store`) | `{ models, loading, error, reload }`. `models` is `null` until they are loaded |
| `useDownload(id)` (`store`) | The `DownloadProgress` of a model, or `undefined` |
| `isActive(download)` (`store`) | True while it waits, loads or is being checked |
| `useStartDownloads()` (`store`) | `{ starting, start(ids) }`. Shows its own errors |
| `cancelDownload(id)` (`store`) | Resolves to `false` when it failed. The user has been told then |
| `deleteModel(id)` (`store`) | Also removes what a failed download has left. Updates the list, the setup and the voices. Rejects with an `AppError`, for `ConfirmDialog` |
| `localChoice(backend, job)` (`local-translation`) | The id of the model that the user has chosen, `AUTOMATIC` or `QUICK_TRANSLATION`. `null` when another service does the job |
| `useLocalTranslation()` (`local-translation`) | `{ automatic, large }`: whether LINGUA chooses the model for every line, and whether the large one is installed. `null` when another service translates |
| `useModelSet(ids)` (`download-panel`) | `{ models, sum, error, reload }`: several downloads as one |
| `useDeclined()`, `decline(ids, wanted?)` (`declined`) | Ids of the optional models that the user does not want. They are remembered after LINGUA has ended |

Downloads run in the background and continue when a page is closed.
