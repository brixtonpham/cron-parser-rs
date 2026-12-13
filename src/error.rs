#![forbid(unsafe_code)]

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CronError {
    EmptyExpression,
    ExpressionTooLong {
        len: usize,
        max: usize,
    },
    InvalidFieldCount {
        got: usize,
        expected: &'static str,
    },
    TooManyAtoms {
        field: &'static str,
        max: usize,
    },
    InvalidToken {
        field: &'static str,
        token: String,
    },
    InvalidRange {
        field: &'static str,
        token: String,
    },
    InvalidStep {
        field: &'static str,
        token: String,
    },
    OutOfRange {
        field: &'static str,
        value: u32,
        min: u32,
        max: u32,
    },
    InvalidTimezone {
        tz: String,
    },
    OutOfTimespan,
    NoMatchingDate,
    InvalidInput(String),
}

impl fmt::Display for CronError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyExpression => write!(f, "Invalid cron expression: empty input"),
            Self::ExpressionTooLong { len, max } => {
                write!(
                    f,
                    "Invalid cron expression: length {len} exceeds maximum {max}"
                )
            }
            Self::InvalidFieldCount { got, expected } => {
                write!(
                    f,
                    "Invalid cron expression: expected {expected} fields, got {got}"
                )
            }
            Self::TooManyAtoms { field, max } => {
                write!(
                    f,
                    "Invalid {field} field: exceeds maximum of {max} comma-separated items"
                )
            }
            Self::InvalidToken { field, token } => {
                write!(f, "Invalid {field} token: {token:?}")
            }
            Self::InvalidRange { field, token } => {
                write!(f, "Invalid {field} range: {token:?}")
            }
            Self::InvalidStep { field, token } => {
                write!(f, "Invalid {field} step: {token:?}")
            }
            Self::OutOfRange {
                field,
                value,
                min,
                max,
            } => {
                write!(f, "Value {value} out of range for {field} ({min}..={max})")
            }
            Self::InvalidTimezone { tz } => write!(f, "Invalid timezone: {tz:?}"),
            Self::OutOfTimespan => write!(f, "Out of the timespan range"),
            Self::NoMatchingDate => write!(f, "No matching date found within search horizon"),
            Self::InvalidInput(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for CronError {}
