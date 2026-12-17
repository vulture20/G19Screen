// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Kleiner iCalendar-Leser (RFC 5545): Termine (VEVENT) mit Zeitzonen,
//! ganztägigen Terminen, Wiederholungen (RRULE, EXDATE, RDATE) und
//! geänderten oder abgesagten Einzelterminen (RECURRENCE-ID).

use std::collections::{HashMap, HashSet};
use std::str::FromStr;

use chrono::{DateTime, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use rrule::{RRule, Tz, Unvalidated};

/// Ein Termin, wie er im Kalender steht (Wiederholungen noch nicht aufgelöst).
#[derive(Debug, Clone)]
pub struct Event {
    pub uid: String,
    pub summary: String,
    pub location: String,
    pub start: DateTime<Tz>,
    pub duration: Duration,
    pub all_day: bool,
    pub rrule: Option<String>,
    pub exdates: Vec<DateTime<Tz>>,
    pub rdates: Vec<DateTime<Tz>>,
    /// Bei geänderten Einzelterminen: der ursprüngliche Zeitpunkt.
    pub recurrence_id: Option<DateTime<Utc>>,
    pub cancelled: bool,
}

/// Ein einzelnes Vorkommen eines Termins.
#[derive(Debug, Clone, PartialEq)]
pub struct Occurrence {
    pub start: DateTime<Local>,
    pub end: DateTime<Local>,
    pub all_day: bool,
    pub summary: String,
    pub location: String,
    /// Nummer des Kalenders (Reihenfolge der Adressen).
    pub calendar: usize,
}

/// Zeilen entfalten: Folgezeilen beginnen mit Leerzeichen oder Tab.
fn unfold(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(rest) = line.strip_prefix([' ', '\t']) {
            if let Some(last) = out.last_mut() {
                last.push_str(rest);
                continue;
            }
        }
        if !line.is_empty() {
            out.push(line.to_string());
        }
    }
    out
}

/// Eine Inhaltszeile: Name, Parameter, Wert.
struct Line {
    name: String,
    params: HashMap<String, String>,
    value: String,
}

fn parse_line(line: &str) -> Option<Line> {
    // Der Wert beginnt beim ersten Doppelpunkt außerhalb von Anführungszeichen.
    let mut quoted = false;
    let mut split = None;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ':' if !quoted => {
                split = Some(i);
                break;
            }
            _ => {}
        }
    }
    let split = split?;
    let (head, value) = (&line[..split], &line[split + 1..]);
    let mut parts = head.split(';');
    let name = parts.next()?.trim().to_ascii_uppercase();
    let params = parts
        .filter_map(|p| {
            let (k, v) = p.split_once('=')?;
            Some((k.to_ascii_uppercase(), v.trim_matches('"').to_string()))
        })
        .collect();
    Some(Line {
        name,
        params,
        value: value.to_string(),
    })
}

/// Text-Escapes auflösen.
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n' | 'N') => out.push(' '),
                Some(other) => out.push(other),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Windows-Zeitzonennamen (Outlook, Exchange) auf IANA-Namen.
const WINDOWS_ZONES: &[(&str, &str)] = &[
    ("W. Europe Standard Time", "Europe/Berlin"),
    ("Central Europe Standard Time", "Europe/Budapest"),
    ("Central European Standard Time", "Europe/Warsaw"),
    ("Romance Standard Time", "Europe/Paris"),
    ("GMT Standard Time", "Europe/London"),
    ("Greenwich Standard Time", "Atlantic/Reykjavik"),
    ("E. Europe Standard Time", "Europe/Chisinau"),
    ("FLE Standard Time", "Europe/Kiev"),
    ("GTB Standard Time", "Europe/Bucharest"),
    ("Russian Standard Time", "Europe/Moscow"),
    ("Turkey Standard Time", "Europe/Istanbul"),
    ("UTC", "UTC"),
    ("Coordinated Universal Time", "UTC"),
    ("Eastern Standard Time", "America/New_York"),
    ("Central Standard Time", "America/Chicago"),
    ("Mountain Standard Time", "America/Denver"),
    ("Pacific Standard Time", "America/Los_Angeles"),
    ("China Standard Time", "Asia/Shanghai"),
    ("Tokyo Standard Time", "Asia/Tokyo"),
    ("India Standard Time", "Asia/Kolkata"),
    ("AUS Eastern Standard Time", "Australia/Sydney"),
];

/// Zeitzone aus einem TZID-Parameter; unbekannte gelten als Ortszeit.
pub fn zone(tzid: &str) -> Tz {
    let tzid = tzid.trim().trim_matches('"');
    if let Some((_, iana)) = WINDOWS_ZONES
        .iter()
        .find(|(w, _)| w.eq_ignore_ascii_case(tzid))
    {
        if let Ok(tz) = chrono_tz::Tz::from_str(iana) {
            return tz.into();
        }
    }
    // Auch Präfixe wie „/mozilla.org/20050126_1/Europe/Berlin“.
    let parts: Vec<&str> = tzid.split('/').collect();
    for i in 0..parts.len() {
        if let Ok(tz) = chrono_tz::Tz::from_str(&parts[i..].join("/")) {
            return tz.into();
        }
    }
    Tz::LOCAL
}

/// Ortszeit in einer Zone, bei Lücken (Zeitumstellung) die spätere Zeit.
fn localize(tz: Tz, naive: NaiveDateTime) -> Option<DateTime<Tz>> {
    let r = tz.from_local_datetime(&naive);
    r.earliest().or_else(|| {
        tz.from_local_datetime(&(naive + Duration::hours(1)))
            .earliest()
    })
}

/// Datum oder Datum mit Uhrzeit; `true` = ganztägig.
fn parse_value(value: &str, params: &HashMap<String, String>) -> Option<(DateTime<Tz>, bool)> {
    let value = value.trim();
    let is_date = params
        .get("VALUE")
        .is_some_and(|v| v.eq_ignore_ascii_case("DATE"))
        || (value.len() == 8 && !value.contains('T'));
    if is_date {
        let d = NaiveDate::parse_from_str(value.get(..8)?, "%Y%m%d").ok()?;
        return Some((localize(Tz::LOCAL, d.and_time(NaiveTime::MIN))?, true));
    }
    if let Some(v) = value.strip_suffix('Z') {
        let n = NaiveDateTime::parse_from_str(v, "%Y%m%dT%H%M%S").ok()?;
        return Some((Tz::UTC.from_utc_datetime(&n), false));
    }
    let n = NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M%S").ok()?;
    let tz = params.get("TZID").map(|t| zone(t)).unwrap_or(Tz::LOCAL);
    Some((localize(tz, n)?, false))
}

/// Mehrere Werte (EXDATE, RDATE), Komma-getrennt.
fn parse_list(value: &str, params: &HashMap<String, String>) -> Vec<DateTime<Tz>> {
    value
        .split(',')
        .filter_map(|v| parse_value(v, params).map(|(d, _)| d))
        .collect()
}

/// Dauer nach RFC 5545, z. B. „PT1H30M“, „P1D“, „P2W“, „-PT15M“.
fn parse_duration(s: &str) -> Option<Duration> {
    let s = s.trim();
    let (neg, s) = match s.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    let s = s.strip_prefix('P')?;
    let mut total = Duration::zero();
    let mut num = String::new();
    let mut time = false;
    for c in s.chars() {
        match c {
            'T' => time = true,
            '0'..='9' => num.push(c),
            _ => {
                let n: i64 = num.parse().ok()?;
                num.clear();
                total += match (c, time) {
                    ('W', _) => Duration::weeks(n),
                    ('D', _) => Duration::days(n),
                    ('H', true) => Duration::hours(n),
                    ('M', true) => Duration::minutes(n),
                    ('S', true) => Duration::seconds(n),
                    _ => return None,
                };
            }
        }
    }
    Some(if neg { -total } else { total })
}

/// Alle Termine aus einem Kalender.
pub fn parse(text: &str) -> Vec<Event> {
    let mut events = Vec::new();
    let mut current: Option<HashMap<String, Vec<Line>>> = None;
    // Verschachtelte Komponenten (VALARM) im Termin überspringen.
    let mut nested = 0usize;
    for raw in unfold(text) {
        let Some(line) = parse_line(&raw) else {
            continue;
        };
        match (
            line.name.as_str(),
            line.value.trim().to_ascii_uppercase().as_str(),
        ) {
            ("BEGIN", "VEVENT") => {
                current = Some(HashMap::new());
                nested = 0;
            }
            ("BEGIN", _) if current.is_some() => nested += 1,
            ("END", "VEVENT") => {
                if let Some(props) = current.take() {
                    if let Some(e) = build(props) {
                        events.push(e);
                    }
                }
            }
            ("END", _) if current.is_some() => nested = nested.saturating_sub(1),
            _ => {
                if nested == 0 {
                    if let Some(props) = current.as_mut() {
                        props.entry(line.name.clone()).or_default().push(line);
                    }
                }
            }
        }
    }
    events
}

fn build(props: HashMap<String, Vec<Line>>) -> Option<Event> {
    let first = |name: &str| props.get(name).and_then(|v| v.first());
    let text = |name: &str| first(name).map(|l| unescape(&l.value)).unwrap_or_default();
    let start_line = first("DTSTART")?;
    let (start, all_day) = parse_value(&start_line.value, &start_line.params)?;
    let duration = if let Some(end) = first("DTEND") {
        parse_value(&end.value, &end.params)
            .map(|(e, _)| e.signed_duration_since(start))
            .unwrap_or_else(Duration::zero)
    } else if let Some(d) = first("DURATION") {
        parse_duration(&d.value).unwrap_or_else(Duration::zero)
    } else if all_day {
        Duration::days(1)
    } else {
        Duration::zero()
    };
    let list = |name: &str| {
        props
            .get(name)
            .map(|v| {
                v.iter()
                    .flat_map(|l| parse_list(&l.value, &l.params))
                    .collect()
            })
            .unwrap_or_default()
    };
    Some(Event {
        uid: text("UID"),
        summary: text("SUMMARY"),
        location: text("LOCATION"),
        start,
        duration: duration.max(Duration::zero()),
        all_day,
        rrule: first("RRULE").map(|l| l.value.trim().to_string()),
        exdates: list("EXDATE"),
        rdates: list("RDATE"),
        recurrence_id: first("RECURRENCE-ID")
            .and_then(|l| parse_value(&l.value, &l.params))
            .map(|(d, _)| d.with_timezone(&Utc)),
        cancelled: text("STATUS").eq_ignore_ascii_case("CANCELLED"),
    })
}

/// UNTIL in UTC umrechnen, wie es die Bibliothek verlangt (Kalender
/// schreiben es oft als Ortszeit oder als Datum).
fn rule_with_utc_until(rule: &str, start: &DateTime<Tz>) -> Option<RRule<Unvalidated>> {
    let mut until = None;
    let parts: Vec<&str> = rule
        .split(';')
        .filter(|p| {
            if let Some(v) = p
                .split_once('=')
                .filter(|(k, _)| k.eq_ignore_ascii_case("UNTIL"))
                .map(|(_, v)| v)
            {
                until = Some(v.to_string());
                false
            } else {
                true
            }
        })
        .collect();
    let mut r = RRule::from_str(&parts.join(";")).ok()?;
    if let Some(u) = until {
        let u = u.trim();
        let utc = if let Some(v) = u.strip_suffix('Z') {
            NaiveDateTime::parse_from_str(v, "%Y%m%dT%H%M%S")
                .ok()
                .map(|n| Utc.from_utc_datetime(&n))
        } else if u.len() == 8 {
            // Datum: bis zum Ende dieses Tages in der Zone des Beginns
            NaiveDate::parse_from_str(u, "%Y%m%d")
                .ok()
                .and_then(|d| localize(start.timezone(), d.and_hms_opt(23, 59, 59)?))
                .map(|d| d.with_timezone(&Utc))
        } else {
            NaiveDateTime::parse_from_str(u, "%Y%m%dT%H%M%S")
                .ok()
                .and_then(|n| localize(start.timezone(), n))
                .map(|d| d.with_timezone(&Utc))
        };
        let utc = utc?;
        if utc < start.with_timezone(&Utc) {
            return None;
        }
        r = r.until(utc.with_timezone(&Tz::UTC));
    }
    Some(r)
}

/// Höchstzahl an Vorkommen je Termin im Zeitraum.
const MAX_PER_EVENT: u16 = 200;

/// Alle Vorkommen, die sich mit `[from, to)` überschneiden, sortiert.
pub fn occurrences(
    calendars: &[Vec<Event>],
    from: DateTime<Local>,
    to: DateTime<Local>,
) -> Vec<Occurrence> {
    let mut out = Vec::new();
    for (cal, events) in calendars.iter().enumerate() {
        // Geänderte oder abgesagte Einzeltermine ersetzen das Vorkommen der Serie.
        let overridden: HashSet<(&str, DateTime<Utc>)> = events
            .iter()
            .filter_map(|e| e.recurrence_id.map(|r| (e.uid.as_str(), r)))
            .collect();
        for e in events {
            if e.cancelled {
                continue;
            }
            let push = |out: &mut Vec<Occurrence>, s: DateTime<Tz>| {
                let start = s.with_timezone(&Local);
                // Ganztägige Termine enden um Mitternacht, auch bei Zeitumstellung.
                let end = if e.all_day {
                    let days = (e.duration.num_hours() as f64 / 24.0).round().max(1.0) as u64;
                    start
                        .date_naive()
                        .checked_add_days(chrono::Days::new(days))
                        .and_then(|d| {
                            Local
                                .from_local_datetime(&d.and_time(NaiveTime::MIN))
                                .earliest()
                        })
                        .unwrap_or(start + e.duration)
                } else {
                    start + e.duration
                };
                // Termine ohne Dauer zählen bis zu ihrem Beginn.
                let visible_end = if end > start {
                    end
                } else {
                    start + Duration::seconds(1)
                };
                if visible_end > from && start < to {
                    out.push(Occurrence {
                        start,
                        end,
                        all_day: e.all_day,
                        summary: e.summary.clone(),
                        location: e.location.clone(),
                        calendar: cal,
                    });
                }
            };
            match &e.rrule {
                None => push(&mut out, e.start),
                Some(rule) if e.recurrence_id.is_none() => {
                    let Some(r) = rule_with_utc_until(rule, &e.start) else {
                        continue;
                    };
                    let Ok(mut set) = r.build(e.start) else {
                        continue;
                    };
                    set = set.set_exdates(e.exdates.clone());
                    for d in &e.rdates {
                        set = set.rdate(*d);
                    }
                    let tz = e.start.timezone();
                    let after = (from - e.duration - Duration::seconds(1)).with_timezone(&tz);
                    let before = to.with_timezone(&tz);
                    for s in set.after(after).before(before).all(MAX_PER_EVENT).dates {
                        if overridden.contains(&(e.uid.as_str(), s.with_timezone(&Utc))) {
                            continue;
                        }
                        push(&mut out, s);
                    }
                }
                // Einzeltermin einer Serie mit eigener Regel: wie einmalig behandeln.
                Some(_) => push(&mut out, e.start),
            }
        }
    }
    out.sort_by(|a, b| (a.start, !a.all_day, &a.summary).cmp(&(b.start, !b.all_day, &b.summary)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(y: i32, m: u32, d: u32, h: u32, min: u32) -> DateTime<Local> {
        Local
            .with_ymd_and_hms(y, m, d, h, min, 0)
            .earliest()
            .unwrap()
    }

    const CAL: &str = "BEGIN:VCALENDAR\r\n\
VERSION:2.0\r\n\
BEGIN:VEVENT\r\n\
UID:einmal\r\n\
SUMMARY:Zahnarzt\\, Kontrolle\r\n\
LOCATION:Praxis\r\n\
DTSTART:20261218T090000Z\r\n\
DTEND:20261218T093000Z\r\n\
BEGIN:VALARM\r\n\
TRIGGER:-PT15M\r\n\
SUMMARY:Erinnerung\r\n\
END:VALARM\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:serie\r\n\
SUMMARY:Team-Besprechung mit einem sehr lan\r\n gen Titel\r\n\
DTSTART;TZID=Europe/Berlin:20261201T100000\r\n\
DURATION:PT1H\r\n\
RRULE:FREQ=WEEKLY;BYDAY=TU,TH;UNTIL=20270131T235959Z\r\n\
EXDATE;TZID=Europe/Berlin:20261222T100000\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:serie\r\n\
RECURRENCE-ID;TZID=Europe/Berlin:20261224T100000\r\n\
SUMMARY:Team-Besprechung (verschoben)\r\n\
DTSTART;TZID=Europe/Berlin:20261223T150000\r\n\
DTEND;TZID=Europe/Berlin:20261223T160000\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:feiertag\r\n\
SUMMARY:Heiligabend\r\n\
DTSTART;VALUE=DATE:20261224\r\n\
DTEND;VALUE=DATE:20261225\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:abgesagt\r\n\
SUMMARY:Fällt aus\r\n\
STATUS:CANCELLED\r\n\
DTSTART:20261219T120000Z\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:outlook\r\n\
SUMMARY:Outlook-Serie\r\n\
DTSTART;TZID=\"W. Europe Standard Time\":20261215T080000\r\n\
DTEND;TZID=\"W. Europe Standard Time\":20261215T083000\r\n\
RRULE:FREQ=DAILY;COUNT=3\r\n\
END:VEVENT\r\n\
END:VCALENDAR\r\n";

    #[test]
    fn parses_events() {
        let ev = parse(CAL);
        assert_eq!(ev.len(), 6);
        assert_eq!(ev[0].summary, "Zahnarzt, Kontrolle");
        assert_eq!(ev[0].duration, Duration::minutes(30));
        assert_eq!(
            ev[1].summary,
            "Team-Besprechung mit einem sehr langen Titel"
        );
        assert_eq!(ev[1].duration, Duration::hours(1));
        assert_eq!(ev[1].start.timezone().name(), "Europe/Berlin");
        assert!(ev[2].recurrence_id.is_some());
        assert!(ev[3].all_day);
        assert!(ev[4].cancelled);
        assert_eq!(ev[5].start.timezone().name(), "Europe/Berlin");
    }

    #[test]
    fn expands_recurrences() {
        let cal = vec![parse(CAL)];
        let from = local(2026, 12, 14, 0, 0);
        let to = local(2026, 12, 26, 0, 0);
        let occ = occurrences(&cal, from, to);
        let names: Vec<String> = occ
            .iter()
            .map(|o| {
                format!(
                    "{} {}",
                    o.start
                        .with_timezone(&chrono_tz::Europe::Berlin)
                        .format("%d.%m. %H:%M"),
                    o.summary
                )
            })
            .collect();
        let berlin = |s: &str| names.iter().any(|n| n.contains(s));
        // Outlook-Serie an drei Tagen
        assert!(berlin("15.12. 08:00 Outlook-Serie"));
        assert!(berlin("17.12. 08:00 Outlook-Serie"));
        assert!(!berlin("18.12. 08:00 Outlook-Serie"));
        // Wöchentlich Di und Do, 22.12. ausgenommen, 24.12. verschoben auf 23.12.
        assert!(berlin("15.12. 10:00 Team-Besprechung mit"));
        assert!(berlin("17.12. 10:00 Team-Besprechung mit"));
        assert!(!berlin("22.12. 10:00"));
        assert!(!berlin("24.12. 10:00"));
        assert!(berlin("23.12. 15:00 Team-Besprechung (verschoben)"));
        assert!(berlin("Zahnarzt"));
        assert!(!berlin("Fällt aus"));
        let xmas = occ.iter().find(|o| o.summary == "Heiligabend").unwrap();
        assert!(xmas.all_day);
        assert_eq!(xmas.end - xmas.start, Duration::days(1));
        // sortiert
        assert!(occ.windows(2).all(|w| w[0].start <= w[1].start));
    }

    #[test]
    fn running_event_is_included() {
        let cal = vec![parse(CAL)];
        let from = Utc
            .with_ymd_and_hms(2026, 12, 18, 9, 15, 0)
            .unwrap()
            .with_timezone(&Local);
        // „from“ liegt mitten im Zahnarzttermin (09:15 UTC).
        let occ = occurrences(&cal, from, from + Duration::hours(1));
        assert!(occ.iter().any(|o| o.summary.starts_with("Zahnarzt")));
    }

    #[test]
    fn durations_and_zones() {
        assert_eq!(parse_duration("PT1H30M"), Some(Duration::minutes(90)));
        assert_eq!(parse_duration("P1W"), Some(Duration::weeks(1)));
        assert_eq!(parse_duration("P1DT2H"), Some(Duration::hours(26)));
        assert_eq!(parse_duration("-PT15M"), Some(Duration::minutes(-15)));
        assert_eq!(parse_duration("1H"), None);
        assert_eq!(
            zone("/mozilla.org/20050126_1/Europe/Vienna").name(),
            "Europe/Vienna"
        );
        assert_eq!(zone("Pacific Standard Time").name(), "America/Los_Angeles");
        assert!(zone("Irgendwo").is_local());
    }

    #[test]
    fn until_as_local_time_and_date() {
        let text = "BEGIN:VEVENT\nUID:a\nSUMMARY:A\nDTSTART;TZID=Europe/Berlin:20261214T070000\n\
RRULE:FREQ=DAILY;UNTIL=20261216T070000\nEND:VEVENT\n\
BEGIN:VEVENT\nUID:b\nSUMMARY:B\nDTSTART;VALUE=DATE:20261214\nRRULE:FREQ=DAILY;UNTIL=20261215\nEND:VEVENT\n";
        let cal = vec![parse(text)];
        let occ = occurrences(&cal, local(2026, 12, 13, 0, 0), local(2026, 12, 20, 0, 0));
        assert_eq!(occ.iter().filter(|o| o.summary == "A").count(), 3);
        assert_eq!(occ.iter().filter(|o| o.summary == "B").count(), 2);
    }
}
