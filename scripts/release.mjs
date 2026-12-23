/**
 * Builds LINGUA for its users. The results are in `release/`:
 * a setup program, and a folder that runs without an installation.
 */
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { join } from "node:path";

const root = join(import.meta.dirname, "..");
const built = join(root, "src-tauri", "target", "release");
const out = join(root, "release");
const { version } = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));

const tauri = (...args) =>
  execFileSync(process.execPath, [join(root, "node_modules/@tauri-apps/cli/tauri.js"), ...args], { cwd: root, stdio: "inherit" });

tauri("build", "--no-bundle");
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
console.log(`\nrelease/${setup}\nrelease/LINGUA/LINGUA.exe`);
