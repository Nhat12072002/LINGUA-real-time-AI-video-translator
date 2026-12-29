/** Shows which texts can be translated: they stand between ⟦ and ⟧. */
import { setWords, type Words } from "@/i18n";
import { setBackendTexts } from "@/i18n/backend";
import sentences from "@/i18n/backend.json";

const mark = (key: string) => `⟦${key.split("##", 1)[0]}⟧`;

export function markTexts() {
  setBackendTexts(sentences, Object.fromEntries((sentences as string[]).map((key) => [key, mark(key)])));
  // Any language but English, which shows the sentences of the backend as they are.
  setWords("de", new Proxy<Words>({}, { get: (_, key) => (typeof key === "string" ? mark(key) : undefined) }));
}
