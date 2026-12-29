/**
 * Prints the text of a release on GitHub: which file is for whom, and what has changed.
 *
 *   node scripts/release-notes.mjs > notes.md
 *
 * The changes are the part of `CHANGELOG.md` for the version in `package.json`.
 */
import { readFileSync } from "node:fs";
import { join } from "node:path";

const read = (file) => readFileSync(join(import.meta.dirname, "..", file), "utf8").replaceAll("\r\n", "\n");
const { version } = JSON.parse(read("package.json"));
const changes = read("CHANGELOG.md")
  .split(/^## /m)
  .find((part) => part.startsWith(`${version}\n`))
  ?.slice(version.length)
  .trim();
if (!changes) throw new Error(`CHANGELOG.md has no part for ${version}.`);

const { GITHUB_REPOSITORY = "Nhat12072002/LINGUA-real-time-AI-video-translator" } = process.env;
const file = (path) => `https://github.com/${GITHUB_REPOSITORY}/blob/v${version}/${path}`;
const film = `https://raw.githubusercontent.com/${GITHUB_REPOSITORY}/v${version}/docs/images/live-subtitles.webp`;

console.log(`**Live translation of everything your computer plays.** Subtitles above any video, in your language, while it plays, and an AI voice if you like. It needs Windows 11, or Windows 10 from version 2004 on, 64 bit. It was developed and tested on one laptop with Windows 11. Nobody has tried Windows 10, other sound cards or processors without AVX2 yet, so you may be the first.

[User guide](${file("README.md")}) · [Hướng dẫn tiếng Việt](${file("docs/HUONG_DAN.md")})

<img src="${film}" alt="English speech becomes Vietnamese subtitles while somebody is still speaking" width="860">

| File | For whom |
| --- | --- |
| \`LINGUA_${version}_x64-setup.exe\` | Most people. Installs LINGUA for your Windows account |
| \`LINGUA_${version}_x64-portable.zip\` | Without an installation. Unpack the folder and open \`LINGUA.exe\` in it |
| \`SHA256SUMS.txt\` | The checksums of both files |
| Source code | The state that GitHub built these files from |

> [!NOTE]
> The program is not signed with a paid certificate, so Windows may show "Windows protected your PC" at the first start. **More info** and then **Run anyway** opens it.

${changes}`);
