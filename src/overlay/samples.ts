import type { SubtitleLine } from "@/components/subtitles/SubtitleView";
import { t } from "@/i18n";
import type { Settings } from "@/types";

const SAMPLES: Record<string, string> = {
  vi: "Phụ đề sẽ hiện ở đây",
  en: "Subtitles will appear here",
  "zh-Hans": "字幕将显示在这里",
  "zh-Hant": "字幕將顯示在這裡",
  yue: "字幕會喺呢度顯示",
  ja: "字幕はここに表示されます",
  ko: "자막이 여기에 표시됩니다",
  th: "คำบรรยายจะแสดงที่นี่",
  fr: "Les sous-titres apparaîtront ici",
  de: "Untertitel erscheinen hier",
  es: "Los subtítulos aparecerán aquí",
  pt: "As legendas aparecerão aqui",
  it: "I sottotitoli appariranno qui",
  ru: "Субтитры появятся здесь",
  ar: "ستظهر الترجمة هنا",
  hi: "उपशीर्षक यहाँ दिखाई देंगे",
  id: "Subtitel akan muncul di sini",
  ms: "Sari kata akan dipaparkan di sini",
};

/** Shows where subtitles will appear and how they look with the current settings. */
export function sampleLine({ features, translation, recognition }: Settings): SubtitleLine | null {
  if (!features.originalSubtitles && !features.translatedSubtitles) return null;
  const target = translation.targetLanguage in SAMPLES ? translation.targetLanguage : "en";
  const spoken = recognition.sourceLanguage;
  const source = spoken && spoken !== target && spoken in SAMPLES ? spoken : target === "en" ? "vi" : "en";
  const sample = (language: string) => ({ text: SAMPLES[language] ?? "", language });
  return {
    id: "sample",
    speaker: t("Speaker {number}", { number: 1 }),
    translation: features.translatedSubtitles ? sample(target) : null,
    original: features.originalSubtitles ? sample(source) : null,
    missing: null,
    speaking: false,
    writing: false,
  };
}
