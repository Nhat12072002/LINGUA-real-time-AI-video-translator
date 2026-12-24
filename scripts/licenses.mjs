/**
 * Writes the licences of all libraries that are part of LINGUA into one file:
 *
 *   node scripts/licenses.mjs <file>
 *
 * Reads the packages that Cargo and npm have downloaded, so nothing has to be kept up to date by hand.
 * Tools that are only used for building are left out.
 */
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";

const root = join(import.meta.dirname, "..");
const [target] = process.argv.slice(2);
if (!target) throw new Error("Say where the licences go: node scripts/licenses.mjs <file>");

const texts = (folder) =>
  readdirSync(folder, { withFileTypes: true })
    .filter((entry) => entry.isFile() && /^(licen[cs]e|copying|notice|unlicense)/i.test(entry.name))
    .map((entry) => readFileSync(join(folder, entry.name), "utf8").replaceAll("\r\n", "\n").trim())
    .filter(Boolean);

function rustLibraries() {
  const command = ["metadata", "--format-version", "1", "--locked", "--filter-platform", "x86_64-pc-windows-msvc"];
  const json = execFileSync("cargo", command, { cwd: join(root, "src-tauri"), encoding: "utf8", maxBuffer: 2 ** 28 });
  const { packages, resolve: graph } = JSON.parse(json);
  const nodes = new Map(graph.nodes.map((node) => [node.id, node]));
  const used = new Set();
  const waiting = packages.filter(({ source, name }) => source === null && name === "lingua").map(({ id }) => id);
  while (waiting.length > 0) {
    const id = waiting.pop();
    if (used.has(id)) continue;
    used.add(id);
    // A dependency without a kind is linked. The others are for tests and for building.
    for (const { pkg, dep_kinds } of nodes.get(id).deps) if (dep_kinds.some(({ kind }) => kind === null)) waiting.push(pkg);
  }
  return packages
    .filter(({ id, source }) => source !== null && used.has(id))
    .map(({ name, version, license, repository, manifest_path }) => ({
      name,
      version,
      license: license ?? "see the text",
      address: repository ?? `https://crates.io/crates/${name}`,
      texts: texts(dirname(manifest_path)),
    }));
}

function interfaceLibraries() {
  const { packages } = JSON.parse(readFileSync(join(root, "package-lock.json"), "utf8"));
  return Object.entries(packages)
    .filter(([path, entry]) => path !== "" && !entry.dev && !entry.optional && existsSync(join(root, path)))
    .map(([path, { version, license }]) => {
      const name = path.slice(path.lastIndexOf("node_modules/") + "node_modules/".length);
      return { name, version, license: license ?? "see the text", address: `https://www.npmjs.com/package/${name}`, texts: texts(join(root, path)) };
    });
}

const libraries = [...rustLibraries(), ...interfaceLibraries()].sort((a, b) => a.name.localeCompare(b.name, "en"));
/** Most libraries share a few texts. Each text appears once. */
const byText = new Map();
for (const library of libraries) {
  for (const text of library.texts) byText.set(text, [...(byText.get(text) ?? []), library.name]);
}

const line = "=".repeat(80);
const list = libraries.map(({ name, version, license, address }) => `${name} ${version}\n    ${license}\n    ${address}`);
const parts = [...byText].map(([text, names]) => `${line}\n${[...new Set(names)].join(", ")}\n${line}\n\n${text}`);
const file = resolve(target);
mkdirSync(dirname(file), { recursive: true });
writeFileSync(file, `LINGUA contains these libraries. Their licences follow below the list.\n\n${list.join("\n")}\n\n${parts.join("\n\n")}\n`);
const without = libraries.filter((library) => library.texts.length === 0);
console.log(`${file}: ${libraries.length} libraries, ${byText.size} texts`);
if (without.length > 0) console.log(`Without a text of their own: ${without.map(({ name }) => name).join(", ")}`);
