/**
 * Lower case without accents, so that "tieng viet" finds "Tiếng Việt". Quotation marks and hyphens
 * become those of a keyboard, because translators write others than people type.
 */
export function fold(text: string): string {
  return text
    .replace(/[‘’‚ʼ]/g, "'")
    .replace(/[“”„]/g, '"')
    .replace(/[\u2010\u2011]/g, "-")
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .replace(/[đĐ]/g, "d")
    .toLowerCase()
    .trim();
}

/** True when every word of the query occurs in one of the texts. Accents and case do not matter. */
export function matches(query: string, ...texts: (string | null | undefined)[]): boolean {
  const words = fold(query).split(/\s+/).filter(Boolean);
  const all = fold(texts.filter(Boolean).join(" "));
  return words.every((word) => all.includes(word));
}
