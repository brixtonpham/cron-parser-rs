#![cfg_attr(not(feature = "napi-bindings"), forbid(unsafe_code))]
#![deny(unsafe_code)]

pub mod error;
pub mod field;
pub mod file;
pub mod schedule;

#[cfg(feature = "napi-bindings")]
pub mod napi_api {
    use napi::bindgen_prelude::*;
    use napi_derive::napi;

    use crate::file::parse_crontab_str;
    use crate::schedule::{ParseOptions, ParsedCron};

    const MAX_BATCH_COUNT: u32 = 100_000;
    const MAX_JS_DATE_MS: f64 = 8.64e15;

    #[napi(object)]
    #[derive(Default)]
    pub struct JsParseOptions {
        pub current_date_ms: Option<f64>,
        pub start_date_ms: Option<f64>,
        pub end_date_ms: Option<f64>,
        pub tz: Option<String>,
        pub strict: Option<bool>,
        pub hash_seed: Option<String>,
    }

    fn to_i64_ms(v: Option<f64>, name: &str) -> Result<Option<i64>> {
        match v {
            None => Ok(None),
            Some(f) if f.is_finite() && (-MAX_JS_DATE_MS..=MAX_JS_DATE_MS).contains(&f) => {
                Ok(Some(f as i64))
            }
            Some(_) => Err(Error::from_reason(format!(
                "Invalid {name}: out of valid Date range"
            ))),
        }
    }

    fn convert_opts(opts: Option<JsParseOptions>) -> Result<ParseOptions> {
        let o = opts.unwrap_or_default();
        Ok(ParseOptions {
            current_date_ms: to_i64_ms(o.current_date_ms, "currentDate")?,
            start_date_ms: to_i64_ms(o.start_date_ms, "startDate")?,
            end_date_ms: to_i64_ms(o.end_date_ms, "endDate")?,
            tz: o.tz,
            strict: o.strict.unwrap_or(false),
            hash_seed: o.hash_seed,
        })
    }

    #[napi(object)]
    pub struct JsCronFields {
        pub second: Vec<u32>,
        pub minute: Vec<u32>,
        pub hour: Vec<u32>,
        pub day_of_month: Vec<u32>,
        pub month: Vec<u32>,
        pub day_of_week: Vec<u32>,
        pub second_wildcard: bool,
        pub minute_wildcard: bool,
        pub hour_wildcard: bool,
        pub day_of_month_wildcard: bool,
        pub month_wildcard: bool,
        pub day_of_week_wildcard: bool,
        pub day_of_month_last: bool,
        pub day_of_month_question: bool,
        pub day_of_week_question: bool,
    }

    #[napi]
    pub struct NativeCron {
        cron: ParsedCron,
        cursor_ms: i64,
    }

    #[napi]
    impl NativeCron {
        #[napi(factory)]
        pub fn parse(expression: String, options: Option<JsParseOptions>) -> Result<Self> {
            let opts = convert_opts(options)?;
            let cron = ParsedCron::parse(&expression, &opts)
                .map_err(|e| Error::from_reason(e.to_string()))?;
            let cursor_ms = cron.initial_date_ms;
            Ok(Self { cron, cursor_ms })
        }

        #[napi]
        pub fn next_ms(&mut self) -> Result<f64> {
            let next = self
                .cron
                .next_after_ms(self.cursor_ms)
                .map_err(|e| Error::from_reason(e.to_string()))?;
            self.cursor_ms = next;
            Ok(next as f64)
        }

        #[napi]
        pub fn prev_ms(&mut self) -> Result<f64> {
            let prev = self
                .cron
                .prev_before_ms(self.cursor_ms)
                .map_err(|e| Error::from_reason(e.to_string()))?;
            self.cursor_ms = prev;
            Ok(prev as f64)
        }

        #[napi]
        pub fn has_next(&self) -> bool {
            self.cron.next_after_ms(self.cursor_ms).is_ok()
        }

        #[napi]
        pub fn has_prev(&self) -> bool {
            self.cron.prev_before_ms(self.cursor_ms).is_ok()
        }

        #[napi]
        pub fn take_ms(&mut self, limit: i32) -> Result<Vec<f64>> {
            if limit == 0 {
                return Ok(Vec::new());
            }
            let count = limit.unsigned_abs();
            if count > MAX_BATCH_COUNT {
                return Err(Error::from_reason(format!(
                    "Batch limit {count} exceeds maximum {MAX_BATCH_COUNT}"
                )));
            }
            let mut out = Vec::with_capacity(count as usize);
            if limit > 0 {
                for _ in 0..count {
                    match self.cron.next_after_ms(self.cursor_ms) {
                        Ok(ts) => {
                            self.cursor_ms = ts;
                            out.push(ts as f64);
                        }
                        Err(_) => break,
                    }
                }
            } else {
                for _ in 0..count {
                    match self.cron.prev_before_ms(self.cursor_ms) {
                        Ok(ts) => {
                            self.cursor_ms = ts;
                            out.push(ts as f64);
                        }
                        Err(_) => break,
                    }
                }
            }
            Ok(out)
        }

        #[napi]
        pub fn reset(&mut self, new_date_ms: Option<f64>) -> Result<()> {
            self.cursor_ms = match to_i64_ms(new_date_ms, "resetDate")? {
                Some(ms) => ms,
                None => self.cron.initial_date_ms,
            };
            Ok(())
        }

        #[napi]
        pub fn includes_date_ms(&self, ms: f64) -> bool {
            if !ms.is_finite() {
                return false;
            }
            self.cron.includes_date_ms(ms as i64)
        }

        #[napi]
        pub fn stringify(&self, include_seconds: Option<bool>) -> String {
            self.cron.stringify(include_seconds.unwrap_or(false))
        }

        #[napi]
        pub fn tz_name(&self) -> String {
            self.cron.tz_name.clone()
        }

        #[napi]
        pub fn fields(&self) -> JsCronFields {
            JsCronFields {
                second: self
                    .cron
                    .second
                    .values()
                    .into_iter()
                    .map(u32::from)
                    .collect(),
                minute: self
                    .cron
                    .minute
                    .values()
                    .into_iter()
                    .map(u32::from)
                    .collect(),
                hour: self.cron.hour.values().into_iter().map(u32::from).collect(),
                day_of_month: self
                    .cron
                    .day_of_month
                    .values()
                    .into_iter()
                    .map(u32::from)
                    .collect(),
                month: self
                    .cron
                    .month
                    .values()
                    .into_iter()
                    .map(u32::from)
                    .collect(),
                day_of_week: self
                    .cron
                    .day_of_week
                    .values()
                    .into_iter()
                    .map(u32::from)
                    .collect(),
                second_wildcard: self.cron.second.is_wildcard,
                minute_wildcard: self.cron.minute.is_wildcard,
                hour_wildcard: self.cron.hour.is_wildcard,
                day_of_month_wildcard: self.cron.day_of_month.is_wildcard,
                month_wildcard: self.cron.month.is_wildcard,
                day_of_week_wildcard: self.cron.day_of_week.is_wildcard,
                day_of_month_last: self.cron.day_of_month.has_last_dom,
                day_of_month_question: self.cron.day_of_month.has_question_mark,
                day_of_week_question: self.cron.day_of_week.has_question_mark,
            }
        }
    }

    #[napi(object)]
    pub struct JsKeyValue {
        pub key: String,
        pub value: String,
    }

    #[napi(object)]
    pub struct JsCrontabEntry {
        pub expression: String,
        pub command: String,
        pub tz: Option<String>,
    }

    #[napi(object)]
    pub struct JsCrontabResult {
        pub variables: Vec<JsKeyValue>,
        pub entries: Vec<JsCrontabEntry>,
        pub errors: Vec<JsKeyValue>,
    }

    #[napi]
    pub fn parse_crontab_native(
        content: String,
        options: Option<JsParseOptions>,
    ) -> Result<JsCrontabResult> {
        let opts = convert_opts(options)?;
        let parsed =
            parse_crontab_str(&content, &opts).map_err(|e| Error::from_reason(e.to_string()))?;
        let variables: Vec<JsKeyValue> = parsed
            .variables
            .into_iter()
            .map(|(key, value)| JsKeyValue { key, value })
            .collect();
        let errors: Vec<JsKeyValue> = parsed
            .errors
            .into_iter()
            .map(|(key, value)| JsKeyValue { key, value })
            .collect();
        let entries = parsed
            .expressions
            .into_iter()
            .map(|e| JsCrontabEntry {
                expression: e.expression,
                command: e.command,
                tz: Some(e.cron.tz_name),
            })
            .collect();
        Ok(JsCrontabResult {
            variables,
            entries,
            errors,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::DateTime;

    use crate::file::parse_crontab_str;
    use crate::schedule::{ParseOptions, ParsedCron};

    fn parse_iso(s: &str) -> i64 {
        DateTime::parse_from_rfc3339(s)
            .expect("valid rfc3339")
            .timestamp_millis()
    }

    fn fmt_iso(ms: i64) -> String {
        DateTime::from_timestamp_millis(ms)
            .expect("valid ms")
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
    }

    #[test]
    fn basic_five_field_and_presets() {
        let opts = ParseOptions {
            current_date_ms: Some(parse_iso("2026-01-01T00:00:00Z")),
            tz: Some("UTC".to_string()),
            ..Default::default()
        };
        let c = ParsedCron::parse("*/5 * * * *", &opts).unwrap();
        let n1 = c.next_after_ms(c.initial_date_ms).unwrap();
        let n2 = c.next_after_ms(n1).unwrap();
        assert_eq!(fmt_iso(n1), "2026-01-01T00:05:00.000Z");
        assert_eq!(fmt_iso(n2), "2026-01-01T00:10:00.000Z");

        let daily = ParsedCron::parse("@daily", &opts).unwrap();
        assert_eq!(
            fmt_iso(daily.next_after_ms(daily.initial_date_ms).unwrap()),
            "2026-01-02T00:00:00.000Z"
        );
    }

    #[test]
    fn special_tokens_l_w_nth_and_hash() {
        let opts = ParseOptions {
            current_date_ms: Some(parse_iso("2026-01-01T00:00:00Z")),
            tz: Some("UTC".to_string()),
            hash_seed: Some("job-a".to_string()),
            ..Default::default()
        };
        let last_dom = ParsedCron::parse("0 0 L * *", &opts).unwrap();
        assert_eq!(
            fmt_iso(last_dom.next_after_ms(last_dom.initial_date_ms).unwrap()),
            "2026-01-31T00:00:00.000Z"
        );

        let last_fri = ParsedCron::parse("0 0 * * 5L", &opts).unwrap();
        assert_eq!(
            fmt_iso(last_fri.next_after_ms(last_fri.initial_date_ms).unwrap()),
            "2026-01-30T00:00:00.000Z"
        );

        let third_fri = ParsedCron::parse("0 0 * * 5#3", &opts).unwrap();
        assert_eq!(
            fmt_iso(third_fri.next_after_ms(third_fri.initial_date_ms).unwrap()),
            "2026-01-16T00:00:00.000Z"
        );

        // 2026-01-17 is Saturday -> nearest weekday 17W is Friday 2026-01-16
        let nearest_w = ParsedCron::parse("0 0 17W * *", &opts).unwrap();
        assert_eq!(
            fmt_iso(nearest_w.next_after_ms(nearest_w.initial_date_ms).unwrap()),
            "2026-01-16T00:00:00.000Z"
        );
    }

    #[test]
    fn dst_transitions_america_new_york() {
        let sf = ParsedCron::parse(
            "30 2 * * *",
            &ParseOptions {
                current_date_ms: Some(parse_iso("2026-03-08T00:00:00-05:00")),
                tz: Some("America/New_York".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
        let n1 = sf.next_after_ms(sf.initial_date_ms).unwrap();
        assert_eq!(fmt_iso(n1), "2026-03-08T07:30:00.000Z");

        let fb = ParsedCron::parse(
            "30 1 * * *",
            &ParseOptions {
                current_date_ms: Some(parse_iso("2026-11-01T00:00:00-04:00")),
                tz: Some("America/New_York".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
        let f1 = fb.next_after_ms(fb.initial_date_ms).unwrap();
        let f2 = fb.next_after_ms(f1).unwrap();
        assert_eq!(fmt_iso(f1), "2026-11-01T05:30:00.000Z");
        assert_eq!(fmt_iso(f2), "2026-11-02T06:30:00.000Z");
    }

    #[test]
    fn kills_all_2026_cves() {
        let opts = ParseOptions::default();
        // CVE-2026-137058: unbounded H/<step> heap exhaustion
        assert!(ParsedCron::parse("H/999999999999 * * * *", &opts).is_err());
        assert!(ParsedCron::parse("H/0 * * * *", &opts).is_err());
        assert!(ParsedCron::parse("H/1e308 * * * *", &opts).is_err());
        // Nov 16 2026 fractional step infinite hang
        assert!(ParsedCron::parse("H/0.1 * * * *", &opts).is_err());
        assert!(ParsedCron::parse("H(0-59)/0.5 * * * *", &opts).is_err());
        assert!(ParsedCron::parse("*/0.5 * * * *", &opts).is_err());
        // Oct 11 2026 incomplete H(min-max)/<step> bound
        assert!(ParsedCron::parse("H(0-10)/99 * * * *", &opts).is_err());
        assert!(ParsedCron::parse("H(50-10)/5 * * * *", &opts).is_err());
        assert!(ParsedCron::parse("H(0-99)/5 * * * *", &opts).is_err());
        // Oct 31 2026 __proto__ prototype pollution in CronFileParser
        let tab = parse_crontab_str(
            "__proto__=polluted\nconstructor=bad\nprototype=bad\nMAILTO=ops\n0 0 * * * /bin/true\n",
            &opts,
        )
        .unwrap();
        assert!(!tab.variables.contains_key("__proto__"));
        assert!(!tab.variables.contains_key("constructor"));
        assert!(!tab.variables.contains_key("prototype"));
        assert_eq!(tab.variables.get("MAILTO").map(String::as_str), Some("ops"));
        assert_eq!(tab.errors.len(), 3);
    }
}
