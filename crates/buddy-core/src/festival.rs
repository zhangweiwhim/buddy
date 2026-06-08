use chrono::{Datelike, Local, NaiveDate};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Festival {
    Christmas,
    ChineseNewYear,
    Birthday,
}

pub fn today(birthday: Option<&str>, enabled: bool) -> Option<Festival> {
    if !enabled {
        return None;
    }
    let now = Local::now().date_naive();
    let month = now.month();
    let day = now.day();

    if let Some(bday) = birthday {
        if let Some((bm, bd)) = parse_md(bday) {
            if bm == month && bd == day {
                return Some(Festival::Birthday);
            }
        }
    }

    if month == 12 && (24..=26).contains(&day) {
        return Some(Festival::Christmas);
    }

    // Lunar New Year has no closed-form Gregorian date, so it's tabulated in
    // CNY_TABLE (the `cny_table_not_stale` test fails before it expires).
    if is_cny(now) {
        return Some(Festival::ChineseNewYear);
    }
    None
}

/// True if `now` is within ±1 day of a tabulated Lunar New Year date. Compares
/// whole calendar dates (not month+day) so the ±1 window spans month and year
/// boundaries correctly — e.g. 2033's CNY is Jan 31, whose +1 day is Feb 1, a
/// case a `month == month` match silently dropped.
fn is_cny(now: NaiveDate) -> bool {
    CNY_TABLE.iter().any(|&(y, m, d)| {
        NaiveDate::from_ymd_opt(y, m, d)
            .map(|cny| (now - cny).num_days().abs() <= 1)
            .unwrap_or(false)
    })
}

/// Lunar New Year (Gregorian) dates — no closed form, so tabulated. Extend this
/// before the last year rolls around; the `cny_table_not_stale` test trips first.
const CNY_TABLE: &[(i32, u32, u32)] = &[
    (2024, 2, 10),
    (2025, 1, 29),
    (2026, 2, 17),
    (2027, 2, 6),
    (2028, 1, 26),
    (2029, 2, 13),
    (2030, 2, 3),
    (2031, 1, 23),
    (2032, 2, 11),
    (2033, 1, 31),
    (2034, 2, 19),
    (2035, 2, 8),
    (2036, 1, 28),
    (2037, 2, 15),
    (2038, 2, 4),
    (2039, 1, 24),
    (2040, 2, 12),
];

fn parse_md(s: &str) -> Option<(u32, u32)> {
    let mut parts = s.split(['-', '/']);
    let m: u32 = parts.next()?.trim().parse().ok()?;
    let d: u32 = parts.next()?.trim().parse().ok()?;
    if (1..=12).contains(&m) && (1..=31).contains(&d) {
        Some((m, d))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Staleness guard: the CNY overlay silently stops firing once the table runs
    // out (it has no closed-form fallback). Fail the build while there's still a
    // year of runway, so a release ships a fresh table instead of a dead one.
    #[test]
    fn cny_table_not_stale() {
        let last = CNY_TABLE.last().expect("table non-empty").0;
        let now = Local::now().year();
        assert!(
            last >= now + 1,
            "CNY_TABLE ends at {last} but it's already {now} — extend it (dates \
             are tabulated; see festival.rs)"
        );
    }

    #[test]
    fn cny_pm1_window_spans_month_boundary() {
        // 2033 CNY is Jan 31 (last day of January); its +1 day is Feb 1, which a
        // naive `*m == month` match dropped. The date-based window must catch it.
        assert!(is_cny(NaiveDate::from_ymd_opt(2033, 1, 30).unwrap())); // -1 day
        assert!(is_cny(NaiveDate::from_ymd_opt(2033, 1, 31).unwrap())); // exact
        assert!(is_cny(NaiveDate::from_ymd_opt(2033, 2, 1).unwrap())); // +1, cross-month
        assert!(!is_cny(NaiveDate::from_ymd_opt(2033, 2, 2).unwrap())); // +2 day
        assert!(!is_cny(NaiveDate::from_ymd_opt(2033, 1, 29).unwrap())); // -2 day
    }

    #[test]
    fn cny_table_entries_are_valid_and_sorted() {
        let mut prev = 0;
        for (y, m, d) in CNY_TABLE {
            assert!(*y > prev, "years must be strictly increasing");
            prev = *y;
            assert!((1..=2).contains(m), "CNY falls in Jan/Feb, got month {m}");
            assert!((1..=31).contains(d), "bad day {d}");
        }
    }
}
