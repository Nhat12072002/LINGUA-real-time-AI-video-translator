// Starts Vitest from the real spelling of the project folder.
// Windows terminals may start in "c:\" or in "C:\". Node treats these as two
// folders, loads Vitest twice, and no test is found.
import { spawnSync } from "node:child_process";
import { realpathSync } from "node:fs";
import { join } from "node:path";

const root = realpathSync.native(process.cwd());
const vitest = join(root, "node_modules", "vitest", "vitest.mjs");
const { status } = spawnSync(process.execPath, [vitest, ...process.argv.slice(2)], { cwd: root, stdio: "inherit" });
process.exit(status ?? 1);
