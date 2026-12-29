/**
 * Builds LINGUA for its users. The results are in `release/`:
 * a setup program, and a folder that runs without an installation.
 */
import { execFileSync } from "node:child_process";
import { closeSync, copyFileSync, cpSync, existsSync, mkdirSync, openSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

const root = join(import.meta.dirname, "..");
const built = join(root, "src-tauri", "target", "release");
const out = join(root, "release");
const { version } = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));

/** Rust writes the paths of its sources into a program. They would tell everybody the name of the account that built it. */
process.env.CARGO_ENCODED_RUSTFLAGS = `--remap-path-prefix=${homedir()}=~`;

/** Windows does not let anybody replace a program that runs. Better to say so now than after the long build. */
for (const program of [join(out, "LINGUA", "LINGUA.exe"), join(built, "lingua.exe")]) {
  if (!existsSync(program)) continue;
  try {
    closeSync(openSync(program, "r+"));
  } catch {
    console.error(`${program} is in use. Close LINGUA (also its icon beside the clock) and start this again.`);
    process.exit(1);
  }
}

const tauri = (...args) =>
  execFileSync(process.execPath, [join(root, "node_modules/@tauri-apps/cli/tauri.js"), ...args], { cwd: root, stdio: "inherit" });

tauri("build", "--no-bundle");
if (readFileSync(join(built, "lingua.exe")).includes(homedir())) throw new Error("The program contains private paths.");
const licenses = join(built, "licenses");
rmSync(licenses, { recursive: true, force: true });
cpSync(join(root, "licenses"), licenses, { recursive: true });
execFileSync(process.execPath, [join(root, "scripts/licenses.mjs"), join(licenses, "THIRD-PARTY.txt")], { stdio: "inherit" });
// The setup needs the DLLs that the first step has put beside the program, so it has a configuration of its own.
tauri("bundle", "--bundles", "nsis", "--config", "src-tauri/tauri.bundle.conf.json");

rmSync(out, { recursive: true, force: true });
const portable = join(out, "LINGUA");
mkdirSync(portable, { recursive: true });
copyFileSync(join(built, "lingua.exe"), join(portable, "LINGUA.exe"));
for (const library of ["onnxruntime.dll", "sherpa-onnx-c-api.dll"]) copyFileSync(join(built, library), join(portable, library));

const setups = join(built, "bundle", "nsis");
const setup = readdirSync(setups).find((name) => name.includes(`_${version}_`) && name.endsWith("-setup.exe"));
if (!setup) throw new Error("The setup program was not built.");
copyFileSync(join(setups, setup), join(out, setup));
cpSync(licenses, join(portable, "licenses"), { recursive: true });
console.log(`\nrelease/${setup}\nrelease/LINGUA/LINGUA.exe`);
