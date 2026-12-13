#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use crate::error::CronError;
use crate::schedule::{ParseOptions, ParsedCron};

pub const MAX_CRONTAB_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_CRONTAB_LINES: usize = 100_000;

const FORBIDDEN_KEYS: &[&str] = &["__proto__", "constructor", "prototype"];

#[derive(Debug, Clone)]
pub struct ParsedCrontabEntry {
    pub expression: String,
    pub command: String,
    pub cron: ParsedCron,
}

#[derive(Debug, Clone)]
pub struct ParsedCrontab {
    pub variables: BTreeMap<String, String>,
    pub expressions: Vec<ParsedCrontabEntry>,
    pub errors: BTreeMap<String, String>,
}

fn is_valid_var_name(name: &str) -> bool {
    if name.is_empty() || name.len() > 128 {
        return false;
    }
    if FORBIDDEN_KEYS.iter().any(|k| k.eq_ignore_ascii_case(name)) {
        return false;
    }
    let mut bytes = name.bytes();
    let first = match bytes.next() {
        Some(b) => b,
        None => return false,
    };
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return false;
    }
    bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn unquote_value(v: &str) -> String {
    let trimmed = v.trim();
    if trimmed.len() >= 2 {
        let bytes = trimmed.as_bytes();
        if (bytes[0] == b'"' && bytes[bytes.len() - 1] == b'"')
            || (bytes[0] == b'\'' && bytes[bytes.len() - 1] == b'\'')
        {
            return trimmed[1..trimmed.len() - 1].to_string();
        }
    }
    trimmed.to_string()
}

pub fn parse_crontab_str(content: &str, opts: &ParseOptions) -> Result<ParsedCrontab, CronError> {
    if content.len() > MAX_CRONTAB_BYTES {
        return Err(CronError::InvalidInput(format!(
            "Crontab size {} exceeds maximum {} bytes",
            content.len(),
            MAX_CRONTAB_BYTES
        )));
    }

    let mut variables = BTreeMap::new();
    let mut expressions = Vec::new();
    let mut errors = BTreeMap::new();

    for (idx, raw_line) in content.lines().enumerate() {
        if idx >= MAX_CRONTAB_LINES {
            return Err(CronError::InvalidInput(format!(
                "Crontab line count exceeds maximum {MAX_CRONTAB_LINES}"
            )));
        }
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        // Variable assignment: KEY=VALUE (only if no whitespace before '=')
        if let Some((lhs, rhs)) = line.split_once('=') {
            let key = lhs.trim();
            if !key.contains(char::is_whitespace) {
                if !is_valid_var_name(key) {
                    errors.insert(
                        line.to_string(),
                        format!("Invalid or forbidden variable name: {key:?}"),
                    );
                } else {
                    variables.insert(key.to_string(), unquote_value(rhs));
                }
                continue;
            }
        }

        // Cron entry: either `@preset <cmd>` or `<5 fields> <cmd>` (or 6 fields if strict=false)
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.is_empty() {
            continue;
        }

        let field_count = if opts.strict { 6 } else { 5 };
        let (expr_str, cmd_str) = if tokens[0].starts_with('@') {
            let expr = tokens[0].to_string();
            let cmd = if tokens.len() > 1 {
                tokens[1..].join(" ")
            } else {
                String::new()
            };
            (expr, cmd)
        } else if tokens.len() >= field_count {
            let expr = tokens[0..field_count].join(" ");
            let cmd = if tokens.len() > field_count {
                tokens[field_count..].join(" ")
            } else {
                String::new()
            };
            (expr, cmd)
        } else {
            errors.insert(
                line.to_string(),
                format!("Invalid crontab line: fewer than {field_count} fields"),
            );
            continue;
        };

        let mut line_opts = opts.clone();
        if line_opts.tz.is_none() {
            if let Some(tz_val) = variables.get("CRON_TZ").or_else(|| variables.get("TZ")) {
                line_opts.tz = Some(tz_val.clone());
            }
        }

        match ParsedCron::parse(&expr_str, &line_opts) {
            Ok(cron) => expressions.push(ParsedCrontabEntry {
                expression: expr_str,
                command: cmd_str,
                cron,
            }),
            Err(e) => {
                errors.insert(line.to_string(), e.to_string());
            }
        }
    }

    Ok(ParsedCrontab {
        variables,
        expressions,
        errors,
    })
}
