use gpui::SharedString;
use i18n::t;

/// The names of the months, from January.
const MONTHS: [&str; 12] = [
    "month-1", "month-2", "month-3", "month-4", "month-5", "month-6", "month-7", "month-8",
    "month-9", "month-10", "month-11", "month-12",
];

/// A day spelled out, from a Unix time. No time gives no text.
pub(crate) fn stamp(seconds: Option<i64>) -> SharedString {
    seconds
        .and_then(|seconds| jiff::Timestamp::new(seconds, 0).ok())
        .map(|stamp| spelled(stamp.to_zoned_datetime(jiff::tz::TimeZone::UTC).date()))
        .unwrap_or_default()
}

/// A day of the calendar, spelled out the same way. No day gives no text.
pub(crate) fn day(date: Option<jiff::civil::Date>) -> SharedString {
    date.map(spelled).unwrap_or_default()
}

/// How long ago a Unix time was, in minutes up to an hour, then by day and clock time.
pub(crate) fn relative_stamp(seconds: Option<i64>) -> SharedString {
    let Some(stamp) = seconds.and_then(|seconds| jiff::Timestamp::new(seconds, 0).ok()) else {
        return SharedString::default();
    };
    let zone = jiff::tz::TimeZone::system();
    let now = jiff::Timestamp::now();
    let seen = stamp.to_zoned_datetime(zone.clone());
    let today = now.to_zoned_datetime(zone).date();
    let minutes = (now.as_second() - stamp.as_second()) / 60;
    let time = seen.strftime("%H:%M").to_string();

    match (minutes, seen.date()) {
        (..=0, _) => t!("date-just-now"),
        (1, _) => t!("date-minute-ago"),
        (..=59, _) => t!("date-minutes-ago", count = minutes),
        (_, day) if day == today => t!("date-today", time = &time),
        (_, day) if today.yesterday().is_ok_and(|past| past == day) => {
            t!("date-yesterday", time = &time)
        }
        _ => {
            let date = spelled(seen.date());
            t!("date-time", date = &date, time = &time)
        }
    }
}

/// A day of the calendar in the words of the active language.
fn spelled(date: jiff::civil::Date) -> SharedString {
    let month = i18n::lookup(MONTHS[usize::from(date.month().unsigned_abs()) - 1], None);
    t!(
        "date-full",
        month = &month,
        day = date.day().to_string(),
        year = format!("{:04}", date.year())
    )
}
