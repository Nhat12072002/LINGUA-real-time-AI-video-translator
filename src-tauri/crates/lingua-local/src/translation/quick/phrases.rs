//! The most frequent short lines between English and Vietnamese.
//!
//! A model that sees one line on its own has nothing to go by when the line has only one or two
//! words: it takes "Kệ." for a shelf, and "Freeze!" for ice.

/// Original and translation without the mark at the end. Only a question mark is part of the original.
pub type Phrases = &'static [(&'static str, &'static str)];

const FROM_ENGLISH: Phrases = &[
    ("absolutely", "Chắc chắn rồi"),
    ("all right", "Được rồi"),
    ("alright", "Được rồi"),
    ("be careful", "Cẩn thận"),
    ("be quiet", "Im lặng"),
    ("bye", "Tạm biệt"),
    ("careful", "Cẩn thận"),
    ("cheers", "Cạn ly"),
    ("come on", "Nào"),
    ("congratulations", "Chúc mừng"),
    ("damn", "Chết tiệt"),
    ("damn it", "Chết tiệt"),
    ("exactly", "Chính xác"),
    ("excuse me", "Xin lỗi"),
    ("freeze", "Đứng yên"),
    ("get down", "Nằm xuống"),
    ("go", "Đi đi"),
    ("good evening", "Chào buổi tối"),
    ("good luck", "Chúc may mắn"),
    ("good morning", "Chào buổi sáng"),
    ("good night", "Chúc ngủ ngon"),
    ("goodbye", "Tạm biệt"),
    ("got it", "Hiểu rồi"),
    ("hello", "Xin chào"),
    ("help", "Cứu với"),
    ("hey", "Này"),
    ("hi", "Chào"),
    ("hold on", "Khoan đã"),
    ("how?", "Bằng cách nào"),
    ("huh?", "Hả"),
    ("hurry", "Nhanh lên"),
    ("hurry up", "Nhanh lên"),
    ("i don't know", "Tôi không biết"),
    ("i know", "Tôi biết"),
    ("i see", "Tôi hiểu rồi"),
    ("i'm sorry", "Tôi xin lỗi"),
    ("let's go", "Đi thôi"),
    ("look out", "Coi chừng"),
    ("me too", "Tôi cũng vậy"),
    ("never mind", "Không sao đâu"),
    ("no", "Không"),
    ("nobody", "Không ai cả"),
    ("nope", "Không"),
    ("nothing", "Không có gì"),
    ("of course", "Tất nhiên rồi"),
    ("oh my god", "Ôi trời ơi"),
    ("oh my gosh", "Ôi trời ơi"),
    ("ok", "Được rồi"),
    ("okay", "Được rồi"),
    ("okay?", "Được chứ"),
    ("please", "Làm ơn"),
    ("quiet", "Im lặng"),
    ("really?", "Thật sao"),
    ("right", "Đúng vậy"),
    ("right?", "Đúng không"),
    ("run", "Chạy đi"),
    ("shut up", "Im đi"),
    ("sorry", "Xin lỗi"),
    ("stop", "Dừng lại"),
    ("stop it", "Thôi đi"),
    ("sure", "Chắc chắn rồi"),
    ("thank you", "Cảm ơn"),
    ("thank you very much", "Cảm ơn rất nhiều"),
    ("thanks", "Cảm ơn"),
    ("that's right", "Đúng vậy"),
    ("wait", "Khoan đã"),
    ("wait a minute", "Đợi một chút"),
    ("watch out", "Coi chừng"),
    ("what?", "Cái gì"),
    ("when?", "Khi nào"),
    ("where?", "Ở đâu"),
    ("who?", "Ai"),
    ("why not?", "Tại sao không"),
    ("why?", "Tại sao"),
    ("yeah", "Ừ"),
    ("yep", "Ừ"),
    ("yes", "Vâng"),
    ("you're welcome", "Không có gì"),
    ("yup", "Ừ"),
];

const FROM_VIETNAMESE: Phrases = &[
    ("a lô", "Hello"),
    ("ai?", "Who"),
    ("ai đó?", "Who is it"),
    ("ai đấy?", "Who is it"),
    ("alo", "Hello"),
    ("anh xin lỗi", "I'm sorry"),
    ("ba ơi", "Dad"),
    ("bao giờ?", "When"),
    ("biến đi", "Get lost"),
    ("biết rồi", "I know"),
    ("bố ơi", "Dad"),
    ("coi chừng", "Look out"),
    ("con xin lỗi", "I'm sorry"),
    ("cái gì?", "What"),
    ("cám ơn", "Thank you"),
    ("câm miệng", "Shut up"),
    ("câm mồm", "Shut up"),
    ("có", "Yes"),
    ("có chuyện gì vậy?", "What's going on"),
    ("cút đi", "Get out"),
    ("cạn ly", "Cheers"),
    ("cảm ơn", "Thank you"),
    ("cảm ơn anh", "Thank you"),
    ("cảm ơn bạn", "Thank you"),
    ("cảm ơn chị", "Thank you"),
    ("cảm ơn em", "Thank you"),
    ("cẩn thận", "Be careful"),
    ("cứu tôi với", "Help me"),
    ("cứu với", "Help"),
    ("chào", "Hi"),
    ("chào anh", "Hello"),
    ("chào bạn", "Hello"),
    ("chào chị", "Hello"),
    ("chào em", "Hi"),
    ("chính xác", "Exactly"),
    ("chúc mừng", "Congratulations"),
    ("chúc ngủ ngon", "Good night"),
    ("chạy mau", "Run"),
    ("chạy đi", "Run"),
    ("chắc chắn rồi", "Definitely"),
    ("chết rồi", "Oh no"),
    ("chết tiệt", "Damn it"),
    ("chờ đã", "Wait"),
    ("dĩ nhiên", "Of course"),
    ("dạ", "Yes"),
    ("dạ không", "No"),
    ("dạ vâng", "Yes"),
    ("dừng lại", "Stop"),
    ("em xin lỗi", "I'm sorry"),
    ("giỏi lắm", "Well done"),
    ("gì?", "What"),
    ("hiểu rồi", "Got it"),
    ("hả?", "Huh"),
    ("im lặng", "Quiet"),
    ("im đi", "Shut up"),
    ("khi nào?", "When"),
    ("khoan", "Wait"),
    ("khoan đã", "Wait"),
    ("không", "No"),
    ("không biết", "I don't know"),
    ("không có chi", "You're welcome"),
    ("không có gì", "You're welcome"),
    ("không sao", "It's okay"),
    ("không sao đâu", "It's okay"),
    ("không ạ", "No"),
    ("khốn kiếp", "Damn it"),
    ("kệ", "Never mind"),
    ("kệ đi", "Never mind"),
    ("mau lên", "Hurry up"),
    ("mặc kệ", "Never mind"),
    ("mẹ ơi", "Mom"),
    ("mời vào", "Come in"),
    ("ngồi xuống", "Sit down"),
    ("nhanh lên", "Hurry up"),
    ("nằm xuống", "Get down"),
    ("phải", "Right"),
    ("ra ngoài", "Get out"),
    ("sai rồi", "That's wrong"),
    ("sao thế?", "What's wrong"),
    ("sao vậy?", "What's wrong"),
    ("sao?", "What"),
    ("thôi", "Enough"),
    ("thôi được", "All right"),
    ("thôi đi", "Stop it"),
    ("thật không?", "Really"),
    ("thật sao?", "Really"),
    ("thật à?", "Really"),
    ("thật á?", "Really"),
    ("trời ơi", "Oh my God"),
    ("tuyệt", "Great"),
    ("tuyệt quá", "That's great"),
    ("tuyệt vời", "Wonderful"),
    ("tôi biết", "I know"),
    ("tôi hiểu", "I understand"),
    ("tôi không biết", "I don't know"),
    ("tôi xin lỗi", "I'm sorry"),
    ("tạm biệt", "Goodbye"),
    ("tại sao?", "Why"),
    ("tất nhiên", "Of course"),
    ("tất nhiên rồi", "Of course"),
    ("tốt", "Good"),
    ("tốt lắm", "Very good"),
    ("vâng", "Yes"),
    ("vâng ạ", "Yes"),
    ("vì sao?", "Why"),
    ("vào đi", "Come in"),
    ("xin chào", "Hello"),
    ("xin lỗi", "I'm sorry"),
    ("ôi trời ơi", "Oh my God"),
    ("đi nào", "Let's go"),
    ("đi thôi", "Let's go"),
    ("đi đi", "Go"),
    ("đâu?", "Where"),
    ("đúng", "Right"),
    ("đúng rồi", "That's right"),
    ("đúng vậy", "That's right"),
    ("đứng dậy", "Get up"),
    ("đứng lại", "Stop"),
    ("đứng yên", "Freeze"),
    ("được", "Okay"),
    ("được rồi", "All right"),
    ("được thôi", "Fine"),
    ("đợi một chút", "Wait a moment"),
    ("đợi đã", "Wait"),
    ("ờ", "Yeah"),
    ("ở đâu?", "Where"),
    ("ừ", "Yeah"),
    ("ừm", "Yeah"),
];

const MARKS: [char; 4] = ['.', '!', '?', '…'];

/// The phrases of one direction, for example `vien`. Most directions have none.
pub fn of(direction: &str) -> Phrases {
    match direction {
        "envi" => FROM_ENGLISH,
        "vien" => FROM_VIETNAMESE,
        _ => &[],
    }
}

/// The translation of a sentence that is one of the phrases, with the marks of the original.
pub fn translate(phrases: Phrases, sentence: &str) -> Option<String> {
    let sentence = sentence.trim();
    let words = sentence.trim_end_matches(MARKS);
    let marks = &sentence[words.len()..];
    let mut key = words.trim().to_lowercase().replace('’', "'");
    if marks.contains('?') {
        key.push('?');
    }
    let (_, translation) = phrases.iter().find(|(original, _)| *original == key)?;
    Some(format!("{translation}{marks}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn a_short_line_has_the_translation_that_everybody_uses() {
        let translate = |direction, sentence| translate(of(direction), sentence);
        assert_eq!(translate("vien", "Kệ.").unwrap(), "Never mind.");
        assert_eq!(translate("vien", " Im đi! ").unwrap(), "Shut up!");
        assert_eq!(translate("envi", "Freeze!").unwrap(), "Đứng yên!");
        assert_eq!(translate("envi", "I’m sorry").unwrap(), "Tôi xin lỗi");
        // With a question mark the same word means something else.
        assert_eq!(translate("envi", "Right.").unwrap(), "Đúng vậy.");
        assert_eq!(translate("envi", "Right?!").unwrap(), "Đúng không?!");
        assert_eq!(translate("envi", "Who."), None);
        assert_eq!(translate("envi", "Right behind you."), None);
        assert_eq!(translate("ende", "No."), None);
        assert_eq!(translate("vien", "..."), None);
    }

    #[test]
    fn every_phrase_can_be_found() {
        for phrases in [FROM_ENGLISH, FROM_VIETNAMESE] {
            assert_eq!(phrases.iter().map(|(original, _)| original).collect::<HashSet<_>>().len(), phrases.len());
            for (original, translation) in phrases {
                let mark = if original.ends_with('?') { "" } else { "." };
                assert!(
                    translate(phrases, &format!("{original}{mark}")).unwrap().starts_with(translation),
                    "{original}"
                );
                assert!(!translation.ends_with(MARKS), "{translation}");
            }
        }
    }
}
