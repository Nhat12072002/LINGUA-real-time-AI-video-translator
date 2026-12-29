# Providers

Accounts and servers, and who does which job. A **provider** is a kind of service, a **connection** is one configured account
or server. See the parts with `?gallery&section=` and `connections`, `recognition`, `translation`, `speech`, `matrix` or `needs`
in the preview.

| Component | Props | Purpose |
| --- | --- | --- |
| `ConnectionList` (`connection-list`) | none | Panel with all connections: state, test, edit, delete, "Add provider" |
| `ServiceChoice` (`service-choice`) | `service` | Who does one job, and with which model. Saves at once. Its rows reach the edges: `<Panel title="…" padded={false}><ServiceChoice service="translation"/></Panel>` |
| `SetupNeed` (`setup-need`) | `state`, `offerChoice?`, `className?` | "This job is not ready" with the shortest way out. `useSetup().missing.map((state) => <SetupNeed key={state.service} state={state}/>)`. Draws nothing when the job is ready. `offerChoice={false}` where the list of providers is visible already |
| `ConnectionDialog` (`connection-dialog`) | `open`, `onOpenChange`, `connection?`, `service?`, `onSaved?` | Adds a connection, or edits `connection`. `service` offers only providers that can do this job |
| `CapabilityMatrix` (`capability-matrix`) | `service?` | What each provider can do. With `service` only this job, without it a switch. `<Panel title="…"><CapabilityMatrix/></Panel>` |
| `SpokenLanguageNote` (`detected-languages`) | none | What "Auto detect" can do with the chosen recognition: the languages it tells apart, or why the user has to choose. Belongs below `LanguagePair` |
| `ProviderMark`, `PlaceBadge`, `PrivacyNote` (`provider-mark`) | see the file | Tile, "Cloud" or "On this computer", and the sentence about what is sent where |

| Hook or function (`services`) | Result |
| --- | --- |
| `SERVICES`, `JOB_WORDS[service]` | The three jobs in the order of the pipeline, and their `label`, `name` inside a sentence, `icon` and settings `section`. `tr` shows the words |
| `nameJobs(services)`, `joinWords(names)` | "recognition, translation and voice", in the language of LINGUA. `"or"` and `"plain"` make other lists |
| `chosenService(settings, service)` | The `ServiceChoice` of a job |
| `chooseService(service, { connectionId, model })` | Selects a connection for a job and saves it. `model: null` is the default |
| `useConnection(id)`, `useProvider(kind)` | The connection, or the description of its provider |
| `connectionName(connection)` | Its name on screen. The user has named most of them, and the built-in ones have a translated name |
| `isLocal(connection, provider)` | True when nothing leaves this computer, also for a server on `localhost` |
| `canDo(connection, provider, service)` | True when the connection can do a job right away. A server can do only the jobs for which the user has chosen a model |

`useLanguageProblems(provider, service, model)` (`language-support`) says which of the chosen languages a provider does not know, and who does.
`useDetectedLanguages()` (`language-support`) has the languages that the chosen recognition tells apart by itself.
`useChosenCapabilities(service)` (`chosen-capabilities`) says what the chosen provider can do right now.
`useTranslatorCapability(capability)` (`chosen-capabilities`) says whether the translator in use has it, for example the glossary, and what helps when it does not.
`useServiceModels(kind, service, connection)` (`use-service-models`) asks the account for its models.

## Rules

- A key lives only in the open form. It is sent once and forgotten when the form is saved or closed.
- A stored key is only for the server for which it was entered. With another address the form asks for a new one. Where a
  key is not needed, the user can remove it: the form then sends an empty text, while `null` keeps the stored key.
- Messages about keys, credit and addresses come from the `AppError` of the backend. The form only finds the field they belong to.
- What a provider can do comes from its descriptor, and what the chosen one can do right now from `useChosenCapabilities`:
  on this computer that depends on the models. Only the words for it are in `capabilities.ts`.
