/**
 * The languages in which LINGUA itself can be shown. `locales` has a file for each of them except English.
 * `offer` and `accept` are read by people who do not have this language on screen yet.
 */
export const INTERFACE_LANGUAGES = [
  { code: "en", name: "English", flag: "US", offer: "LINGUA is available in English.", accept: "Use English" },
  { code: "vi", name: "Tiếng Việt", flag: "VN", offer: "LINGUA đã có tiếng Việt.", accept: "Dùng tiếng Việt" },
  { code: "zh-Hans", name: "简体中文", flag: "CN", offer: "LINGUA 现已支持简体中文。", accept: "使用简体中文" },
  { code: "zh-Hant", name: "繁體中文", flag: "TW", offer: "LINGUA 現已支援繁體中文。", accept: "使用繁體中文" },
  { code: "ja", name: "日本語", flag: "JP", offer: "LINGUA は日本語で使えます。", accept: "日本語で使う" },
  { code: "ko", name: "한국어", flag: "KR", offer: "LINGUA를 한국어로 사용할 수 있습니다.", accept: "한국어 사용" },
  { code: "th", name: "ไทย", flag: "TH", offer: "LINGUA ใช้งานเป็นภาษาไทยได้แล้ว", accept: "ใช้ภาษาไทย" },
  { code: "id", name: "Bahasa Indonesia", flag: "ID", offer: "LINGUA tersedia dalam bahasa Indonesia.", accept: "Gunakan bahasa Indonesia" },
  { code: "ms", name: "Bahasa Melayu", flag: "MY", offer: "LINGUA tersedia dalam bahasa Melayu.", accept: "Guna bahasa Melayu" },
  { code: "hi", name: "हिन्दी", flag: "IN", offer: "LINGUA हिन्दी में उपलब्ध है।", accept: "हिन्दी में देखें" },
  { code: "fr", name: "Français", flag: "FR", offer: "LINGUA est disponible en français.", accept: "Passer en français" },
  { code: "de", name: "Deutsch", flag: "DE", offer: "LINGUA gibt es auf Deutsch.", accept: "Deutsch verwenden" },
  { code: "es", name: "Español", flag: "ES", offer: "LINGUA está disponible en español.", accept: "Usar español" },
  { code: "pt", name: "Português", flag: "BR", offer: "O LINGUA está disponível em português.", accept: "Usar português" },
  { code: "it", name: "Italiano", flag: "IT", offer: "LINGUA è disponibile in italiano.", accept: "Usa l’italiano" },
  { code: "ru", name: "Русский", flag: "RU", offer: "LINGUA доступна на русском языке.", accept: "Включить русский" },
] as const;

export type InterfaceLanguage = (typeof INTERFACE_LANGUAGES)[number]["code"];

const find = (code: string) => INTERFACE_LANGUAGES.find((language) => language.code === code)?.code;

/** "zh-TW" and "zh-HK" are written in other letters than "zh-CN", and only the full form of the tag says so. */
function known(tag: string): InterfaceLanguage | undefined {
  try {
    const { language, script } = new Intl.Locale(tag).maximize();
    return find(`${language}-${script}`) ?? find(language);
  } catch {
    return undefined;
  }
}

/** The first language of the list that LINGUA speaks. `tags` is what Windows and the browser engine report. */
export const matchLanguage = (tags: readonly string[]): InterfaceLanguage =>
  tags.map(known).find((code) => code !== undefined) ?? "en";

/** The language of the setting. Without one, or with one that this version does not know, the language of Windows. */
export const chosenLanguage = (setting: string | null | undefined): InterfaceLanguage =>
  (setting ? find(setting) : undefined) ?? matchLanguage(navigator.languages);
