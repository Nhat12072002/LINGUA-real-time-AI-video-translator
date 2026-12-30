// The texts of LINGUA and their translations.
//
//   node scripts/texts.mjs              tells what every language lacks and what it has too much
//   node scripts/texts.mjs missing vi   prints the texts that src/i18n/locales/vi.json lacks, as JSON
//   node scripts/texts.mjs tidy         removes what is not used any more, and sorts every file like the source
//
// A text is the first argument of `t`, `msg` and `rich`, and the last form of `plural`. The sentences of the backend
// stand in src/i18n/backend.json.
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { parseSync } from "vite";

const root = fileURLToPath(new URL("..", import.meta.url));
const source = join(root, "src");
const locales = join(source, "i18n", "locales");

const read = (path) => JSON.parse(readFileSync(path, "utf8"));

/** `null` when it is not a text that stands in the source as it is. */
function literal(node) {
  if (node?.type === "Literal" && typeof node.value === "string") return node.value;
  if (node?.type === "TemplateLiteral" && node.expressions.length === 0) return node.quasis[0].value.cooked;
  if (node?.type === "BinaryExpression" && node.operator === "+") {
    const [left, right] = [literal(node.left), literal(node.right)];
    return left === null || right === null ? null : left + right;
  }
  return null;
}

function* nodes(value) {
  if (Array.isArray(value)) {
    for (const item of value) yield* nodes(item);
  } else if (value !== null && typeof value === "object") {
    if (typeof value.type === "string") yield value;
    for (const key in value) if (key !== "type") yield* nodes(value[key]);
  }
}

/** Every text of the interface in the order of the source, with the places where it stands. */
export function collectTexts() {
  const texts = new Map();
  const problems = [];
  const files = readdirSync(source, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile() && /\.tsx?$/.test(entry.name) && !/\.test\.tsx?$/.test(entry.name))
    .map((entry) => join(entry.parentPath, entry.name))
    .filter((path) => !/[\\/](test|types)[\\/]/.test(relative(source, path)))
    .sort();
  for (const path of files) {
    const code = readFileSync(path, "utf8");
    // Every part of LINGUA that shows texts takes them from there, except this folder itself.
    if (!/from "@\/i18n"|[\\/]i18n[\\/]/.test(code + path)) continue;
    const { program, errors } = parseSync(path, code);
    if (errors.length > 0) throw new Error(`${path}: ${errors[0].message}`);
    for (const node of nodes(program)) {
      if (node.type !== "CallExpression" || node.callee.type !== "Identifier") continue;
      const { name } = node.callee;
      if (!["t", "msg", "rich", "plural"].includes(name)) continue;
      const place = `${relative(root, path).replaceAll("\\", "/")}:${code.slice(0, node.start).split("\n").length}`;
      const one = name === "plural" ? literal(node.arguments[1]) : undefined;
      const key = literal(node.arguments[name === "plural" ? 2 : 0]);
      if (key === null || one === null) {
        problems.push(`${place}: ${name} needs a text that stands there, not a variable.`);
        continue;
      }
      const known = texts.get(key);
      if (!known) texts.set(key, { ...(one !== undefined && { one }), places: [place] });
      else {
        known.places.push(place);
        if (known.one !== one) problems.push(`${place}: "${key}" is used with a number and without one.`);
      }
    }
  }
  return { texts, problems };
}

export const backendTexts = () => read(join(source, "i18n", "backend.json"));

export const localeFiles = () =>
  (existsSync(locales) ? readdirSync(locales) : [])
    .filter((name) => name.endsWith(".json"))
    .map((name) => ({ code: name.slice(0, -5), path: join(locales, name), words: read(join(locales, name)) }));

const placeholders = (text) => [...text.matchAll(/\{(\w+)\}/g)].map(([, name]) => name).sort();

/** What is wrong with the translation of one text. `null` when it is fine. */
function problemOf(code, key, one, translation) {
  const { pluralCategories } = new Intl.PluralRules(code).resolvedOptions();
  // Romance languages have a form for full millions, which LINGUA never counts.
  const needed = pluralCategories.filter((category) => category !== "many" || code === "ru");
  const forms = typeof translation === "string" ? { other: translation } : translation;
  if (one === undefined && typeof translation !== "string") return "has plural forms, but the text has no number";
  if (one !== undefined && needed.length > 1) {
    const lacking = needed.filter((category) => typeof forms[category] !== "string");
    if (lacking.length > 0) return `lacks the plural forms ${lacking.join(", ")}`;
  }
  const wanted = placeholders(key).join();
  for (const [category, form] of Object.entries(forms)) {
    if (!pluralCategories.includes(category)) return `has the unknown plural form ${category}`;
    if (form.trim() === "") return "is empty";
    const found = placeholders(form).join();
    // "one line" may leave the number out.
    const isFine = found === wanted || (one !== undefined && found === placeholders(one).join());
    if (!isFine) return `has the placeholders {${found}} instead of {${wanted}}`;
  }
  return null;
}

/** Compares the translations with the source. An empty list means that all of them are complete. */
export function checkTexts() {
  const { texts, problems } = collectTexts();
  const wanted = new Map([...texts].map(([key, { one }]) => [key, one]));
  for (const key of backendTexts()) if (!wanted.has(key)) wanted.set(key, undefined);
  for (const { code, words } of localeFiles()) {
    const missing = [...wanted.keys()].filter((key) => !Object.hasOwn(words, key));
    const unused = Object.keys(words).filter((key) => !wanted.has(key));
    if (missing.length > 0) problems.push(`${code} lacks ${missing.length} texts, the first is "${missing[0]}".`);
    if (unused.length > 0) problems.push(`${code} has ${unused.length} unused texts, the first is "${unused[0]}".`);
    for (const [key, one] of wanted) {
      if (!Object.hasOwn(words, key)) continue;
      const problem = problemOf(code, key, one, words[key]);
      if (problem) problems.push(`${code}: "${key}" ${problem}.`);
    }
  }
  return problems;
}

/** The keys in the order of the source, so that a change shows as a small difference. */
function tidy() {
  const order = [...new Set([...collectTexts().texts.keys(), ...backendTexts()])];
  for (const { path, words } of localeFiles()) {
    const sorted = order.filter((key) => Object.hasOwn(words, key)).map((key) => [key, words[key]]);
    writeFileSync(path, `${JSON.stringify(Object.fromEntries(sorted), null, 2)}\n`);
  }
}

function printMissing(code) {
  const { words } = localeFiles().find((file) => file.code === code) ?? { words: {} };
  const { texts } = collectTexts();
  const rows = [...texts].map(([key, { one, places }]) => ({ key, one, places }));
  for (const key of backendTexts()) if (!texts.has(key)) rows.push({ key, places: ["backend"] });
  console.log(JSON.stringify(rows.filter(({ key }) => !Object.hasOwn(words, key)), null, 1));
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const [command, code] = process.argv.slice(2);
  if (command === "missing" && code) printMissing(code);
  else {
    if (command === "tidy") tidy();
    const problems = checkTexts();
    for (const problem of problems) console.error(problem);
    const { size } = collectTexts().texts;
    console.log(`${size} texts of the interface, ${backendTexts().length} of the backend, ${localeFiles().length} translations.`);
    process.exitCode = problems.length > 0 ? 1 : 0;
  }
}
