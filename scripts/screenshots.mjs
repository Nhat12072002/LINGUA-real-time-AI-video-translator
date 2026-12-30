// Takes pictures of the interface with sample data. Needs Microsoft Edge, which Windows brings along.
//
//   node scripts/screenshots.mjs --scenario running --page live --size 1280x800 --out <folder>
//
// --scenario  a name from tests/preview/scenarios.ts, or "gallery". Several with commas. Default: running
// --page      dashboard, live, voices, history, studio, glossary, settings, setup. Several with commas, or "all".
//             "overlay" is the subtitle window over a drawn film
//             Without it: the page that the application opens itself
// --size      width x height, several with commas. Default: 1280x800
// --scale     pixels of the picture for each pixel of the page, for example 1.5. Default: 1
// --theme     dark, light or system. Without it: the theme of the scenario
// --language  the language of LINGUA, for example vi. "marked" shows which texts can be translated. Default: en
// --session   opens this session in the history or the studio, for example session-1
// --section   opens this section of the settings, for example audio
// --click     clicks an element first: a CSS selector or "text/Export" or "aria/More". Repeat it for several steps
// --press     presses keys first: "Tab Tab Enter" or "Control+K". Steps run in the given order
// --hover     moves the mouse over an element first
// --type      types this text first
// --wait      milliseconds to wait before the picture. Default: 500
// --out       folder for the PNG files
//
// Errors in the console of the page are printed, and the script then ends with code 1.
import { existsSync } from "node:fs";
import { mkdir, mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import puppeteer from "puppeteer-core";
import { createServer } from "vite";

const PAGES = ["dashboard", "live", "voices", "history", "studio", "glossary", "settings", "setup"];
const OVERLAY = "overlay";
/** Vite compiles a page when it is asked for, which takes long on a busy computer. */
const PATIENCE_MS = 120_000;
const STEPS = ["click", "press", "hover", "type"];
const root = fileURLToPath(new URL("..", import.meta.url));

function readArguments(argv) {
  const options = { scenario: "running", size: "1280x800", scale: "1", wait: "500" };
  const steps = [];
  for (let index = 0; index < argv.length; index += 2) {
    const name = argv[index]?.replace(/^--/, "");
    const value = argv[index + 1];
    if (!argv[index]?.startsWith("--") || value === undefined) throw new Error(`Cannot read "${argv[index]}".`);
    if (STEPS.includes(name)) steps.push({ name, value });
    else if (["scenario", "page", "size", "scale", "theme", "language", "session", "section", "wait", "out"].includes(name)) options[name] = value;
    else throw new Error(`The option --${name} does not exist. The first lines of this script list all options.`);
  }
  if (!options.out) throw new Error("Say where the pictures go: --out <folder>");
  return { ...options, steps };
}

function findEdge() {
  const folders = [process.env["ProgramFiles(x86)"], process.env.ProgramFiles, process.env.LOCALAPPDATA];
  const files = folders.flatMap((folder) => (folder ? [join(folder, "Microsoft/Edge/Application/msedge.exe")] : []));
  const found = files.find((file) => existsSync(file));
  if (!found) throw new Error("Microsoft Edge was not found.");
  return found;
}

/** Puppeteer ends Edge by force and prints an error for each process that is already gone, so Edge is asked first. */
async function closeBrowser(browser) {
  const edge = browser.process();
  if (edge && edge.exitCode === null) {
    const session = await browser.target().createCDPSession();
    const gone = new Promise((done) => edge.once("exit", done));
    session.send("Browser.close").catch(() => {});
    await Promise.race([gone, new Promise((done) => setTimeout(done, 15_000))]);
  }
  await browser.close();
}

async function runStep(page, { name, value }) {
  if (name === "type") return page.keyboard.type(value);
  if (name === "press") {
    for (const combination of value.split(" ")) {
      const keys = combination.split("+");
      const last = keys.pop();
      for (const key of keys) await page.keyboard.down(key);
      await page.keyboard.press(last);
      for (const key of keys.reverse()) await page.keyboard.up(key);
    }
    return undefined;
  }
  const locator = page.locator(value).setTimeout(5000);
  return name === "click" ? locator.click() : locator.hover();
}

async function takePicture(browser, address, { scenario, pageName, size, options }) {
  const [width, height] = size.split("x").map(Number);
  if (!width || !height) throw new Error(`"${size}" is not a size such as 1280x800.`);
  const query = new URLSearchParams(scenario === "gallery" ? { gallery: "" } : { scenario });
  if (pageName) query.set("page", pageName);
  if (options.theme) query.set("theme", options.theme);
  if (options.language) query.set("language", options.language);
  if (options.session) query.set("sessionId", options.session);
  if (options.section) query.set("section", options.section);

  const problems = [];
  const page = await browser.newPage();
  page.on("console", (message) => message.type() === "error" && problems.push(message.text()));
  page.on("pageerror", (error) => problems.push(String(error)));
  await page.setViewport({ width, height, deviceScaleFactor: Number(options.scale) });
  await page.goto(`${address}tests/preview/index.html?${query}`, { waitUntil: "load", timeout: PATIENCE_MS });
  await page.waitForSelector("#root > *", { timeout: PATIENCE_MS });
  await page.evaluate(() => document.fonts.ready.then(() => undefined));
  // The page itself is loaded on demand.
  await page.waitForNetworkIdle({ idleTime: 250, timeout: 10_000 }).catch(() => {});
  for (const step of options.steps) {
    await runStep(page, step);
    await new Promise((done) => setTimeout(done, 200));
  }
  await new Promise((done) => setTimeout(done, Number(options.wait)));
  // Transitions have an end, spinners do not.
  await page.evaluate(async () => {
    const moving = document.getAnimations().filter((animation) => animation.effect?.getTiming().iterations !== Infinity);
    await Promise.race([
      Promise.allSettled(moving.map((animation) => animation.finished)),
      new Promise((done) => setTimeout(done, 2000)),
    ]);
  });
  const parts = [scenario, pageName, options.session, options.section, options.theme, options.language, size];
  const name = parts.filter(Boolean).join("-");
  const file = join(resolve(options.out), `${name}.png`);
  await page.screenshot({ path: file });
  await page.close();
  console.log(file);
  for (const problem of problems) console.error(`  ${name}: ${problem}`);
  return problems.length;
}

async function main() {
  const options = readArguments(process.argv.slice(2));
  const pages = options.page === "all" ? PAGES : (options.page?.split(",") ?? [undefined]);
  const unknown = pages.find((page) => page && page !== OVERLAY && !PAGES.includes(page));
  if (unknown) throw new Error(`There is no page "${unknown}". Pages: ${PAGES.join(", ")}`);
  await mkdir(resolve(options.out), { recursive: true });

  const profile = await mkdtemp(join(tmpdir(), "lingua-preview-"));
  let server;
  let browser;
  let problems = 0;
  try {
    server = await createServer({
      root,
      configFile: join(root, "tests/preview/vite.config.mjs"),
      logLevel: "warn",
      // Port 0 is any free port, so several developers can work at the same time.
      server: { port: 0, strictPort: false, hmr: false, watch: null },
    });
    await server.listen();
    const { port } = server.httpServer.address();
    browser = await puppeteer.launch({
      executablePath: findEdge(),
      userDataDir: join(profile, "edge"),
      args: ["--no-first-run", "--disable-sync", "--mute-audio", "--force-color-profile=srgb"],
    });
    const context = browser.defaultBrowserContext();
    for (const scenario of options.scenario.split(",")) {
      for (const pageName of pages) {
        for (const size of options.size.split(",")) {
          problems += await takePicture(context, `http://localhost:${port}/`, { scenario, pageName, size, options });
        }
      }
    }
  } finally {
    if (browser) await closeBrowser(browser);
    await server?.close();
    // Edge needs a moment to let go of its files.
    await rm(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 }).catch(() => {});
  }
  return problems;
}

main().then(
  (problems) => process.exit(problems > 0 ? 1 : 0),
  (error) => {
    console.error(error instanceof Error ? error.message : error);
    process.exit(1);
  },
);
