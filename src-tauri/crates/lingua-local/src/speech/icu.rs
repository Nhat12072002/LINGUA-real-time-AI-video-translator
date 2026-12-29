//! Numbers, units and dates in words, for every language, and letters with their accents.
//! The rules come from ICU, which has been a part of Windows since version 1903.

use std::ffi::{CString, c_char, c_void};
use std::ptr::{null, null_mut};

/// Longest text that ICU may return here, in UTF-16 units.
const LONGEST: usize = 512;
const SPELLOUT: i32 = 5; // UNUM_SPELLOUT
const DEFAULT_RULESET: i32 = 6; // UNUM_DEFAULT_RULESET
const DATE_LONG: i32 = 1; // UDAT_LONG
const NO_TIME: i32 = -1; // UDAT_NONE

#[link(name = "icu", kind = "raw-dylib")]
unsafe extern "C" {
    fn unum_open(
        style: i32,
        pattern: *const u16,
        length: i32,
        locale: *const c_char,
        error: *mut c_void,
        status: *mut i32,
    ) -> *mut c_void;
    fn unum_setTextAttribute(format: *mut c_void, tag: i32, value: *const u16, length: i32, status: *mut i32);
    fn unum_formatDouble(
        format: *const c_void,
        number: f64,
        result: *mut u16,
        capacity: i32,
        position: *mut c_void,
        status: *mut i32,
    ) -> i32;
    fn unum_close(format: *mut c_void);

    fn unumf_openForSkeletonAndLocale(
        skeleton: *const u16,
        length: i32,
        locale: *const c_char,
        status: *mut i32,
    ) -> *mut c_void;
    fn unumf_openResult(status: *mut i32) -> *mut c_void;
    fn unumf_formatDouble(format: *const c_void, number: f64, result: *mut c_void, status: *mut i32);
    fn unumf_resultToString(result: *const c_void, buffer: *mut u16, capacity: i32, status: *mut i32) -> i32;
    fn unumf_close(format: *mut c_void);
    fn unumf_closeResult(result: *mut c_void);

    fn udat_open(
        time: i32,
        date: i32,
        locale: *const c_char,
        zone: *const u16,
        zone_length: i32,
        pattern: *const u16,
        pattern_length: i32,
        status: *mut i32,
    ) -> *mut c_void;
    fn udat_format(
        format: *const c_void,
        time: f64,
        result: *mut u16,
        capacity: i32,
        position: *mut c_void,
        status: *mut i32,
    ) -> i32;
    fn udat_close(format: *mut c_void);

    fn utrans_openU(
        id: *const u16,
        length: i32,
        direction: i32,
        rules: *const u16,
        rules_length: i32,
        error: *mut c_void,
        status: *mut i32,
    ) -> *mut c_void;
    fn utrans_transUChars(
        converter: *const c_void,
        text: *mut u16,
        length: *mut i32,
        capacity: i32,
        start: i32,
        limit: *mut i32,
        status: *mut i32,
    );
    fn utrans_close(converter: *mut c_void);

    fn unorm2_getNFCInstance(status: *mut i32) -> *const c_void;
    fn unorm2_getNFDInstance(status: *mut i32) -> *const c_void;
    fn unorm2_normalize(
        form: *const c_void,
        text: *const u16,
        length: i32,
        result: *mut u16,
        capacity: i32,
        status: *mut i32,
    ) -> i32;
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// Always 0 to 9, also for languages with digits of their own.
fn locale(language: &str) -> Option<CString> {
    CString::new(format!("{language}@numbers=latn")).ok()
}

/// Calls `fill` with a buffer and returns the text it wrote. Soft hyphens inside words are removed.
fn collect(fill: impl FnOnce(*mut u16, i32, *mut i32) -> i32) -> Option<String> {
    let mut buffer = [0u16; LONGEST];
    let mut status = 0;
    let length = fill(buffer.as_mut_ptr(), LONGEST as i32, &mut status);
    // Positive values are errors, negative ones are remarks.
    if status > 0 {
        return None;
    }
    let text = String::from_utf16_lossy(buffer.get(..usize::try_from(length).ok()?)?);
    Some(text.replace('\u{ad}', "")).filter(|t| !t.is_empty())
}

/// 21 as "twenty-one". Years have their own form in some languages: "nineteen ninety-eight".
pub fn spell(value: f64, language: &str, year: bool) -> Option<String> {
    let locale = locale(language)?;
    let mut status = 0;
    // SAFETY: every pointer is valid for the call, and the format is closed once.
    unsafe {
        let format = unum_open(SPELLOUT, null(), 0, locale.as_ptr(), null_mut(), &mut status);
        if status > 0 || format.is_null() {
            return None;
        }
        if year {
            // Languages without such a rule keep the usual one.
            let rule = wide("%spellout-numbering-year");
            unum_setTextAttribute(format, DEFAULT_RULESET, rule.as_ptr(), rule.len() as i32, &mut 0);
        }
        let text =
            collect(|buffer, capacity, status| unum_formatDouble(format, value, buffer, capacity, null_mut(), status));
        unum_close(format);
        text
    }
}

/// The number with the full name of a unit, for example "5 kilometers".
/// `unit` is a part of an ICU number skeleton: `currency/USD`, `measure-unit/length-kilometer`.
pub fn with_unit(value: f64, unit: &str, language: &str) -> Option<String> {
    let locale = locale(language)?;
    let skeleton = wide(&format!("{unit} unit-width-full-name group-off .######"));
    let mut status = 0;
    // SAFETY: every pointer is valid for the call, and both objects are closed once.
    unsafe {
        let format =
            unumf_openForSkeletonAndLocale(skeleton.as_ptr(), skeleton.len() as i32, locale.as_ptr(), &mut status);
        if status > 0 || format.is_null() {
            return None;
        }
        let result = unumf_openResult(&mut status);
        unumf_formatDouble(format, value, result, &mut status);
        let text = (status <= 0)
            .then(|| collect(|buffer, capacity, status| unumf_resultToString(result, buffer, capacity, status)))
            .flatten();
        unumf_closeResult(result);
        unumf_close(format);
        text
    }
}

/// "March 15, 1998", as it is written in `language`. Nothing for a day that does not exist.
pub fn long_date(year: i32, month: u32, day: u32, language: &str) -> Option<String> {
    let next_month = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
    let first = days_since_1970(year, month, 1);
    if !(first..days_since_1970(next_month.0, next_month.1, 1)).contains(&(first + i64::from(day) - 1)) {
        return None;
    }
    let locale = locale(language)?;
    let zone = wide("UTC");
    let mut status = 0;
    // SAFETY: every pointer is valid for the call, and the format is closed once.
    unsafe {
        let format =
            udat_open(NO_TIME, DATE_LONG, locale.as_ptr(), zone.as_ptr(), zone.len() as i32, null(), 0, &mut status);
        if status > 0 || format.is_null() {
            return None;
        }
        let time = days_since_1970(year, month, day) as f64 * 86_400_000.0;
        let text = collect(|buffer, capacity, status| udat_format(format, time, buffer, capacity, null_mut(), status));
        udat_close(format);
        text
    }
}

/// Joins letters with the accents behind them, so that "ế" is one character.
pub fn compose(text: &str) -> String {
    // SAFETY: ICU returns an object that it keeps for ever.
    normalize(text, |status| unsafe { unorm2_getNFCInstance(status) })
}

/// Takes the accents off their letters and writes them behind.
pub fn decompose(text: &str) -> String {
    // SAFETY: ICU returns an object that it keeps for ever.
    normalize(text, |status| unsafe { unorm2_getNFDInstance(status) })
}

fn normalize(text: &str, form: impl FnOnce(&mut i32) -> *const c_void) -> String {
    let written = wide(text);
    // A letter of Vietnamese has two accents, and one of ancient Greek three.
    let mut result = vec![0u16; 4 * written.len()];
    let mut status = 0;
    let form = form(&mut status);
    if status > 0 || form.is_null() || text.is_ascii() {
        return text.to_owned();
    }
    // SAFETY: both buffers are valid for the call and as long as it is told.
    let length = unsafe {
        let (from, to) = (written.as_ptr(), result.as_mut_ptr());
        unorm2_normalize(form, from, written.len() as i32, to, result.len() as i32, &mut status)
    };
    match usize::try_from(length).ok().and_then(|length| result.get(..length)) {
        Some(found) if status <= 0 => String::from_utf16_lossy(found),
        _ => text.to_owned(),
    }
}

/// Chinese in simplified letters: "頭髮" as "头发".
pub fn simplify(text: &str) -> String {
    transform(text, "Traditional-Simplified")
}

/// Chinese in traditional letters: "头发" as "頭髮". The letters around tell which one is meant.
pub fn traditional(text: &str) -> String {
    transform(text, "Simplified-Traditional")
}

fn transform(text: &str, rules: &str) -> String {
    let id = wide(rules);
    let mut letters = wide(text);
    let written = letters.len() as i32;
    let (mut length, mut limit, mut status) = (written, written, 0);
    // A letter never becomes longer than two.
    letters.resize(2 * letters.len(), 0);
    // SAFETY: the text is as long as ICU is told, and the converter is closed once.
    unsafe {
        let converter = utrans_openU(id.as_ptr(), id.len() as i32, 0, null(), 0, null_mut(), &mut status);
        if status > 0 || converter.is_null() {
            return text.to_owned();
        }
        let (from, capacity) = (letters.as_mut_ptr(), letters.len() as i32);
        utrans_transUChars(converter, from, &mut length, capacity, 0, &mut limit, &mut status);
        utrans_close(converter);
    }
    match usize::try_from(length).ok().and_then(|length| letters.get(..length)) {
        Some(found) if status <= 0 => String::from_utf16_lossy(found),
        _ => text.to_owned(),
    }
}

/// Days in the Gregorian calendar, counted in years that start in March.
fn days_since_1970(year: i32, month: u32, day: u32) -> i64 {
    let year = i64::from(year) - i64::from(month <= 2);
    let month = i64::from(month + 9) % 12;
    let century = year.div_euclid(400);
    let in_century = year.rem_euclid(400);
    let day_of_year = (153 * month + 2) / 5 + i64::from(day) - 1;
    century * 146_097 + in_century * 365 + in_century / 4 - in_century / 100 + day_of_year - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_become_words_in_many_languages() {
        let spell = |v, l| spell(v, l, false).unwrap();
        assert_eq!(spell(1_250_000.0, "vi"), "một triệu hai trăm năm mươi nghìn");
        assert_eq!(spell(1_250.0, "de"), "eintausendzweihundertfünfzig");
        assert_eq!(spell(3.5, "fr"), "trois virgule cinq");
        assert_eq!(spell(-7.0, "en"), "minus seven");
        assert_eq!(super::spell(1998.0, "en", true).unwrap(), "nineteen ninety-eight");
    }

    #[test]
    fn units_follow_the_grammar_of_the_language() {
        let unit = |v, u, l| with_unit(v, u, l).unwrap();
        assert_eq!(unit(1.0, "measure-unit/length-kilometer", "en"), "1 kilometer");
        assert_eq!(unit(2.5, "measure-unit/length-kilometer", "en"), "2.5 kilometers");
        assert_eq!(unit(1250.0, "currency/EUR", "es"), "1250 euros");
        assert_eq!(unit(5.0, "measure-unit/length-kilometer", "ru"), "5 километров");
        assert_eq!(with_unit(1.0, "no such unit", "en"), None);
    }

    #[test]
    fn dates_are_written_out() {
        assert_eq!(long_date(1998, 3, 15, "en").unwrap(), "March 15, 1998");
        assert_eq!(long_date(2024, 2, 29, "de").unwrap(), "29. Februar 2024");
        assert_eq!(long_date(1969, 12, 31, "fr").unwrap(), "31 décembre 1969");
        assert_eq!(long_date(2023, 2, 29, "en"), None);
    }

    #[test]
    fn traditional_letters_become_simplified_ones() {
        assert_eq!(simplify("她的頭髮很長，乾淨，著名。"), "她的头发很长，干净，著名。");
        assert_eq!(simplify("什么 abc é 👋"), "什么 abc é 👋");
        assert_eq!(simplify(""), "");
    }

    #[test]
    fn simplified_letters_become_traditional_ones() {
        assert_eq!(traditional("她的头发很长，干净，发展。"), "她的頭髮很長，乾淨，發展。");
        assert_eq!(traditional("皇后在後面 abc 👋"), "皇后在後面 abc 👋", "what is traditional stays as it is");
        assert_eq!(traditional(""), "");
    }

    #[test]
    fn accents_are_joined_and_taken_apart() {
        assert_eq!(compose("tie\u{302}\u{301}ng Vie\u{323}\u{302}t"), "tiếng Việt");
        assert_eq!(decompose("Nguyễn"), "Nguye\u{302}\u{303}n");
        assert_eq!(compose(&decompose("Đường ế 中文 가")), "Đường ế 中文 가");
        assert_eq!((compose(""), decompose("abc")), (String::new(), "abc".into()));
    }
}
