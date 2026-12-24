//! Repairs words that Hy-MT3 damages. Its weights are rounded to 4 bits, and that made two Vietnamese words
//! come out wrong again and again.

/// Words that "đừ" (worn out) belongs to: "mệt đừ", "đứ đừ", "lừ đừ", "nằm đừ".
const BEFORE_WORN_OUT: [&str; 7] = ["mệt", "đứ", "đừ", "lừ", "nằm", "ngồi", "say"];

/// Returns the translation of `line` into the language `target` without these errors.
pub fn repaired(translation: String, line: &str, target: &str) -> String {
    if target != "vi" {
        return translation;
    }
    let mut words: Vec<String> = translation.split(' ').map(str::to_owned).collect();
    // "Ướt" is "wet", and "Ước" is "I wish".
    if letters(&words[0]) == "ướt" && begins_with_a_wish(line) {
        words[0] = words[0].replacen("ướt", "ước", 1).replacen("Ướt", "Ước", 1);
    }
    for i in 0..words.len() {
        // The model means "đừng" (do not) and forgets the end of the word.
        if letters(&words[i]) == "đừ"
            && !(i > 0 && BEFORE_WORN_OUT.contains(&letters(&words[i - 1]).as_str()))
            && words.get(i + 1).is_none_or(|next| letters(next) != "đừ")
        {
            words[i] = words[i].replacen("đừ", "đừng", 1).replacen("Đừ", "Đừng", 1);
        }
    }
    words.join(" ")
}

/// Only the first part of the line counts, because in "I'm wet! I wish I had a coat." the wet comes first.
fn begins_with_a_wish(line: &str) -> bool {
    let start = line.split(['.', ',', '!', '?', ';', ':']).next().unwrap_or_default();
    start.split_whitespace().any(|word| letters(word) == "wish")
}

/// A word without the signs around it, in small letters.
fn letters(word: &str) -> String {
    word.trim_matches(|c: char| !c.is_alphabetic()).to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_end_of_do_not_is_added() {
        let repaired = |text: &str| repaired(text.into(), "", "vi");
        assert_eq!(repaired("Đừ lo lắng về chuyện đó."), "Đừng lo lắng về chuyện đó.");
        assert_eq!(repaired("Vậy thì tôi bảo đừ đi."), "Vậy thì tôi bảo đừng đi.");
        assert_eq!(repaired("\"Đừ!\" Tôi đã bảo anh đừ..."), "\"Đừng!\" Tôi đã bảo anh đừng...");
    }

    #[test]
    fn correct_words_stay() {
        for text in [
            "Đừng lo.",
            "Tôi mệt đừ rồi.",
            "Mệt đứ đừ!",
            "Người nó đừ đừ.",
            "Trông anh lừ đừ quá.",
            "Nó nằm đừ ra đó.",
            "Đứa bé đừa.",
            "",
        ] {
            assert_eq!(repaired(text.into(), "I wish", "vi"), text);
        }
        // The word is only Vietnamese in Vietnamese.
        assert_eq!(repaired("đừ".into(), "", "en"), "đừ");
    }

    #[test]
    fn a_wish_is_not_wet() {
        let repaired = |text: &str, line| repaired(text.into(), line, "vi");
        assert_eq!(repaired("Ướt gì bạn ở đây.", "I wish you were here."), "Ước gì bạn ở đây.");
        assert_eq!(repaired("Ướt gì.", "We all wish."), "Ước gì.");
        assert_eq!(repaired("Ướt hết rồi.", "All wet."), "Ướt hết rồi.");
        assert_eq!(repaired("Ướt hết rồi! Ước gì có ô.", "All wet! I wish I had one."), "Ướt hết rồi! Ước gì có ô.");
        assert_eq!(repaired("Áo ướt rồi.", "I wish it were dry."), "Áo ướt rồi.");
    }
}
