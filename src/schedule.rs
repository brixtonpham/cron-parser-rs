#![forbid(unsafe_code)]

use std::str::FromStr;

use chrono::{
    DateTime, Datelike, Duration, LocalResult, NaiveDate, Offset, TimeZone, Timelike, Utc,
};
use chrono_tz::Tz;

use crate::error::CronError;
use crate::field::{parse_field, FieldKind, FieldSpec, MAX_EXPR_LEN};

const MAX_SEARCH_YEARS: i32 = 100;
const MAX_SEARCH_ITERATIONS: usize = 50_000;

#[derive(Debug, Clone, Default)]
pub struct ParseOptions {
    pub current_date_ms: Option<i64>,
    pub start_date_ms: Option<i64>,
    pub end_date_ms: Option<i64>,
    pub tz: Option<String>,
    pub strict: bool,
    pub hash_seed: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ParsedCron {
    pub second: FieldSpec,
    pub minute: FieldSpec,
    pub hour: FieldSpec,
    pub day_of_month: FieldSpec,
    pub month: FieldSpec,
    pub day_of_week: FieldSpec,
    pub has_seconds: bool,
    pub tz: Tz,
    pub tz_name: String,
    pub is_utc: bool,
    pub start_date_ms: Option<i64>,
    pub end_date_ms: Option<i64>,
    pub initial_date_ms: i64,
}

fn expand_preset(expr: &str) -> Option<&'static str> {
    match expr.to_ascii_lowercase().as_str() {
        "@yearly" | "@annually" => Some("0 0 0 1 1 *"),
        "@monthly" => Some("0 0 0 1 * *"),
        "@weekly" => Some("0 0 0 * * 0"),
        "@daily" | "@midnight" => Some("0 0 0 * * *"),
        "@hourly" => Some("0 0 * * * *"),
        "@minutely" => Some("0 * * * * *"),
        "@secondly" => Some("* * * * * *"),
        "@weekdays" => Some("0 0 0 * * 1-5"),
        "@weekends" => Some("0 0 0 * * 0,6"),
        _ => None,
    }
}

pub fn parse_tz(tz_opt: Option<&str>) -> Result<(Tz, String, bool), CronError> {
    let raw = match tz_opt {
        Some(s) if !s.trim().is_empty() => s.trim(),
        _ => return Ok((Tz::UTC, "UTC".to_string(), true)),
    };
    if raw.eq_ignore_ascii_case("UTC")
        || raw.eq_ignore_ascii_case("Etc/UTC")
        || raw.eq_ignore_ascii_case("GMT")
        || raw.eq_ignore_ascii_case("Etc/GMT")
        || raw == "Z"
    {
        return Ok((Tz::UTC, raw.to_string(), true));
    }
    let tz = Tz::from_str(raw).map_err(|_| CronError::InvalidTimezone {
        tz: raw.to_string(),
    })?;
    Ok((tz, raw.to_string(), false))
}

pub const fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

pub const fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

fn day_of_week_ymd(year: i32, month: u8, day: u8) -> u8 {
    NaiveDate::from_ymd_opt(year, u32::from(month), u32::from(day))
        .map(|d| d.weekday().num_days_from_sunday() as u8)
        .unwrap_or(0)
}

fn floor_to_second_ms(ms: i64) -> Option<i64> {
    ms.checked_sub(ms.rem_euclid(1000))
}

impl ParsedCron {
    pub fn parse(expression: &str, opts: &ParseOptions) -> Result<Self, CronError> {
        if expression.len() > MAX_EXPR_LEN {
            return Err(CronError::ExpressionTooLong {
                len: expression.len(),
                max: MAX_EXPR_LEN,
            });
        }

        let trimmed = expression.trim();
        if trimmed.is_empty() {
            return Err(CronError::EmptyExpression);
        }

        let seed = opts.hash_seed.as_deref().unwrap_or(trimmed);

        let (parts, has_seconds): (Vec<&str>, bool) = if trimmed.starts_with('@') {
            if opts.strict {
                return Err(CronError::InvalidToken {
                    field: "expression",
                    token: trimmed.to_string(),
                });
            }
            let expanded = expand_preset(trimmed).ok_or_else(|| CronError::InvalidToken {
                field: "expression",
                token: trimmed.to_string(),
            })?;
            (expanded.split_whitespace().collect(), false)
        } else {
            let split: Vec<&str> = trimmed.split_whitespace().collect();
            match split.len() {
                5 => {
                    if opts.strict {
                        return Err(CronError::InvalidFieldCount {
                            got: 5,
                            expected: "6 (strict mode)",
                        });
                    }
                    let mut six = Vec::with_capacity(6);
                    six.push("0");
                    six.extend(split);
                    (six, false)
                }
                6 => (split, true),
                n => {
                    return Err(CronError::InvalidFieldCount {
                        got: n,
                        expected: if opts.strict { "6" } else { "5 or 6" },
                    });
                }
            }
        };

        let second = parse_field(FieldKind::Second, parts[0], seed)?;
        let minute = parse_field(FieldKind::Minute, parts[1], seed)?;
        let hour = parse_field(FieldKind::Hour, parts[2], seed)?;
        let day_of_month = parse_field(FieldKind::DayOfMonth, parts[3], seed)?;
        let month = parse_field(FieldKind::Month, parts[4], seed)?;
        let day_of_week = parse_field(FieldKind::DayOfWeek, parts[5], seed)?;

        let (tz, tz_name, is_utc) = parse_tz(opts.tz.as_deref())?;
        let initial_date_ms = opts
            .current_date_ms
            .unwrap_or_else(|| Utc::now().timestamp_millis());

        Ok(Self {
            second,
            minute,
            hour,
            day_of_month,
            month,
            day_of_week,
            has_seconds,
            tz,
            tz_name,
            is_utc,
            start_date_ms: opts.start_date_ms,
            end_date_ms: opts.end_date_ms,
            initial_date_ms,
        })
    }

    fn dom_matches(&self, year: i32, month: u8, day: u8) -> bool {
        if (self.day_of_month.mask & (1u64 << day)) != 0 {
            return true;
        }
        let last_day = days_in_month(year, month);
        if self.day_of_month.has_last_dom && day == last_day {
            return true;
        }
        if self.day_of_month.has_last_weekday {
            let last_dow = day_of_week_ymd(year, month, last_day);
            let target = match last_dow {
                6 => last_day - 1, // Sat -> Fri
                0 => last_day - 2, // Sun -> Fri
                _ => last_day,
            };
            if day == target {
                return true;
            }
        }
        if self.day_of_month.nearest_weekdays_mask != 0 {
            let mut m = self.day_of_month.nearest_weekdays_mask;
            while m != 0 {
                let target_day = m.trailing_zeros() as u8;
                m &= m - 1;
                if target_day <= last_day {
                    let tdow = day_of_week_ymd(year, month, target_day);
                    let nearest = match tdow {
                        6 => {
                            if target_day == 1 {
                                3
                            } else {
                                target_day - 1
                            }
                        }
                        0 => {
                            if target_day == last_day {
                                target_day - 2
                            } else {
                                target_day + 1
                            }
                        }
                        _ => target_day,
                    };
                    if day == nearest {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn dow_matches(&self, year: i32, month: u8, day: u8) -> bool {
        let dow = day_of_week_ymd(year, month, day);
        if (self.day_of_week.mask & (1u64 << dow)) != 0 {
            return true;
        }
        let last_day = days_in_month(year, month);
        if (self.day_of_week.last_dow_mask & (1u8 << dow)) != 0 && day + 7 > last_day {
            return true;
        }
        if !self.day_of_week.nth_dows.is_empty() {
            let nth = (day - 1) / 7 + 1;
            if self.day_of_week.nth_dows.contains(&(dow, nth)) {
                return true;
            }
        }
        false
    }

    fn day_matches(&self, year: i32, month: u8, day: u8) -> bool {
        let dom_wc = self.day_of_month.is_wildcard;
        let dow_wc = self.day_of_week.is_wildcard;
        match (dom_wc, dow_wc) {
            (true, true) => true,
            (true, false) => self.dow_matches(year, month, day),
            (false, true) => self.dom_matches(year, month, day),
            (false, false) => {
                self.dom_matches(year, month, day) || self.dow_matches(year, month, day)
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve_local_candidates(
        &self,
        year: i32,
        month: u8,
        day: u8,
        hour: u8,
        minute: u8,
        second: u8,
        allow_gap_shift: bool,
    ) -> Option<(i64, Option<i64>)> {
        let nd = NaiveDate::from_ymd_opt(year, u32::from(month), u32::from(day))?;
        let ndt = nd.and_hms_opt(u32::from(hour), u32::from(minute), u32::from(second))?;
        if self.is_utc {
            return Some((ndt.and_utc().timestamp_millis(), None));
        }
        match self.tz.from_local_datetime(&ndt) {
            LocalResult::Single(dt) => Some((dt.timestamp_millis(), None)),
            LocalResult::Ambiguous(earliest, latest) => {
                Some((earliest.timestamp_millis(), Some(latest.timestamp_millis())))
            }
            LocalResult::None => {
                if !allow_gap_shift {
                    return None;
                }
                // Spring-forward DST gap: interpret wall time with the pre-gap offset
                // (e.g. 02:30 EST -> 07:30Z = 03:30 EDT), matching cron-parser v5 forward iteration.
                let before = ndt - Duration::hours(2);
                let pre_offset_secs = match self.tz.from_local_datetime(&before) {
                    LocalResult::Single(dt) => dt.offset().fix().local_minus_utc(),
                    LocalResult::Ambiguous(dt, _) => dt.offset().fix().local_minus_utc(),
                    LocalResult::None => 0,
                };
                Some((
                    ndt.and_utc().timestamp_millis() - i64::from(pre_offset_secs) * 1000,
                    None,
                ))
            }
        }
    }

    fn utc_ms_to_local_parts(&self, ms: i64) -> Option<(i32, u8, u8, u8, u8, u8)> {
        let utc_dt: DateTime<Utc> = DateTime::from_timestamp_millis(ms)?;
        if self.is_utc {
            return Some((
                utc_dt.year(),
                utc_dt.month() as u8,
                utc_dt.day() as u8,
                utc_dt.hour() as u8,
                utc_dt.minute() as u8,
                utc_dt.second() as u8,
            ));
        }
        let local = utc_dt.with_timezone(&self.tz);
        Some((
            local.year(),
            local.month() as u8,
            local.day() as u8,
            local.hour() as u8,
            local.minute() as u8,
            local.second() as u8,
        ))
    }

    pub fn includes_date_ms(&self, ms: i64) -> bool {
        let Some((year, month, day, hour, minute, second)) = self.utc_ms_to_local_parts(ms) else {
            return false;
        };
        if (self.month.mask & (1u64 << month)) == 0 {
            return false;
        }
        if !self.day_matches(year, month, day) {
            return false;
        }
        if (self.hour.mask & (1u64 << hour)) == 0 {
            return false;
        }
        if (self.minute.mask & (1u64 << minute)) == 0 {
            return false;
        }
        if (self.second.mask & (1u64 << second)) == 0 {
            return false;
        }
        true
    }

    pub fn next_after_ms(&self, after_ms: i64) -> Result<i64, CronError> {
        let min_month = self.month.min_value().ok_or(CronError::NoMatchingDate)?;
        let min_hour = self.hour.min_value().ok_or(CronError::NoMatchingDate)?;
        let min_minute = self.minute.min_value().ok_or(CronError::NoMatchingDate)?;
        let min_second = self.second.min_value().ok_or(CronError::NoMatchingDate)?;

        let effective_after = self.start_date_ms.map_or(after_ms, |s| after_ms.max(s));

        let start_search_ms = floor_to_second_ms(effective_after)
            .and_then(|ms| ms.checked_add(1000))
            .ok_or(CronError::OutOfTimespan)?;

        let (mut year, mut month, mut day, mut hour, mut minute, mut second) = self
            .utc_ms_to_local_parts(start_search_ms)
            .ok_or(CronError::OutOfTimespan)?;

        let max_year = year.saturating_add(MAX_SEARCH_YEARS);

        for _ in 0..MAX_SEARCH_ITERATIONS {
            if year > max_year {
                return Err(CronError::NoMatchingDate);
            }

            // 1. Month
            match self.month.next_at_or_after(month) {
                Some(m) if m == month => {}
                Some(m) => {
                    month = m;
                    day = 1;
                    hour = min_hour;
                    minute = min_minute;
                    second = min_second;
                }
                None => {
                    year += 1;
                    month = min_month;
                    day = 1;
                    hour = min_hour;
                    minute = min_minute;
                    second = min_second;
                    continue;
                }
            }

            // 2. Day
            let dim = days_in_month(year, month);
            if day > dim {
                month += 1;
                if month > 12 {
                    year += 1;
                    month = min_month;
                }
                day = 1;
                hour = min_hour;
                minute = min_minute;
                second = min_second;
                continue;
            }
            if !self.day_matches(year, month, day) {
                day += 1;
                hour = min_hour;
                minute = min_minute;
                second = min_second;
                continue;
            }

            // 3. Hour
            match self.hour.next_at_or_after(hour) {
                Some(h) if h == hour => {}
                Some(h) => {
                    hour = h;
                    minute = min_minute;
                    second = min_second;
                }
                None => {
                    day += 1;
                    hour = min_hour;
                    minute = min_minute;
                    second = min_second;
                    continue;
                }
            }

            // 4. Minute
            match self.minute.next_at_or_after(minute) {
                Some(m) if m == minute => {}
                Some(m) => {
                    minute = m;
                    second = min_second;
                }
                None => {
                    hour += 1;
                    minute = min_minute;
                    second = min_second;
                    if hour > 23 {
                        day += 1;
                        hour = min_hour;
                    }
                    continue;
                }
            }

            // 5. Second
            match self.second.next_at_or_after(second) {
                Some(s) => {
                    second = s;
                }
                None => {
                    minute += 1;
                    second = min_second;
                    if minute > 59 {
                        hour += 1;
                        minute = min_minute;
                        if hour > 23 {
                            day += 1;
                            hour = min_hour;
                        }
                    }
                    continue;
                }
            }

            let resolved = self
                .resolve_local_candidates(year, month, day, hour, minute, second, true)
                .and_then(|(earliest, latest_opt)| {
                    if earliest > effective_after {
                        Some(earliest)
                    } else {
                        latest_opt.filter(|&latest| latest > effective_after)
                    }
                });

            let Some(utc_ms) = resolved else {
                // Fall-back repeated local time already passed: step forward by 1 second in local wall time.
                second += 1;
                if second > 59 {
                    second = 0;
                    minute += 1;
                    if minute > 59 {
                        minute = 0;
                        hour += 1;
                        if hour > 23 {
                            hour = 0;
                            day += 1;
                        }
                    }
                }
                continue;
            };

            if let Some(end_ms) = self.end_date_ms {
                if utc_ms > end_ms {
                    return Err(CronError::OutOfTimespan);
                }
            }

            return Ok(utc_ms);
        }

        Err(CronError::NoMatchingDate)
    }

    pub fn prev_before_ms(&self, before_ms: i64) -> Result<i64, CronError> {
        let max_month = self.month.max_value().ok_or(CronError::NoMatchingDate)?;
        let max_hour = self.hour.max_value().ok_or(CronError::NoMatchingDate)?;
        let max_minute = self.minute.max_value().ok_or(CronError::NoMatchingDate)?;
        let max_second = self.second.max_value().ok_or(CronError::NoMatchingDate)?;

        let effective_before = self.end_date_ms.map_or(before_ms, |e| before_ms.min(e));

        let start_search_ms = if effective_before.rem_euclid(1000) == 0 {
            effective_before
                .checked_sub(1000)
                .ok_or(CronError::OutOfTimespan)?
        } else {
            floor_to_second_ms(effective_before).ok_or(CronError::OutOfTimespan)?
        };

        let (mut year, mut month, mut day, mut hour, mut minute, mut second) = self
            .utc_ms_to_local_parts(start_search_ms)
            .ok_or(CronError::OutOfTimespan)?;

        let min_year = year.saturating_sub(MAX_SEARCH_YEARS);

        for _ in 0..MAX_SEARCH_ITERATIONS {
            if year < min_year {
                return Err(CronError::NoMatchingDate);
            }

            // 1. Month
            match self.month.prev_at_or_before(month) {
                Some(m) if m == month => {}
                Some(m) => {
                    month = m;
                    day = days_in_month(year, month);
                    hour = max_hour;
                    minute = max_minute;
                    second = max_second;
                }
                None => {
                    year -= 1;
                    month = max_month;
                    day = days_in_month(year, month);
                    hour = max_hour;
                    minute = max_minute;
                    second = max_second;
                    continue;
                }
            }

            // 2. Day
            if day == 0 {
                if month <= 1 {
                    year -= 1;
                    month = max_month;
                } else {
                    month -= 1;
                }
                day = days_in_month(year, month);
                hour = max_hour;
                minute = max_minute;
                second = max_second;
                continue;
            }
            if !self.day_matches(year, month, day) {
                day -= 1;
                hour = max_hour;
                minute = max_minute;
                second = max_second;
                continue;
            }

            // 3. Hour
            match self.hour.prev_at_or_before(hour) {
                Some(h) if h == hour => {}
                Some(h) => {
                    hour = h;
                    minute = max_minute;
                    second = max_second;
                }
                None => {
                    day -= 1;
                    hour = max_hour;
                    minute = max_minute;
                    second = max_second;
                    continue;
                }
            }

            // 4. Minute
            match self.minute.prev_at_or_before(minute) {
                Some(m) if m == minute => {}
                Some(m) => {
                    minute = m;
                    second = max_second;
                }
                None => {
                    if hour == 0 {
                        day -= 1;
                        hour = max_hour;
                    } else {
                        hour -= 1;
                    }
                    minute = max_minute;
                    second = max_second;
                    continue;
                }
            }

            // 5. Second
            match self.second.prev_at_or_before(second) {
                Some(s) => {
                    second = s;
                }
                None => {
                    if minute == 0 {
                        if hour == 0 {
                            day -= 1;
                            hour = max_hour;
                        } else {
                            hour -= 1;
                        }
                        minute = max_minute;
                    } else {
                        minute -= 1;
                    }
                    second = max_second;
                    continue;
                }
            }

            let resolved = self
                .resolve_local_candidates(year, month, day, hour, minute, second, false)
                .and_then(|(earliest, latest_opt)| {
                    if let Some(latest) = latest_opt {
                        if latest < effective_before {
                            return Some(latest);
                        }
                    }
                    if earliest < effective_before {
                        Some(earliest)
                    } else {
                        None
                    }
                });

            let Some(utc_ms) = resolved else {
                if second == 0 {
                    second = 59;
                    if minute == 0 {
                        minute = 59;
                        if hour == 0 {
                            hour = 23;
                            day -= 1;
                        } else {
                            hour -= 1;
                        }
                    } else {
                        minute -= 1;
                    }
                } else {
                    second -= 1;
                }
                continue;
            };

            if let Some(start_ms) = self.start_date_ms {
                if utc_ms < start_ms {
                    return Err(CronError::OutOfTimespan);
                }
            }

            return Ok(utc_ms);
        }

        Err(CronError::NoMatchingDate)
    }

    pub fn stringify(&self, include_seconds: bool) -> String {
        let mut parts = Vec::with_capacity(6);
        if include_seconds {
            parts.push(self.second.stringify());
        }
        parts.push(self.minute.stringify());
        parts.push(self.hour.stringify());
        parts.push(self.day_of_month.stringify());
        parts.push(self.month.stringify());
        parts.push(self.day_of_week.stringify());
        parts.join(" ")
    }
}
