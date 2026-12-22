/** Lower case without accents, so that "tieng viet" finds "Tiếng Việt". */
export function fold(text: string): string {
  return text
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
