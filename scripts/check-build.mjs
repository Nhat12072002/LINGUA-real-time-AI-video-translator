// Makes sure that sample data and test helpers never reach the product. Part of `npm run build`.
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const dist = fileURLToPath(new URL("../dist/", import.meta.url));

/** Texts that exist only in `tests/preview` and `src/test`, and in the test helpers of Tauri. */
const FORBIDDEN = ["The Lighthouse Keeper", "The test does not expect the command", "LINGUA preview", "unregisterListener="];
const PAGES = ["index.html", "overlay.html"];

const files = readdirSync(dist, { recursive: true }).map((file) => file.replaceAll("\\", "/"));
const problems = files
  .filter((file) => /\.(js|css|html)$/.test(file))
  .flatMap((file) => {
    const text = readFileSync(join(dist, file), "utf8");
    return FORBIDDEN.filter((word) => text.includes(word)).map((word) => `${file} contains "${word}"`);
  });
const pages = files.filter((file) => file.endsWith(".html")).sort();
if (pages.join() !== PAGES.join()) problems.push(`the pages are ${pages.join(", ")} instead of ${PAGES.join(", ")}`);

if (problems.length > 0) {
  console.error(`The build is not clean:\n  ${problems.join("\n  ")}`);
  process.exit(1);
}
console.log(`Checked ${files.length} files: no preview or test code in the build.`);
