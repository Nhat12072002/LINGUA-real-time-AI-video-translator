//! Turns written text into text that a voice reads correctly.
//!
//! The voices stumble over large numbers, separators, dates, units and symbols.
//! Numbers below 1000 are left to them, except in Vietnamese, because the
//! Piper voice knows no digits at all.

use super::icu;

/// Currency signs and codes, and how ICU calls them.
const CURRENCIES: &[(&str, &str)] = &[
    ("$", "currency/USD"),
    ("€", "currency/EUR"),
    ("£", "currency/GBP"),
    ("¥", "currency/JPY"),
    ("₫", "currency/VND"),
    ("₩", "currency/KRW"),
    ("₹", "currency/INR"),
    ("USD", "currency/USD"),
    ("EUR", "currency/EUR"),
    ("VND", "currency/VND"),
    ("VNĐ", "currency/VND"),
    ("đ", "currency/VND"),
];

/// Units after a number. A longer unit comes before its beginning.
const UNITS: &[(&str, &str)] = &[
    ("%", "measure-unit/concentr-percent"),
    ("°C", "measure-unit/temperature-celsius"),
    ("°F", "measure-unit/temperature-fahrenheit"),
    ("km/h", "measure-unit/speed-kilometer-per-hour"),
    ("mph", "measure-unit/speed-mile-per-hour"),
    ("km", "measure-unit/length-kilometer"),
    ("cm", "measure-unit/length-centimeter"),
    ("mm", "measure-unit/length-millimeter"),
    ("m", "measure-unit/length-meter"),
    ("kg", "measure-unit/mass-kilogram"),
    ("g", "measure-unit/mass-gram"),
];

/// Names that ICU writes too formally for a dialogue, or not in words.
const SPOKEN_NAMES: &[(&str, &[(&str, &str)])] = &[
    (
        "vi",
        &[
            ("%", " phần trăm"),
            ("/giờ", " trên giờ"),
            ("kilô", "ki lô "),
            ("xentimét", "xen ti mét"),
            ("milimét", "mi li mét"),
            (" Đô la Mỹ", " đô la"),
            (" Đồng Việt Nam", " đồng"),
            (" euro", " ơ rô"),
            (" Bảng Anh", " bảng Anh"),
            (" Yên Nhật", " yên Nhật"),
        ],
    ),
    (
        "en",
        &[
            (" US ", " "),
            (" British ", " "),
            (" Japanese ", " "),
            (" Vietnamese ", " "),
            (" South Korean ", " "),
            (" Indian ", " "),
        ],
    ),
    ("ko", &[("%", "퍼센트"), ("미국 ", "")]),
    ("ja", &[("米", "")]),
    ("fr", &[(" des États-Unis", "")]),
    ("de", &[("US-", "")]),
    ("es", &[(" estadounidenses", ""), (" estadounidense", "")]),
    ("it", &[(" statunitensi", ""), (" statunitense", "")]),
    ("pt", &[(" americanos", ""), (" americano", "")]),
    ("ru", &[(" США", "")]),
    ("id", &[(" Amerika Serikat", "")]),
    ("hi", &[("यूएस ", "")]),
];

/// Words that stand between an amount and its currency: "$5 million".
const MAGNITUDES: &[&str] =
    &["hundred", "thousand", "million", "billion", "trillion", "trăm", "nghìn", "ngàn", "triệu", "tỷ", "tỉ"];

/// The same in short, in small letters: "$5.5bn".
const SHORT_MAGNITUDES: &[(&str, f64)] =
    &[("k", 1e3), ("m", 1e6), ("mn", 1e6), ("b", 1e9), ("bn", 1e9), ("t", 1e12), ("tn", 1e12)];

/// Vietnamese words before a date without a year: "chiều 15/3".
const DAYS: &[&str] = &["ngày", "hôm", "sáng", "trưa", "chiều", "tối", "đêm", "lễ", "dịp"];

/// Everything a voice should read, in the way it should read it.
pub fn for_speech(text: &str, language: &str) -> String {
    let text: Vec<char> = clean(text).chars().collect();
    let mut reader = Reader { text: &text, language, at: 0, out: String::new() };
    reader.read();
    tidy(&reader.out)
}

/// Removes markup and everything that has no sound.
fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let after = &rest[c.len_utf8()..];
        // `<i>` and `</b>` are markup, "a < b" is not.
        if c == '<'
            && after.starts_with(|n: char| n == '/' || n.is_ascii_alphabetic())
            && let Some(end) = after.find('>').filter(|end| *end < 64)
        {
            rest = &after[end + 1..];
            continue;
        }
        match c {
            // Invisible marks, such as the ones between the parts of an emoji.
            '\u{ad}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}' => {}
            '\u{2bc}' => out.push('\''),
            '−' => out.push('-'),
            c if has_sound(c) => out.push(c),
            '\n' => out.push('\n'),
            _ => out.push(' '),
        }
        rest = after;
    }
    out
}

fn has_sound(c: char) -> bool {
    c.is_alphanumeric() && (c as u32) < 0x1_0000
        || matches!(c,
            // Vowel signs and accents that belong to the letter before them.
            '\u{300}'..='\u{36f}' | '\u{64b}'..='\u{65f}' | '\u{900}'..='\u{dff}' | '\u{3099}' | '\u{309a}'
            | '.' | ',' | '!' | '?' | ':' | ';' | '…' | '\'' | '’' | '‘' | '"' | '“' | '”' | '«' | '»' | '¿' | '¡'
            | '-' | '–' | '—' | '/' | '&' | '+' | '=' | '@' | '%' | '°'
            | '$' | '€' | '£' | '¥' | '₫' | '₩' | '₹'
            | '、' | '。' | '「' | '」' | '『' | '』' | '・' | '〜' | '،' | '؛' | '؟' | '۔')
        // Full-width punctuation, which the voices understand.
        || matches!(c, '！' | '，' | '．' | '：' | '；' | '？')
}

/// One space between words and none before punctuation.
fn tidy(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let space = c.is_whitespace();
        if space && (out.is_empty() || out.ends_with([' ', '\n'])) {
            continue;
        }
        if matches!(c, '.' | ',' | '!' | '?' | ';' | ':' | '…') && out.ends_with(' ') {
            out.pop();
        }
        out.push(if space && c != '\n' { ' ' } else { c });
    }
    out.truncate(out.trim_end().len());
    out
}

/// A number as it was written.
struct Number {
    value: f64,
    /// The digits before the decimal sign.
    digits: String,
    plain: bool,
    end: usize,
}

/// A letter of a language that puts spaces between its words.
fn is_letter(c: char) -> bool {
    c.is_alphabetic() && c < '\u{2e80}'
}

struct Reader<'a> {
    text: &'a [char],
    language: &'a str,
    at: usize,
    out: String,
}

impl Reader<'_> {
    fn read(&mut self) {
        while let Some(c) = self.char(self.at) {
            let before = self.at.checked_sub(1).and_then(|i| self.char(i));
            if c.is_ascii_digit() {
                if !(self.date() || self.time()) {
                    self.amount(None, false);
                }
                continue;
            }
            let next = self.char(self.at + 1);
            let digit_next = next.is_some_and(|n| n.is_ascii_digit());
            if c == '-' && digit_next && before.is_none_or(|b| b.is_whitespace()) {
                self.at += 1;
                self.amount(None, true);
                continue;
            }
            if let Some((_, unit)) = CURRENCIES.iter().find(|(sign, _)| sign.starts_with(c) && !c.is_alphabetic()) {
                let number = if next == Some(' ') { self.at + 2 } else { self.at + 1 };
                self.at += 1;
                if self.char(number).is_some_and(|n| n.is_ascii_digit()) {
                    self.at = number;
                    // "US$5" is said like "$5", and "HK$5" with a word before it.
                    if before == Some('S') && self.follows("us") {
                        self.out.truncate(self.out.len() - "US".len());
                    } else if before.is_some_and(is_letter) {
                        self.out.push(' ');
                    }
                    self.amount(Some(unit), false);
                }
                continue;
            }
            let vietnamese = self.language == "vi";
            match c {
                '&' if vietnamese => self.out.push_str(" và "),
                '+' if vietnamese => self.out.push_str(" cộng "),
                '=' if vietnamese => self.out.push_str(" bằng "),
                '=' if self.language == "en" => self.out.push_str(" equals "),
                '%' if vietnamese => self.out.push_str(" phần trăm "),
                '=' | '°' => self.out.push(' '),
                '/' if vietnamese && digit_next && before.is_some_and(|b| b.is_ascii_digit()) => {
                    self.out.push_str(" trên ");
                }
                // A leftover of something like "1.2.3", which is not one number.
                '.' | ',' | ':' if digit_next && before.is_some_and(|b| b.is_ascii_digit()) => self.out.push(' '),
                _ => self.out.push(c),
            }
            self.at += 1;
        }
    }

    fn char(&self, at: usize) -> Option<char> {
        self.text.get(at).copied()
    }

    /// The whole number at `from` and the position after it, if it has at most `most` digits.
    fn digits(&self, from: usize, most: usize) -> Option<(u32, usize)> {
        let count = self.text[from.min(self.text.len())..].iter().take_while(|c| c.is_ascii_digit()).count();
        if count == 0 || count > most {
            return None;
        }
        let value = self.text[from..from + count].iter().collect::<String>().parse().ok()?;
        Some((value, from + count))
    }

    /// True when `word` stands at `at` and is not just the beginning of a longer one.
    fn word_at(&self, at: usize, word: &str) -> bool {
        let length = word.chars().count();
        word.chars().enumerate().all(|(i, c)| self.char(at + i) == Some(c))
            && (!word.ends_with(char::is_alphabetic) || !self.char(at + length).is_some_and(|c| c.is_alphanumeric()))
    }

    /// Steps over `word` if it comes next.
    fn skip(&mut self, word: &str) {
        let from = self.at + usize::from(self.char(self.at) == Some(' '));
        if self.word_at(from, word) {
            self.at = from + word.chars().count();
        }
    }

    /// True when the text read so far ends with `word`.
    fn follows(&self, word: &str) -> bool {
        let before = self.out.trim_end().to_lowercase();
        before.strip_suffix(word).is_some_and(|rest| !rest.ends_with(char::is_alphanumeric))
    }

    /// 15/03/1998, 15.3.1998, 1998-03-15 and in Vietnamese also "ngày 15/3", "ngày 30-4" and "tháng 3/1998".
    fn date(&mut self) -> bool {
        let Some((a, end)) = self.digits(self.at, 4) else { return false };
        let Some(separator @ ('/' | '-' | '.')) = self.char(end) else { return false };
        let Some((b, end_b)) = self.digits(end + 1, 4) else { return false };
        let ends = |at: usize| !matches!(self.char(at), Some('/' | '-')) && self.digits(at, 9).is_none();
        let day = |d: u32| (1..=31).contains(&d);
        let month = |m: u32| (1..=12).contains(&m);

        if self.char(end_b) == Some(separator)
            && let Some((c, end_c)) = self.digits(end_b + 1, 4)
            && ends(end_c)
        {
            let written_year = |v: u32, from: usize, to: usize| to - from == 4 && v >= 1000;
            let (year, month_, day_) = if written_year(a, self.at, end) {
                (a, b, c)
            } else if !written_year(c, end_b + 1, end_c) {
                return false;
            } else if self.language == "en" && a <= 12 && separator == '/' {
                (c, a, b)
            } else {
                (c, b, a)
            };
            if !month(month_) || !day(day_) {
                return false;
            }
            let date = if self.language == "vi" {
                let word = if self.follows("ngày") { "" } else { "ngày " };
                Some(format!("{word}{day_} tháng {month_} năm {year}"))
            } else {
                icu::long_date(year as i32, month_, day_, self.language)
            };
            let Some(date) = date else { return false };
            self.out.push_str(&for_speech(&date, self.language));
            self.at = end_c;
            return true;
        }
        if self.language != "vi" || separator == '.' || !ends(end_b) {
            return false;
        }
        // "ngày 2-3" can be the days two and three, or two to three times a day.
        let is_day = day(a) && month(b) && (separator == '/' || a > b);
        let text = if is_day && DAYS.iter().any(|word| self.follows(word)) {
            format!("{a} tháng {b}")
        } else if self.follows("tháng") && month(a) && b >= 1000 {
            format!("{a} năm {b}")
        } else {
            return false;
        };
        self.out.push_str(&for_speech(&text, "vi"));
        self.at = end_b;
        true
    }

    /// 8:30, and 8h30 where people write it like that.
    fn time(&mut self) -> bool {
        let Some((hour, end)) = self.digits(self.at, 2) else { return false };
        let letter = matches!(self.language, "vi" | "fr") && self.char(end) == Some('h');
        if hour > 24 || !(self.char(end) == Some(':') || letter) {
            return false;
        }
        let (minute, end) = match self.digits(end + 1, 2) {
            Some((m, e)) if e == end + 3 && m < 60 => (m, e),
            None if letter && !self.char(end + 1).is_some_and(char::is_alphanumeric) => (0, end + 1),
            _ => return false,
        };
        if self.char(end) == Some(':') || self.char(end).is_some_and(|c| c.is_ascii_digit()) {
            return false;
        }
        self.at = end;
        let minutes = if minute == 0 { String::new() } else { minute.to_string() };
        let text = match self.language {
            "vi" => {
                // The word for the hour may already be there: "8:30 giờ".
                self.skip("giờ");
                let minutes = if minute == 0 { String::new() } else { format!(" {minute} phút") };
                for_speech(&format!("{hour} giờ{minutes}"), "vi")
            }
            "ja" if minute == 0 => format!("{hour}時"),
            "ja" => format!("{hour}時{minute}分"),
            "ko" if minute == 0 => format!("{hour}시"),
            "ko" => format!("{hour}시 {minute}분"),
            "zh-Hans" | "zh-Hant" if minute == 0 => format!("{hour}点"),
            "zh-Hans" | "zh-Hant" => format!("{hour}点{minute}分"),
            "fr" => format!("{hour} heure{} {minutes}", if hour < 2 { "" } else { "s" }),
            "de" => {
                self.skip("Uhr");
                format!("{hour} Uhr {minutes}")
            }
            "en" if minute == 0 => {
                let half = ["am", "pm", "AM", "PM", "a.m.", "p.m."];
                let from = self.at + usize::from(self.char(self.at) == Some(' '));
                if half.iter().any(|w| self.word_at(from, w)) { hour.to_string() } else { format!("{hour} o'clock") }
            }
            "en" if minute < 10 => format!("{hour} oh {minute}"),
            _ => format!("{hour} {minutes}"),
        };
        self.out.push_str(&text);
        true
    }

    /// A number with everything that belongs to it: sign, currency or unit, and the second half of a range.
    fn amount(&mut self, currency: Option<&str>, negative: bool) {
        let start = self.at;
        let mut number = self.number(start);
        if negative {
            number.value = -number.value;
        }
        self.at = number.end;
        // "A4", but not "気温は25°C".
        let glued = start.checked_sub(1).and_then(|i| self.char(i)).is_some_and(is_letter);
        if glued && self.language == "vi" {
            self.out.push(' ');
        }

        let parts = self.dashed_parts(number.end - 1);
        let is_result = parts == 2 && self.language == "vi" && self.tells_result();
        if !glued {
            self.short_magnitude(&mut number, currency.is_some());
        }
        let space = usize::from(self.char(self.at) == Some(' '));
        if parts > 2 {
            let text = self.one_by_one(&number.digits);
            self.out.push_str(&text);
        } else if let Some(unit) = currency {
            let word = MAGNITUDES.iter().find(|w| self.word_at(self.at + space, w));
            if let Some(word) = word {
                self.at += space + word.chars().count();
            }
            let text = self.with_unit(&number, unit, word.copied());
            self.out.push_str(&text);
        } else if let Some((sign, unit)) =
            CURRENCIES.iter().chain(UNITS).find(|(s, _)| !glued && self.word_at(self.at + space, s))
        {
            self.at += space + sign.chars().count();
            let text = self.with_unit(&number, unit, None);
            self.out.push_str(&text);
        } else {
            let text = self.words(&number, true);
            self.out.push_str(&text);
            // "1080p" has two words, but "1950s" is one.
            let letters = self.letters(self.at);
            let is_word = letters.chars().count() == 1 && !matches!(letters.as_str(), "e" | "s");
            if !letters.is_empty() && self.language == "vi" || is_word && text.ends_with(is_letter) {
                self.out.push(' ');
            }
        }
        if parts == 2 && matches!(self.char(self.at), Some('-' | '–' | '—')) {
            let to = self.number(self.at + 1).value;
            // The dash stays in "50-50" and in the result of a match.
            let range = match self.language {
                "vi" if to > number.value && !is_result => " đến ",
                "en" if to != number.value => " to ",
                _ => return,
            };
            self.out.push_str(range);
            self.at += 1;
        }
    }

    /// Takes the "M" of "5M" into the number, which is then spelled like any other.
    fn short_magnitude(&mut self, number: &mut Number, is_money: bool) {
        let spaced = self.char(self.at) == Some(' ');
        let from = self.at + usize::from(spaced);
        let letters = self.letters(from);
        let end = from + letters.chars().count();
        let Some((_, factor)) = SHORT_MAGNITUDES.iter().find(|(short, _)| *short == letters.to_lowercase()) else {
            return;
        };
        let is_fraction = number.value.fract() != 0.0;
        let is_magnitude = match letters.as_str() {
            // "£3 bn", but not "a $5 T-shirt".
            _ if spaced => is_money && letters.len() == 2,
            _ if is_money => true,
            "M" | "bn" => true,
            // A screen has "4K", gold has "24K", a door has "12B", and "5m" is a length.
            "K" | "k" => is_fraction || number.value >= 100.0,
            "B" => is_fraction,
            _ => false,
        };
        if is_magnitude && !self.char(end).is_some_and(|c| c.is_ascii_digit()) {
            let value = (number.value * factor).round();
            *number = Number { value, digits: format!("{:.0}", value.abs()), plain: false, end };
            self.at = end;
        }
    }

    fn letters(&self, at: usize) -> String {
        self.text[at.min(self.text.len())..].iter().take_while(|c| is_letter(**c)).collect()
    }

    /// Whether the next number belongs to the result of a match: "Tỷ số đang là 1-2", "thua 1-2".
    fn tells_result(&self) -> bool {
        let sentence = self.out.rsplit(['.', '!', '?', '\n']).next().unwrap_or_default().to_lowercase();
        ["tỷ số", "tỉ số"].iter().any(|word| sentence.contains(word))
            || ["thắng", "thua", "hòa", "hoà", "dẫn"].iter().any(|word| self.follows(word))
    }

    /// "10-15" has two parts and is a range. "090-123-4567" has more and is not.
    fn dashed_parts(&self, at: usize) -> usize {
        let part = |c: &char| c.is_ascii_digit() || matches!(c, '-' | '–' | '—');
        let from = at - self.text[..at].iter().rev().take_while(|c| part(c)).count();
        let to = at + self.text[at..].iter().take_while(|c| part(c)).count();
        self.text[from..to].split(|c| !c.is_ascii_digit()).filter(|p| !p.is_empty()).count()
    }

    /// Reads the digits at `at` with their separators.
    fn number(&self, at: usize) -> Number {
        let run = |from: usize| self.text[from..].iter().take_while(|c| c.is_ascii_digit()).count();
        let text = |from: usize, to: usize| self.text[from..to].iter().collect::<String>();
        let first_end = at + run(at);
        let first = text(at, first_end);

        // The middle of something like "1.2.3", which was not one number.
        let leftover = at >= 2 && matches!(self.text[at - 1], '.' | ',') && self.text[at - 2].is_ascii_digit();
        // Every separator with the digits after it.
        let mut parts: Vec<(char, String)> = vec![];
        let mut end = first_end;
        while !leftover && let Some(separator @ ('.' | ',' | ' ' | '\u{a0}' | '\u{202f}' | '\'' | '’')) = self.char(end)
        {
            let length = run(end + 1);
            let is_space = separator.is_whitespace();
            if length == 0 || (is_space && (length != 3 || !self.groups_with_spaces(separator))) {
                break;
            }
            parts.push((separator, text(end + 1, end + 1 + length)));
            end += 1 + length;
        }

        let groups = |parts: &[(char, String)]| {
            (1..=3).contains(&first.len())
                && first != "0"
                && parts.iter().all(|(s, _)| *s == parts[0].0)
                && parts.iter().rev().enumerate().all(|(i, (s, d))| {
                    // India writes 12,50,000.
                    d.len() == 3 || (i > 0 && *s == ',' && d.len() == 2)
                })
        };
        let joined = |parts: &[(char, String)]| parts.iter().fold(first.clone(), |all, (_, digits)| all + digits);
        let number = |digits: String, fraction: Option<&str>, end: usize| Number {
            value: format!("{digits}.{}", fraction.unwrap_or("0")).parse().unwrap_or(0.0),
            plain: digits == first && fraction.is_none(),
            digits,
            end,
        };
        match parts.as_slice() {
            [] => number(first.clone(), None, end),
            [(separator, digits)] => {
                let decimal = matches!(separator, '.' | ',');
                // Nobody writes a zero at the end of a fraction. "5,000" then comes from another language.
                let is_group = !decimal || self.grouping_sign() == *separator || digits.ends_with('0');
                if groups(&parts) && is_group {
                    number(joined(&parts), None, end)
                } else if decimal {
                    number(first.clone(), Some(digits), end)
                } else {
                    number(first.clone(), None, first_end)
                }
            }
            all if groups(all) => number(joined(all), None, end),
            [front @ .., (separator, digits)]
                if groups(front) && matches!(separator, '.' | ',') && *separator != front[0].0 =>
            {
                number(joined(front), Some(digits), end)
            }
            _ => number(first.clone(), None, first_end),
        }
    }

    /// The sign between thousands when a number has only one sign.
    fn grouping_sign(&self) -> char {
        if matches!(self.language, "en" | "ja" | "ko" | "hi" | "zh-Hans" | "zh-Hant") { ',' } else { '.' }
    }

    fn groups_with_spaces(&self, space: char) -> bool {
        const LANGUAGES: &[&str] =
            &["fr", "ru", "uk", "pl", "cs", "sk", "bg", "fi", "sv", "hu", "et", "lv", "lt", "no"];
        space != ' ' || LANGUAGES.contains(&self.language)
    }

    /// The number as the voice should get it. `year` allows the short form for 1998.
    fn words(&self, number: &Number, year: bool) -> String {
        let digits = &number.digits;
        let is_four = self.language == "vi" && digits == "4" && number.plain;
        if is_four && ["tháng", "thứ"].iter().any(|word| self.follows(word)) {
            // April and Wednesday have their own word for it.
            return "tư".into();
        }
        // Telephone numbers, "007" and anything too long to be an amount.
        if digits.len() > 15 || (digits.len() > 1 && digits.starts_with('0')) {
            return self.one_by_one(digits);
        }
        let small = number.value.fract() == 0.0 && (0.0..1000.0).contains(&number.value);
        // The Chinese voice reads "1998年" digit by digit.
        let named_year = self.language.starts_with("zh") && self.char(number.end) == Some('年');
        if (small || named_year && number.plain) && self.language != "vi" {
            return digits.clone();
        }
        // Other languages read years like any number.
        let year = year
            && number.plain
            && matches!(self.language, "en" | "de" | "nl" | "da" | "sv")
            && (1100.0..2100.0).contains(&number.value);
        icu::spell(number.value, self.language, year).unwrap_or_else(|| digits.clone())
    }

    fn one_by_one(&self, digits: &str) -> String {
        let digit = |c: char| match (self.language, c.to_digit(10)) {
            ("vi", Some(d)) => icu::spell(f64::from(d), "vi", false).unwrap_or_default(),
            _ => c.to_string(),
        };
        digits.chars().map(digit).collect::<Vec<_>>().join(" ")
    }

    /// The number with the name of its unit, in the order of the language.
    fn with_unit(&self, number: &Number, unit: &str, magnitude: Option<&str>) -> String {
        let words = self.words(number, false);
        let amount = match magnitude {
            Some(word) => format!("{words} {word}"),
            None => words,
        };
        // Units after "million" are plural.
        let value = if magnitude.is_some() { 5.0 } else { number.value.abs() };
        let Some(mut text) = icu::with_unit(value, unit, self.language) else { return amount };
        let from = text.find(|c: char| c.is_ascii_digit()).unwrap_or(0);
        let to = text.rfind(|c: char| c.is_ascii_digit()).map_or(0, |i| i + 1);
        text.replace_range(from..to, "#");
        let names = SPOKEN_NAMES.iter().find(|(l, _)| *l == self.language).map_or(&[][..], |(_, names)| names);
        for (written, spoken) in names {
            text = text.replace(written, spoken);
        }
        text.replace('#', &amount)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(language: &str, cases: &[(&str, &str)]) {
        for (written, spoken) in cases {
            assert_eq!(for_speech(written, language), *spoken, "{language}: {written}");
        }
    }

    #[test]
    fn vietnamese_numbers_become_words() {
        check(
            "vi",
            &[
                ("Giá 1.250.000 đồng", "Giá một triệu hai trăm năm mươi nghìn đồng"),
                ("Giá 50.000đ.", "Giá năm mươi nghìn đồng."),
                ("Tôi có $5 và 1.250 €", "Tôi có năm đô la và một nghìn hai trăm năm mươi ơ rô"),
                ("Tăng 3,5%", "Tăng ba phẩy năm phần trăm"),
                ("Cao 1.5 m", "Cao một phẩy năm mét"),
                ("Chạy 60 km/h", "Chạy sáu mươi ki lô mét trên giờ"),
                ("Mất 10-15 phút", "Mất mười đến mười lăm phút"),
                ("Lạnh -5°C", "Lạnh âm năm độ C"),
                ("Phòng A4", "Phòng A bốn"),
                ("Gọi 0901", "Gọi không chín không một"),
            ],
        );
    }

    #[test]
    fn vietnamese_dates_and_times_become_words() {
        check(
            "vi",
            &[
                ("Sinh ngày 15/3/1998", "Sinh ngày mười lăm tháng ba năm một nghìn chín trăm chín mươi tám"),
                ("Hẹn 2/9/2026 nhé", "Hẹn ngày hai tháng chín năm hai nghìn không trăm hai mươi sáu nhé"),
                ("ngày 15/3, lúc 8:30", "ngày mười lăm tháng ba, lúc tám giờ ba mươi phút"),
                ("tháng 3/2026", "tháng ba năm hai nghìn không trăm hai mươi sáu"),
                ("Từ 8h đến 9h15", "Từ tám giờ đến chín giờ mười lăm phút"),
                ("Mở cửa 24/7", "Mở cửa hai mươi tư trên bảy"),
            ],
        );
    }

    #[test]
    fn english_keeps_small_numbers_and_spells_large_ones() {
        check(
            "en",
            &[
                ("It costs $1,250 a month.", "It costs one thousand two hundred fifty dollars a month."),
                ("I have $5 and €20.", "I have 5 dollars and 20 euros."),
                ("A $1.5 million house", "A one point five million dollars house"),
                ("Pi is 3.142.", "Pi is three point one four two."),
                ("Since 1998", "Since nineteen ninety-eight"),
                ("She was 22nd of 30.", "She was 22nd of 30."),
                ("born 03/15/1998", "born March 15, nineteen ninety-eight"),
                ("born 15/03/1998", "born March 15, nineteen ninety-eight"),
                ("born 1998-03-15", "born March 15, nineteen ninety-eight"),
                ("at 8:30, 8:00 PM, 9:05 or 10:00", "at 8 30, 8 PM, 9 oh 5 or 10 o'clock"),
                ("25°C, 10 km, 80%", "25 degrees Celsius, 10 kilometers, 80 percent"),
                ("10-15 people", "10 to 15 people"),
                ("Call 555-123-4567", "Call 5 5 5-1 2 3-4 5 6 7"),
                ("version 1.2.3", "version 1 2 3"),
            ],
        );
    }

    #[test]
    fn short_amounts_are_read_in_full() {
        check(
            "en",
            &[
                ("They raised $5M.", "They raised five million dollars."),
                (
                    "a $5.5bn deal, or £3 bn",
                    "a five billion five hundred million dollars deal, or three billion pounds",
                ),
                ("My car cost $100k.", "My car cost one hundred thousand dollars."),
                ("It costs US$1,250.", "It costs one thousand two hundred fifty dollars."),
                ("The US $5 bill, and HK$50", "The US 5 dollars bill, and HK 50 dollars"),
                ("1.5M views, 100K likes", "one million five hundred thousand views, one hundred thousand likes"),
                ("a $10 T-shirt", "a 10 dollars T-shirt"),
                ("A 4K screen, 24K gold, 5G and seat 12B", "A 4K screen, 24K gold, 5G and seat 12B"),
                ("in 1080p at 1.5x", "in one thousand eighty p at one point five x"),
            ],
        );
        check(
            "vi",
            &[
                ("Họ gọi vốn được $5M.", "Họ gọi vốn được năm triệu đô la."),
                ("Vé giá US$5.", "Vé giá năm đô la."),
                ("Lương $100K một năm", "Lương một trăm nghìn đô la một năm"),
                ("Video có 1.5M lượt xem", "Video có một triệu năm trăm nghìn lượt xem"),
                ("Nhẫn vàng 24K", "Nhẫn vàng hai mươi tư K"),
            ],
        );
        check("de", &[("Das kostet $5M.", "Das kostet fünf Millionen Dollar.")]);
        check("ja", &[("約$5Mです", "約五百万ドルです")]);
    }

    #[test]
    fn a_dash_is_a_range_only_between_two_limits() {
        check(
            "en",
            &[
                ("It's 50-50.", "It's 50-50."),
                ("They won 3-1 after a 1-1 draw.", "They won 3 to 1 after a 1-1 draw."),
                ("a 9-5 job", "a 9 to 5 job"),
                ("5,000-10,000 people", "five thousand to ten thousand people"),
            ],
        );
        check(
            "vi",
            &[
                ("Tỷ số là 2-1.", "Tỷ số là hai-một."),
                ("Tỷ số hiện tại là 1-2.", "Tỷ số hiện tại là một-hai."),
                ("Đội nhà thua 0-3.", "Đội nhà thua không-ba."),
                ("Cơ hội là 50-50.", "Cơ hội là năm mươi-năm mươi."),
                ("Cần 500-1.000 người.", "Cần năm trăm đến một nghìn người."),
                ("Tăng 1,5-2,5%", "Tăng một phẩy năm đến hai phẩy năm phần trăm"),
            ],
        );
    }

    #[test]
    fn vietnamese_days_are_read_like_people_say_them() {
        check(
            "vi",
            &[
                ("Chiều 15/3, tại Hà Nội", "Chiều mười lăm tháng ba, tại Hà Nội"),
                ("nghỉ lễ 30-4", "nghỉ lễ ba mươi tháng tư"),
                ("tháng 3-2026", "tháng ba năm hai nghìn không trăm hai mươi sáu"),
                ("Uống mỗi ngày 2-3 lần.", "Uống mỗi ngày hai đến ba lần."),
                ("Hẹn thứ 4 tuần sau, lúc 4 giờ", "Hẹn thứ tư tuần sau, lúc bốn giờ"),
            ],
        );
    }

    #[test]
    fn thousands_are_known_in_the_way_of_another_language() {
        check(
            "vi",
            &[
                ("Có 5,000 người.", "Có năm nghìn người."),
                ("Giá $2,500", "Giá hai nghìn năm trăm đô la"),
                ("Số pi là 3,142.", "Số pi là ba phẩy một bốn hai."),
                ("Mất 0,500 giây", "Mất không phẩy năm giây"),
            ],
        );
        check("de", &[("5,000 Menschen", "fünftausend Menschen"), ("3,142", "drei Komma eins vier zwei")]);
        check("en", &[("There were 5.000 people.", "There were five thousand people.")]);
    }

    #[test]
    fn separators_follow_the_language() {
        check(
            "de",
            &[
                ("1.250 Euro", "eintausendzweihundertfünfzig Euro"),
                ("um 8:30 Uhr", "um 8 Uhr 30"),
                ("am 15.3.1998", "am 15. März neunzehnhundertachtundneunzig"),
            ],
        );
        check("fr", &[("1 250 € hier", "mille deux cent cinquante euros hier"), ("à 8h30", "à 8 heures 30")]);
        check("es", &[("Cuesta 1.250,50 €", "Cuesta mil doscientos cincuenta coma cinco euros")]);
        check("hi", &[("12,50,000", "बारह लाख पचास हज़ार")]);
        check("ja", &[("¥1,250です。", "千二百五十円です。"), ("8:30に", "8時30分に")]);
        check("ko", &[("80%", "80퍼센트")]);
        check("zh-Hans", &[("1998年8:30，1,250米", "1998年8点30分，一千二百五十米"), ("3.5公里", "三点五公里")]);
    }

    #[test]
    fn markup_and_silent_characters_disappear() {
        check(
            "en",
            &[
                ("<i>Hello</i> **world** 👋🏽", "Hello world"),
                ("I ❤️ you ♪", "I you"),
                ("a < b", "a b"),
                ("nul\0 and\u{200b} more", "nul and more"),
                ("[sighs] (quietly) #1 | ok", "sighs quietly 1 ok"),
                ("👋", ""),
            ],
        );
        check("vi", &[("Anh & em", "Anh và em"), ("Được rồi !", "Được rồi!")]);
        check("hi", &[("हिन्दी में।", "हिन्दी में।")]);
        check("ja", &[("「はい」、そうです！", "「はい」、そうです！")]);
        check("ar", &[("مَرحبًا؟", "مَرحبًا؟")]);
    }

    #[test]
    fn odd_input_does_not_break_the_reader() {
        for text in
            ["", "$", "-", "1.", "1,", "$ ", "5/", "8:", "1/2/3/4", "99:99", "1.250.00", "9".repeat(60).as_str()]
        {
            for language in ["vi", "en", "de", "ja", "xx"] {
                for_speech(text, language);
            }
        }
    }
}
