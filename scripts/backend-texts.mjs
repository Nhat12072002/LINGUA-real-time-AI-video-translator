// Compares src/i18n/backend.json, the texts of the backend that the interface translates, with the Rust source.
//
//   node scripts/backend-texts.mjs    names the texts that the list lacks, and those that the source has no longer
//
// `{…}` stands for whatever the source puts in. Some sentences are put together from pieces. The list has them the
// way they arrive in the interface, and a piece is fine as long as one of these sentences is made of it.
import { readdirSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));

/** Where a text for people stands, besides whole sentences: the calls, the fields and the lists. */
const SHOWN = [
  /\b(AppError::(new|internal)|with_hint|with_key_advice|Notice::\w+|notice|problem(_once)?|report)\(/,
  // These put their argument into an error or into the description of the audio source.
  /\b(audio_error|bad|disk_error|info|missing|not_offered|(or_)?not_found|unusable|wasapi_error|windows_error)\(/,
  /\b(accent: |(description|detail|hint|label|message|summary|title|warning)(:| \+?=) )(Some\(|format!\()+$/,
  // The accents, tags and styles of the voices.
  /\b(tags: |(mixture|paradee|supertonic)\()&\[$/,
  / STYLES = &\[\(?$/,
  / (accent|tags) .*=> $/,
];

/** What goes into the log or into the database, and what only a programmer sees. */
const HIDDEN = new RegExp(
  "#!?\\[|\\b(tracing::\\w+!|(debug_)?assert\\w*!|panic!|unreachable!|env!|include_\\w+!|expect|" +
    "execute\\w*|prepare\\w*|query\\w*|pragma\\w*)\\(",
);

/** Sentences that the list leaves out, with the function or the constant where they stand. */
const EXCEPTIONS = [
  // They are written for a language model.
  "crates/lingua-providers/src/openai/speech.rs STYLES",
  "crates/lingua-providers/src/openai/speech.rs chat_body",
  "crates/lingua-providers/src/prompt.rs instructions",
  // Phrases that the quick translation knows, and what a voice says as a sample.
  "crates/lingua-local/src/translation/quick/phrases.rs FROM_ENGLISH",
  "crates/lingua-local/src/translation/quick/phrases.rs FROM_VIETNAMESE",
  "crates/lingua-app/src/preview.rs sample_text",
  // LINGUA cannot start. Windows shows the reason, because there is no window yet that could translate it.
  "crates/lingua-app/src/journal.rs new",
  "crates/lingua-app/src/outbox.rs new",
  "crates/lingua-local/src/download.rs download_client",
  "crates/lingua-providers/src/http.rs shared_client",
  "crates/lingua-store/src/db.rs folder_error",
  "crates/lingua-store/src/db.rs move_aside",
  "crates/lingua-store/src/db.rs open",
  "crates/lingua-store/src/schema.rs refuse_newer",
  "src/lib.rs NO_WINDOW",
  // Only the log file has it.
  "crates/lingua-local/src/download.rs run_queue",
  "crates/lingua-local/src/sound.rs with_engine",
  // Nobody is told about something that they have stopped themselves.
  "crates/lingua-types/src/error.rs cancelled",
];

/** The Rust source without its tests. */
function rustSources() {
  const folder = join(root, "src-tauri");
  const paths = readdirSync(folder, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile() && entry.name.endsWith(".rs"))
    .map((entry) => relative(folder, join(entry.parentPath, entry.name)).replaceAll("\\", "/"))
    .filter((path) => !/(^|\/)(target|tests|examples|benches|gen)\//.test(path))
    .sort();
  const sources = new Map(paths.map((path) => [path, readFileSync(join(folder, path), "utf8")]));
  for (const [path, source] of sources) {
    const modules = path.replace(/(\/(mod|lib|main))?\.rs$/, "");
    for (const [, name] of source.matchAll(/#\[cfg\(test\)\]\s*(?:pub(?:\(\w+\))? )?mod (\w+);/g)) {
      sources.delete(`${modules}/${name}.rs`);
      sources.delete(`${modules}/${name}/mod.rs`);
    }
  }
  return sources;
}

const TOKEN = new RegExp(
  [
    /\/\/.*|\/\*[\s\S]*?\*\//, // a comment
    /(?<!\w)b?r(?<hashes>#*)"(?<raw>[\s\S]*?)"\k<hashes>/,
    /"(?<plain>(?:[^"\\]|\\[\s\S])*)"/,
    /'(?:\\.[^']*|[^\\'])'/, // a letter
    /(?<test>#\[cfg\(test\)\])/,
    /(?<![*'])\b(?:fn|const|static) (?!fn\b|mut\b)(?<item>\w+)/,
    /(?<open>[([{])|(?<close>[)\]}])|(?<end>;)/,
  ]
    .map(({ source }) => source)
    .join("|"),
  "gu",
);

const ESCAPES = { n: "\n", r: "\r", t: "\t", 0: "\0" };

/** What stands between two quotation marks. A `\` at the end of a line continues the text on the next one. */
const unescaped = (text) =>
  text.replace(/\\(?:\r?\n\s*|u\{(\w+)\}|(.))/g, (_, code, letter = "") =>
    code ? String.fromCodePoint(Number.parseInt(code, 16)) : (ESCAPES[letter] ?? letter),
  );

/** Every literal outside of the tests, with the function where it stands and the beginning of everything around it. */
function* literals(source) {
  const head = (at) => /[^,;()[\]{}"]*$/.exec(source.slice(Math.max(0, at - 120), at))[0].trimStart();
  const open = [];
  let item = "";
  let isTest = false;
  let testEnds = 0;
  for (const { index, groups } of source.matchAll(TOKEN)) {
    const text = groups.raw ?? groups.plain;
    if (text !== undefined) {
      if (isTest || testEnds > 0) continue;
      const around = open.map((bracket) => (bracket.head ??= head(bracket.at) + source[bracket.at])).join("");
      yield { at: index, text: groups.raw ?? unescaped(text), item, around: around + head(index) };
    } else if (groups.test) isTest ||= testEnds === 0;
    else if (groups.item) item = groups.item;
    else if (groups.end) isTest = false;
    else if (groups.open) {
      open.push({ at: index });
      if (isTest && groups.open === "{") [isTest, testEnds] = [false, open.length];
    } else if (groups.close) {
      if (testEnds === open.length) testEnds = 0;
      open.pop();
    }
  }
}

const PLACEHOLDER = /\{[^{}]*\}/g;

/** The text with `{}` for everything that is put in. */
const shape = (text) => text.replace(PLACEHOLDER, "{}").trim();

const isSentence = ({ text }) => /\S \S.*[.?!]$/s.test(text.trim());

const isShown = ({ text, place, around }) =>
  /\p{L}/u.test(text.replace(PLACEHOLDER, "")) && SHOWN.some((expression) => expression.test(`${place} ${around}`));

/** Tells which texts of the source a sentence is made of. The answer is `null` when it cannot be made of them. */
function assembler(texts) {
  const whole = new Set(texts.map(shape));
  const templates = [...new Set(texts)]
    // What begins or ends with a space is added to something.
    .map((text) => ({ text: shape(text), fixed: text.replace(/^ /, "{} ").replace(/ $/, " {}").split(PLACEHOLDER) }))
    .filter(({ fixed }) => fixed.length > 1 && fixed.join("") !== "")
    .map(({ text, fixed }) => {
      const parts = fixed.map((part) => part.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
      // What stands in front of a sentence may be missing.
      const source = parts.join("(.*?)").replace(/^\(\.\*\?\) (?=\w)/, "(?:(.*?) )?");
      return { text, expression: new RegExp(`^${source}$`, "s"), hasWords: /\p{L}/u.test(fixed.join("")) };
    });
  const known = new Map();

  function piecesOf(text) {
    if (text === "" || text === "{}" || /^\d+$/.test(text)) return [];
    if (whole.has(text)) return [text];
    if (!known.has(text)) {
      known.set(text, null);
      known.set(text, assemble(text));
    }
    return known.get(text);
  }
  function assemble(text) {
    const pieces = new Set();
    for (const { text: template, expression, hasWords } of templates) {
      const values = expression.exec(text)?.slice(1).map((value) => (value ?? "").trim());
      // "{} {}" would put every sentence together from single words.
      if (!values || (!hasWords && values.some((value) => /^[^{ ]+$/.test(value)))) continue;
      const parts = [template];
      const isMade = values.every((value) => {
        const more = piecesOf(value);
        parts.push(...(more ?? []));
        return more !== null;
      });
      if (isMade) for (const part of parts) pieces.add(part);
    }
    return pieces.size > 0 ? [...pieces] : null;
  }
  // A whole text can be put together in another place as well.
  return (text) => (whole.has(text) ? [text, ...(assemble(text) ?? [])] : assemble(text));
}

const list = JSON.parse(readFileSync(join(root, "src", "i18n", "backend.json"), "utf8"));
const found = [...rustSources()].flatMap(([path, source]) =>
  [...literals(source)]
    .filter(({ around }) => !HIDDEN.test(around))
    .map((literal) => ({
      ...literal,
      place: `${path} ${literal.item}`,
      line: () => `src-tauri/${path}:${source.slice(0, literal.at).split("\n").length}`,
    })),
);
const problems = [];

const assemble = assembler(found.map(({ text }) => text));
const listed = new Set();
for (const [index, text] of list.entries()) {
  if (list.indexOf(text) !== index) problems.push(`src/i18n/backend.json has "${text}" twice.`);
  const pieces = assemble(shape(text));
  if (!pieces) problems.push(`The Rust source does not have "${text}" of src/i18n/backend.json any more.`);
  for (const piece of [shape(text), ...(pieces ?? [])]) listed.add(piece);
}

const needless = new Set(EXCEPTIONS);
for (const literal of found) {
  if (listed.has(shape(literal.text)) || !(isSentence(literal) || isShown(literal))) continue;
  // The name of a style stands next to the instruction for the language model.
  if (literal.text.includes(" ") && EXCEPTIONS.includes(literal.place)) needless.delete(literal.place);
  else problems.push(`${literal.line()}: src/i18n/backend.json lacks "${literal.text}" or the sentence with it.`);
}
for (const place of needless) problems.push(`The exception for ${place} is not needed any more.`);

for (const problem of problems) console.error(problem);
console.log(`${list.length} texts of the backend.`);
process.exitCode = problems.length > 0 ? 1 : 0;
