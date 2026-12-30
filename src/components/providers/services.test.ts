import { afterEach, expect, it } from "vitest";
import { setWords } from "@/i18n";
import { isThisComputer, joinWords } from "./services";

afterEach(() => setWords("en", {}));

it("recognises the same addresses of this computer as the backend", () => {
  const here = ["localhost:11434", "LOCALHOST", "ollama.localhost", "127.0.0.1:8000", "127.9.9.9", "[::1]:8000"];
  const elsewhere = ["nas.local", "192.168.1.5:8000", "localhost.example.com", "mylocalhost", "127.0.0.1.example.com", "[fe80::1]"];
  expect([...here, ...elsewhere].filter((host) => isThisComputer(`http://${host}/v1`))).toEqual(here);
});

it("lists names the way the language of LINGUA does", () => {
  const names = ["OpenAI", "DeepL", "Google Cloud"];
  const lists = () => [joinWords(names), joinWords(names.slice(1)), joinWords(names, "or"), joinWords(names, "plain")];
  expect(lists()).toEqual([
    "OpenAI, DeepL and Google Cloud",
    "DeepL and Google Cloud",
    "OpenAI, DeepL or Google Cloud",
    "OpenAI, DeepL, Google Cloud",
  ]);
  // Thai puts no space around "and", but names in Latin letters need one.
  setWords("th", {});
  expect(lists()).toEqual([
    "OpenAI, DeepL และ Google Cloud",
    "DeepL และ Google Cloud",
    "OpenAI, DeepL หรือ Google Cloud",
    "OpenAI, DeepL, Google Cloud",
  ]);
  expect(joinWords(["การถอดเสียง", "การแปล", "เสียงพากย์"])).toBe("การถอดเสียง, การแปลและเสียงพากย์");
  // The same in Chinese.
  setWords("zh-Hans", {});
  expect(lists()).toEqual([
    "OpenAI、DeepL 和 Google Cloud",
    "DeepL 和 Google Cloud",
    "OpenAI、DeepL 或 Google Cloud",
    "OpenAI、DeepL、Google Cloud",
  ]);
  expect(joinWords(["DeepL", "兼容 OpenAI 的服务器"], "or")).toBe("DeepL 或兼容 OpenAI 的服务器");
  setWords("ja", {});
  expect(joinWords(names, "plain")).toBe("OpenAI、DeepL、Google Cloud");
});
