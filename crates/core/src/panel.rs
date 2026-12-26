//! The plan limits the Claude app shows, found again in what its window tells assistive technology: a tree of short
//! texts. Conversations are in the same tree and may speak of limits too, so a text alone proves nothing: what counts
//! is a small group with a limit, how much of it is used, and a bar or the time of its reset.
use crate::date::{Date, DAY};
use crate::usage::{Plan, Window};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Node {
    /// How far inside the window it is. The nodes are in the order of reading.
    pub depth: u16,
    pub text: String,
    /// How full a progress bar is, 0–1.
    pub bar: Option<f32>,
    /// Something can be folded out here.
    pub folds: bool,
}

/// A group of more parts than this is not the panel but the page around it.
const GROUP: usize = 120;
/// An explanation, or something somebody has written. A panel has a few of these at most.
const LONG: usize = 90;
const EXPLAINED: usize = 3;

const MODELS: [&str; 4] = ["Fable", "Opus", "Sonnet", "Haiku"];

#[derive(Clone, Debug, PartialEq)]
enum Of {
    Session,
    /// "Weekly", with nothing said about what.
    Week,
    Everything,
    Model(&'static str),
}

fn any(s: &str, of: &[&str]) -> bool {
    of.iter().any(|w| s.contains(w))
}
/// Words of letters and digits.
fn words(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty())
}
fn resets(low: &str) -> bool {
    any(low, &["reset", "zurückgesetzt", "zurücksetz", "zurückges"]) || low.contains("setzt") && low.contains("zurück")
}
fn what(low: &str) -> Option<Of> {
    if let Some(m) = MODELS.iter().find(|m| words(low).any(|w| w == m.to_lowercase())) {
        return Some(Of::Model(m));
    }
    if any(low, &["all models", "alle modelle", "allen modellen"]) {
        return Some(Of::Everything);
    }
    if any(low, &["session", "sitzung", "5-hour", "5 hour", "five-hour", "5-stunden", "5 stunden", "5 std", "5h"]) {
        return Some(Of::Session);
    }
    any(low, &["weekly", "week", "wöchentlich", "woche"]).then_some(Of::Week)
}
/// Per cent used.
fn percent(low: &str) -> Option<f32> {
    if any(low, &["not used", "n't used", "nicht verwendet", "nicht genutzt", "nicht benutzt"]) {
        return Some(0.0);
    }
    let end = low.find('%')?;
    let before = low[..end].trim_end();
    let from = before.rfind(|c: char| !c.is_ascii_digit() && c != '.' && c != ',').map_or(0, |i| i + before[i..].chars().next().map_or(1, char::len_utf8));
    let n: f32 = before[from..].replace(',', ".").parse().ok()?;
    let left = any(low, &["left", "remaining", "übrig", "verbleib"]);
    (0.0..=100.0).contains(&n).then_some(if left { 100.0 - n } else { n })
}

const DAYS: [[&str; 2]; 7] = [["mo", "mon"], ["di", "tue"], ["mi", "wed"], ["do", "thu"], ["fr", "fri"], ["sa", "sat"], ["so", "sun"]];
const FULL_DAYS: [[&str; 2]; 7] =
    [["montag", "monday"], ["dienstag", "tuesday"], ["mittwoch", "wednesday"], ["donnerstag", "thursday"], ["freitag", "friday"], ["samstag", "saturday"], ["sonntag", "sunday"]];
const MONTHS: [&[&str]; 12] = [&["jan"], &["feb"], &["mär", "mar", "mrz"], &["apr"], &["mai", "may"], &["jun"], &["jul"], &["aug"], &["sep"], &["okt", "oct"], &["nov"], &["dez", "dec"]];

/// In how many seconds a reset is, from words like "Resets in 3 hr 20 min", "Resets Wed 1:00 PM" or
/// "Zurücksetzung am 30. Dez. um 13:00". `local` is the time on the user's clock.
pub fn until(text: &str, local: i64) -> Option<i64> {
    let low = text.to_lowercase();
    let w: Vec<&str> = words(&low).collect();
    let number = |i: usize| w.get(i).and_then(|x| x.parse::<i64>().ok());
    // "3h 20m" is written together, "3 Std. 20 Min." is not.
    let unit = |s: &str| match s {
        "d" | "day" | "days" | "tag" | "tage" | "tagen" => Some(DAY),
        "h" | "hr" | "hrs" | "hour" | "hours" | "std" | "stunde" | "stunden" => Some(3600),
        "m" | "min" | "mins" | "minute" | "minutes" | "minuten" => Some(60),
        _ => None,
    };
    if w.contains(&"in") {
        let mut sum = None;
        for i in 0..w.len() {
            let digits = w[i].len() - w[i].trim_start_matches(|c: char| c.is_ascii_digit()).len();
            let (n, rest) = w[i].split_at(digits);
            let Ok(n) = n.parse::<i64>() else { continue };
            let each = if rest.is_empty() { w.get(i + 1).and_then(|u| unit(u)) } else { unit(rest) };
            if let Some(each) = each.filter(|_| n < 1000) {
                sum = Some(sum.unwrap_or(0) + n * each);
            }
        }
        if sum.is_some() {
            return sum;
        }
    }
    let today = Date::from_days(local.div_euclid(DAY));
    // The time of day: 13:00, 1:00 PM, 1 PM, 13 Uhr.
    let mut clock = None;
    for i in 0..w.len() {
        let (n, glued) = match w[i].strip_suffix("am").map(|n| (n, "am")).or_else(|| w[i].strip_suffix("pm").map(|n| (n, "pm"))) {
            Some((n, half)) if !n.is_empty() => (n.parse::<i64>().ok(), Some(half)),
            _ => (number(i), None),
        };
        let Some(h) = n.filter(|h| *h < 24) else { continue };
        let next = w.get(i + 1).copied().unwrap_or_default();
        let pair = low.contains(&format!("{}:{next}", w[i]));
        let (m, tail) = if pair {
            let m = next.trim_end_matches(|c: char| c.is_alphabetic());
            let tail = &next[m.len()..];
            (m.parse::<i64>().ok().filter(|m| *m < 60), if tail.is_empty() { w.get(i + 2).copied().unwrap_or_default() } else { tail })
        } else {
            (Some(0), glued.unwrap_or(next))
        };
        let h = match tail {
            "am" => h % 12,
            "pm" => h % 12 + 12,
            "uhr" => h,
            _ if pair => h,
            _ => continue,
        };
        // A pair also matches its own first half in "11:00".
        if let Some(m) = m {
            clock = Some(h * 3600 + m * 60);
            break;
        }
    }
    let month = w.iter().enumerate().find_map(|(i, x)| {
        let m = MONTHS.iter().position(|names| names.iter().any(|n| x.starts_with(n)) && x.chars().all(char::is_alphabetic))?;
        // "Dec 30" and "30. Dez."
        let d = i.checked_sub(1).and_then(number).filter(|d| (1..=31).contains(d)).or_else(|| number(i + 1).filter(|d| (1..=31).contains(d)))?;
        Some((m as u8 + 1, d as u8))
    });
    // "30.12."
    let month = month.or_else(|| {
        (0..w.len()).find_map(|i| {
            let (d, m) = (number(i)?, number(i + 1)?);
            (low.contains(&format!("{}.{}", w[i], w[i + 1])) && (1..=31).contains(&d) && (1..=12).contains(&m)).then_some((m as u8, d as u8))
        })
    });
    let weekday = w.iter().find_map(|x| (0..7).find(|&d| DAYS[d].contains(x) || FULL_DAYS[d].contains(x)));
    let day = if let Some((m, d)) = month {
        let this = Date::new(today.y, m, d);
        if this.days() < today.days() - 1 {
            Date::new(today.y + 1, m, d)
        } else {
            this
        }
    } else if let Some(d) = weekday {
        today.add((d as i64 - today.weekday() as i64).rem_euclid(7))
    } else if any(&low, &["tomorrow", "morgen"]) {
        today.add(1)
    } else {
        clock?;
        today
    };
    let mut at = day.days() * DAY + clock.unwrap_or(0);
    if at <= local && month.is_none() {
        at += if weekday.is_some() { 7 * DAY } else { DAY };
    }
    (at > local).then_some(at - local)
}

#[derive(Clone, Debug)]
struct Row {
    of: Of,
    used: Option<f32>,
    until: Option<i64>,
    bar: bool,
}

/// The limits in one group of nodes, if it is a panel of them.
fn rows(group: &[Node], local: i64) -> Vec<Row> {
    let mut out: Vec<Row> = vec![];
    let mut now: Option<Row> = None;
    // The reset a heading gives for everything below it.
    let mut common = None;
    let (mut weekly, mut proof) = (false, false);
    let long = |n: &Node| n.text.chars().count() > LONG;
    let explained = group.iter().any(long);
    for n in group.iter().filter(|n| !long(n)) {
        let low = n.text.to_lowercase();
        let reset = resets(&low);
        let mut of = what(&low);
        // "Resets weekly" is not the name of a limit, and "resets in 5h" none of a session.
        if reset && percent(&low).is_none() && !matches!(of, Some(Of::Model(_) | Of::Everything)) {
            of = None;
        }
        if let Some(of) = of {
            weekly |= of == Of::Week || any(&low, &["week", "woche", "wöchentlich"]);
            // The same name twice in a row is a label and the bar it belongs to.
            if now.as_ref().is_none_or(|r| r.of != of) {
                match now.take() {
                    Some(r) if r.used.is_some() => out.push(r),
                    Some(r) => common = r.until.or(common),
                    None => {}
                }
                now = Some(Row { of, used: None, until: None, bar: false });
            }
        }
        let used = n.bar.map(|b| b * 100.0).or_else(|| percent(&low));
        if reset {
            let t = until(&n.text, local);
            proof |= t.is_some();
            match &mut now {
                Some(r) => r.until = r.until.or(t),
                None => common = t.or(common),
            }
        }
        if let (Some(r), Some(u)) = (&mut now, used) {
            proof |= n.bar.is_some();
            r.used = r.used.or(Some(u));
            r.bar |= n.bar.is_some();
        }
    }
    out.extend(now.filter(|r| r.used.is_some()));
    // A model is only limited by the week where the panel says so.
    if !proof || !weekly && !out.iter().any(|r| r.of == Of::Everything) {
        return vec![];
    }
    for r in &mut out {
        r.until = r.until.or(common);
    }
    // Next to long texts, which may be a conversation, each limit has to prove itself.
    if explained {
        out.retain(|r| r.bar || r.until.is_some());
    }
    let mut once: Vec<Row> = vec![];
    for r in out {
        if !once.iter().any(|o| o.of == r.of) {
            once.push(r);
        }
    }
    // "Weekly" is everything, unless something else already is.
    if once.iter().any(|r| r.of == Of::Everything) {
        once.retain(|r| r.of != Of::Week);
    }
    once
}

/// `now` in Unix seconds, `local` the same moment on the user's clock.
pub fn plan(nodes: &[Node], now: i64, local: i64) -> Option<Plan> {
    let mut best: Vec<Row> = vec![];
    let mut size = usize::MAX;
    for i in 0..nodes.len() {
        // Everything inside of this one.
        let inside = nodes[i + 1..].iter().take(GROUP + 1).take_while(|n| n.depth > nodes[i].depth).count();
        if inside == 0 || inside > GROUP {
            continue;
        }
        let group = &nodes[i..=i + inside];
        if !group.iter().any(|n| n.bar.is_some() || n.text.contains('%')) || group.iter().filter(|n| n.text.chars().count() > LONG).count() > EXPLAINED {
            continue;
        }
        let r = rows(group, local);
        let worth = |r: &[Row]| (r.iter().any(|r| matches!(r.of, Of::Everything | Of::Week)), r.len());
        if worth(&r) > worth(&best) || worth(&r) == worth(&best) && inside < size {
            (best, size) = (r, inside);
        }
    }
    // The week is what this is about; without it something else was found.
    if !best.iter().any(|r| matches!(r.of, Of::Everything | Of::Week)) {
        return None;
    }
    let window = |r: Row| Window {
        label: if let Of::Model(m) = r.of { m.into() } else { String::new() },
        used: r.used.unwrap_or(0.0).clamp(0.0, 100.0),
        // To the minute, or every reading would be another one.
        resets_at: r.until.map_or(0, |t| (now + t + 30) / 60 * 60),
        length: if r.of == Of::Session { 5 * 3600 } else { 7 * DAY },
    };
    Some(Plan { id: "claude".into(), name: "Claude".into(), maker: "Claude".into(), windows: best.into_iter().map(window).collect(), seen: now, spare: 0 })
}

/// Whether it tells about a single model too, not only about everything.
pub fn whole(p: &Plan) -> bool {
    p.windows.iter().any(|w| !w.label.is_empty())
}
/// A short glance may show less than the whole panel. What it leaves out stays as it was.
pub fn fill(mut new: Plan, old: Option<&Plan>, now: i64) -> Plan {
    for o in old.iter().flat_map(|p| &p.windows) {
        match new.windows.iter_mut().find(|w| w.label == o.label && w.length == o.length) {
            Some(w) if w.resets_at == 0 && o.resets_at > now => w.resets_at = o.resets_at,
            Some(_) => {}
            None => new.windows.push(o.clone()),
        }
    }
    new
}

/// Whether this is likely what folds out the limits. Nothing that sells more of them.
pub fn opener(n: &Node) -> bool {
    let low = n.text.to_lowercase();
    n.folds && low.chars().count() <= 60 && any(&low, &["usage", "nutzung", "limit", "verbrauch"]) && !any(&low, &["buy", "kauf", "upgrade", "credit", "guthaben", "context", "kontext"])
}

/// What to look at when nothing was found: only the parts about limits, never whole conversations.
pub fn details(nodes: &[Node]) -> String {
    let about = |n: &&Node| {
        let low = n.text.to_lowercase();
        n.bar.is_some() || n.text.chars().count() <= 60 && (low.contains('%') || opener(n) || resets(&low) || what(&low).is_some() || any(&low, &["usage", "nutzung", "limit"]))
    };
    let mut out = format!("{} nodes\n", nodes.len());
    // What stands right next to a number may be the name of its limit.
    let near = |i: usize| nodes[i.saturating_sub(3)..(i + 4).min(nodes.len())].iter().any(|n| n.bar.is_some() || n.text.chars().count() <= 60 && n.text.contains('%'));
    let part = |(i, n): &(usize, &Node)| about(n) || !n.text.is_empty() && n.text.chars().count() <= 40 && near(*i);
    for (_, n) in nodes.iter().enumerate().filter(part).take(120) {
        let text: String = n.text.chars().take(60).collect();
        out += &format!("{} {:?}{}{}\n", n.depth, text, n.bar.map_or(String::new(), |b| format!(" bar {b:.2}")), if n.folds { " folds" } else { "" });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Saturday, 26 December 2026, 5:00 on the user's clock, which is an hour ahead.
    const LOCAL: i64 = 1_798_261_200;
    const NOW: i64 = LOCAL - 3600;
    /// Indented by one space for each level; `=0.16` is a bar, `+` folds out.
    fn tree(s: &str) -> Vec<Node> {
        let one = |l: &str| {
            let text = l.trim_start();
            let (folds, text) = text.strip_prefix('+').map_or((false, text), |t| (true, t));
            let (text, bar) = text.rsplit_once('=').map_or((text, None), |(t, b)| (t, b.parse().ok()));
            Node { depth: (l.len() - l.trim_start().len()) as u16, text: text.trim_matches('.').into(), bar, folds }
        };
        s.lines().filter(|l| !l.trim().is_empty()).map(one).collect()
    }
    fn found(s: &str) -> Vec<(String, f32, i64, i64)> {
        plan(&tree(s), NOW, LOCAL).map_or(vec![], |p| p.windows.into_iter().map(|w| (w.label, w.used, if w.resets_at == 0 { 0 } else { w.resets_at - NOW }, w.length / 3600)).collect())
    }
    const H: i64 = 3600;
    #[test]
    fn knows_when() {
        assert_eq!(Date::from_days(LOCAL / DAY), Date::new(2026, 12, 26));
        assert_eq!((LOCAL % DAY, Date::new(2026, 12, 26).weekday()), (5 * H, 5));
        let wednesday = 4 * DAY + 8 * H;
        for (s, t) in [
            ("Resets in 3 hr 20 min", 3 * H + 1200),
            ("Resets in 4d 8h", 4 * DAY + 8 * H),
            ("Zurücksetzung in 4 Tagen", 4 * DAY),
            ("Setzt sich in 3 Std. 20 Min. zurück", 3 * H + 1200),
            ("Resets Wed 1:00 PM", wednesday),
            ("Resets Wed 1 PM", wednesday),
            ("Resets Wed, 1:00pm", wednesday),
            ("Zurücksetzung Mi., 13:00", wednesday),
            ("Wird am Mittwoch um 13 Uhr zurückgesetzt", wednesday),
            ("Zurücksetzung am 30. Dez. um 13:00", wednesday),
            ("Resets Dec 30 at 1:00 PM", wednesday),
            ("Zurücksetzung 30.12. 13:00", wednesday),
            ("Resets 6:15 AM", H + 900),
            ("Resets 3:00 AM", 22 * H),
            ("Resets Sat 4:00 AM", 7 * DAY - H),
            ("Resets Jan 2", 6 * DAY + 19 * H),
            ("Resets tomorrow at 12:00 AM", 19 * H),
        ] {
            assert_eq!(until(s, LOCAL), Some(t), "{s}");
        }
        for s in ["Resets soon", "", "Resets weekly", "Reset 99:99", "ß%ü"] {
            assert_eq!(until(s, LOCAL), None, "{s}");
        }
    }
    #[test]
    fn reads_a_panel_in_english() {
        let s = "
window
 chat
  Weekly 90% of all models is a lot, she said
 menu
  Plan usage
  5-hour limit
  12%
  Resets in 2 hr
  Weekly · all models
  16%
  Resets Wed 1:00 PM
  Weekly · Fable
  6%
  Resets Wed 1:00 PM";
        let wed = 4 * DAY + 8 * H;
        assert_eq!(found(s), [("".into(), 12.0, 2 * H, 5), ("".into(), 16.0, wed, 168), ("Fable".into(), 6.0, wed, 168)]);
    }
    #[test]
    fn reads_a_panel_in_german_with_bars() {
        let s = "
window
 menu
  Wöchentliche Limits
  Zurücksetzung Mi., 13:00
  row
   Alle Modelle
   Alle Modelle=0.16
   16 % verwendet
  row
   Fable
   Fable=0.06
   6 % verwendet";
        let wed = 4 * DAY + 8 * H;
        assert_eq!(found(s), [("".into(), 16.0, wed, 168), ("Fable".into(), 6.0, wed, 168)]);
    }
    #[test]
    fn reads_rows_in_one_piece_and_what_is_left() {
        let s = "
 menu
  Weekly, all models: 84% left, resets in 4 days
  Weekly, Fable: 94% left, resets in 4 days";
        assert_eq!(found(s), [("".into(), 16.0, 4 * DAY, 168), ("Fable".into(), 6.0, 4 * DAY, 168)]);
    }
    #[test]
    fn an_explanation_does_not_hide_the_rest() {
        let long = "These limits apply to everything you do with Claude, in the app, on the web and in Claude Code, and start over each week.";
        let s = format!(
            "
window
 menu
  row
   Weekly, all models
   16%
   Resets Wed 1:00 PM
  {long}
  row
   Fable
   0% used
   Resets Wed 1:00 PM
  row
   Opus
   3%"
        );
        let wed = 4 * DAY + 8 * H;
        assert_eq!(found(&s), [("".into(), 16.0, wed, 168), ("Fable".into(), 0.0, wed, 168), ("Opus".into(), 3.0, 0, 168)][..2]);
    }
    #[test]
    fn a_glance_keeps_what_it_does_not_show() {
        let w = |label: &str, used, resets_at| Window { label: label.into(), used, resets_at, length: 7 * DAY };
        let p = |windows| Plan { windows, ..Default::default() };
        let old = p(vec![w("", 10.0, 900), w("Fable", 6.0, 900)]);
        let new = fill(p(vec![w("", 16.0, 0)]), Some(&old), 100);
        assert_eq!(new.windows, [w("", 16.0, 900), w("Fable", 6.0, 900)]);
        assert!(whole(&new) && !whole(&p(vec![w("", 1.0, 0)])));
    }
    #[test]
    fn is_not_taken_in_by_conversations() {
        for s in [
            "\n window\n  chat\n   Es kamen nur Wochenlimits\n   16 % insgesamt, 6 % für Fable",
            "\n window\n  chat\n   Fable\n   6%\n   resets in 4 days",
            "\n window\n  Memory 40%\n  Resets in 5 days",
            "",
        ] {
            assert_eq!(found(s), [], "{s}");
        }
    }
    #[test]
    fn opens_only_what_shows_limits() {
        let n = |text: &str, folds| Node { text: text.into(), folds, ..Default::default() };
        assert!(opener(&n("Usage: 16%", true)) && opener(&n("Nutzung anzeigen", true)));
        assert!(!opener(&n("Usage: 16%", false)) && !opener(&n("Buy more usage", true)) && !opener(&n("Context usage", true)));
        let d = details(&[n("My secret plan", false), n("", false), n("", false), n("Fable", false), n("Usage: 16%", true), n(&"100% ".repeat(40), false)]);
        assert_eq!(d, "6 nodes\n0 \"Fable\"\n0 \"Usage: 16%\" folds\n");
    }
}
