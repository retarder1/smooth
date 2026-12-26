//! English is the source language; the key is the English text itself.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

/// What the interface is written in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    English,
    Polish,
    German,
}

static LANGUAGE: AtomicU8 = AtomicU8::new(0);

pub fn set(l: Language) {
    LANGUAGE.store(l as u8, Ordering::Relaxed);
}
pub fn language() -> Language {
    match LANGUAGE.load(Ordering::Relaxed) {
        1 => Language::Polish,
        2 => Language::German,
        _ => Language::English,
    }
}
/// The two letters services on the web know the language by.
pub fn code() -> &'static str {
    match language() {
        Language::English => "en",
        Language::Polish => "pl",
        Language::German => "de",
    }
}
/// `1.5` the way the language writes it: `1,5` in Polish and German.
pub fn decimal(s: String) -> String {
    match language() {
        Language::English => s,
        Language::Polish | Language::German => s.replace('.', ","),
    }
}

type Table = HashMap<&'static str, &'static str>;
fn table(l: Language) -> Option<&'static Table> {
    static PL: OnceLock<Table> = OnceLock::new();
    static DE: OnceLock<Table> = OnceLock::new();
    let read = |s: &'static str| s.lines().filter_map(|l| l.split_once(" = ")).collect();
    match l {
        Language::English => None,
        Language::Polish => Some(PL.get_or_init(|| read(include_str!("pl.txt")))),
        Language::German => Some(DE.get_or_init(|| read(include_str!("de.txt")))),
    }
}
fn find(en: &str) -> Option<&'static str> {
    table(language())?.get(en).copied()
}

pub fn tr(en: &'static str) -> &'static str {
    find(en).unwrap_or(en)
}
/// Whether every language has a text for it.
pub fn known(en: &str) -> bool {
    [Language::Polish, Language::German].into_iter().filter_map(table).all(|t| t.contains_key(en))
}

/// `n` of something, with Polish plural forms: `plural(5, "app", "apps", ["aplikacja", "aplikacje", "aplikacji"])`.
/// German has two forms like English, and both are in `de.txt`.
pub fn plural(n: u64, one: &str, many: &str, pl: [&str; 3]) -> String {
    let en = if n == 1 { one } else { many };
    let word = match language() {
        Language::Polish => match (n, n % 10, n % 100) {
            (1, ..) => pl[0],
            (_, 2..=4, t) if !(12..=14).contains(&t) => pl[1],
            _ => pl[2],
        },
        _ => find(en).unwrap_or(en),
    };
    format!("{n} {word}")
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const MONTHS_PL: [&str; 12] = ["stycznia", "lutego", "marca", "kwietnia", "maja", "czerwca", "lipca", "sierpnia", "września", "października", "listopada", "grudnia"];
const MONTHS_PL_NOM: [&str; 12] = ["Styczeń", "Luty", "Marzec", "Kwiecień", "Maj", "Czerwiec", "Lipiec", "Sierpień", "Wrzesień", "Październik", "Listopad", "Grudzień"];
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const DAYS_PL: [&str; 7] = ["poniedziałek", "wtorek", "środa", "czwartek", "piątek", "sobota", "niedziela"];
const SHORT_PL: [&str; 7] = ["pon.", "wt.", "śr.", "czw.", "pt.", "sob.", "niedz."];
const MONTHS_DE: [&str; 12] = ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"];
const DAYS_DE: [&str; 7] = ["Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag", "Sonntag"];
const SHORT_DE: [&str; 7] = ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"];

pub fn weekday(w: usize) -> &'static str {
    match language() {
        Language::English => DAYS[w % 7],
        Language::Polish => DAYS_PL[w % 7],
        Language::German => DAYS_DE[w % 7],
    }
}
pub fn weekday_short(w: usize) -> &'static str {
    match language() {
        Language::English => &DAYS[w % 7][..3],
        Language::Polish => SHORT_PL[w % 7],
        Language::German => SHORT_DE[w % 7],
    }
}
pub fn month(m: u8) -> &'static str {
    let i = (m.max(1) as usize - 1) % 12;
    match language() {
        Language::English => MONTHS[i],
        Language::Polish => MONTHS_PL_NOM[i],
        Language::German => MONTHS_DE[i],
    }
}
/// Polish names of days are written small, but not at the beginning of a line.
pub fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}
/// `Thursday, December 24` / `czwartek, 24 grudnia` / `Donnerstag, 24. Dezember`.
pub fn long_date(d: crate::date::Date) -> String {
    let i = (d.m.max(1) as usize - 1) % 12;
    let day = weekday(d.weekday());
    match language() {
        Language::English => format!("{day}, {} {}", MONTHS[i], d.d),
        Language::Polish => format!("{day}, {} {}", d.d, MONTHS_PL[i]),
        Language::German => format!("{day}, {}. {}", d.d, MONTHS_DE[i]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plurals_and_dates() {
        let p = ["plik", "pliki", "plików"];
        let f = |n| plural(n, "file", "files", p);
        assert_eq!((f(1), f(2)), ("1 file".into(), "2 files".into()));
        set(Language::Polish);
        assert_eq!((0..7).map(|d| capital(weekday(d))).collect::<String>(), "PoniedziałekWtorekŚrodaCzwartekPiątekSobotaNiedziela");
        assert_eq!([f(1), f(3), f(5), f(12), f(22)], ["1 plik", "3 pliki", "5 plików", "12 plików", "22 pliki"].map(String::from));
        assert_eq!(long_date(crate::date::Date::new(2026, 12, 24)), "czwartek, 24 grudnia");
        set(Language::German);
        let w = |n| plural(n, "account with limits", "accounts with limits", ["", "", ""]);
        assert_eq!([w(1), w(2), w(21)], ["1 Konto mit Limits", "2 Konten mit Limits", "21 Konten mit Limits"].map(String::from));
        assert_eq!(long_date(crate::date::Date::new(2026, 12, 24)), "Donnerstag, 24. Dezember");
        assert_eq!((weekday_short(2), month(3), tr("Settings"), decimal("1.5".into())), ("Mi", "März", "Einstellungen", "1,5".into()));
        set(Language::English);
        assert_eq!(long_date(crate::date::Date::new(2026, 12, 24)), "Thursday, December 24");
    }
    /// A text that German lacks would show up in English there, and a lost `{}` would drop a name or a number.
    #[test]
    fn german_has_every_text() {
        let (pl, de) = (table(Language::Polish).unwrap(), table(Language::German).unwrap());
        let missing: Vec<_> = pl.keys().filter(|k| !de.contains_key(*k)).collect();
        assert!(missing.is_empty(), "not in de.txt: {missing:?}");
        let lost: Vec<_> = de.iter().filter(|(k, v)| k.matches("{}").count() != v.matches("{}").count()).collect();
        assert!(lost.is_empty(), "{lost:?}");
        assert_eq!(de.len(), include_str!("de.txt").lines().count(), "a line is there twice or has no \" = \"");
    }
}
