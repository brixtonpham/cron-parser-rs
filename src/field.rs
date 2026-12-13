#![forbid(unsafe_code)]

use crate::error::CronError;

pub const MAX_EXPR_LEN: usize = 4096;
pub const MAX_ATOMS_PER_FIELD: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    Second,
    Minute,
    Hour,
    DayOfMonth,
    Month,
    DayOfWeek,
}

impl FieldKind {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Second => "second",
            Self::Minute => "minute",
            Self::Hour => "hour",
            Self::DayOfMonth => "dayOfMonth",
            Self::Month => "month",
            Self::DayOfWeek => "dayOfWeek",
        }
    }

    pub const fn bounds(self) -> (u8, u8) {
        match self {
            Self::Second | Self::Minute => (0, 59),
            Self::Hour => (0, 23),
            Self::DayOfMonth => (1, 31),
            Self::Month => (1, 12),
            Self::DayOfWeek => (0, 6),
        }
    }

    /// Upper bound for Jenkins `H` hash range (day-of-month hashes in 1..=28 so every month has it).
    pub const fn hash_max(self) -> u8 {
        match self {
            Self::DayOfMonth => 28,
            _ => self.bounds().1,
        }
    }

    pub const fn index(self) -> u64 {
        match self {
            Self::Second => 0,
            Self::Minute => 1,
            Self::Hour => 2,
            Self::DayOfMonth => 3,
            Self::Month => 4,
            Self::DayOfWeek => 5,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldSpec {
    pub kind: FieldKind,
    /// Bitmask of matched values (`1u64 << v`). For DayOfWeek, Sunday is bit 0 (7 normalized to 0).
    pub mask: u64,
    pub is_wildcard: bool,
    pub has_question_mark: bool,
    /// `L` in day-of-month (last day of month).
    pub has_last_dom: bool,
    /// `LW` in day-of-month (last weekday of month).
    pub has_last_weekday: bool,
    /// `nW` in day-of-month (nearest weekday to day `n`), stored as bitmask `1u64 << n`.
    pub nearest_weekdays_mask: u64,
    /// `dL` in day-of-week (last weekday `d` of month), stored as bitmask `1u8 << d`.
    pub last_dow_mask: u8,
    /// `d#n` in day-of-week (nth weekday `d` of month, `n` in `1..=5`).
    pub nth_dows: Vec<(u8, u8)>,
}

impl FieldSpec {
    pub fn full_wildcard(kind: FieldKind) -> Self {
        let (min, max) = kind.bounds();
        let mut mask = 0u64;
        for v in min..=max {
            mask |= 1u64 << v;
        }
        Self {
            kind,
            mask,
            is_wildcard: true,
            has_question_mark: false,
            has_last_dom: false,
            has_last_weekday: false,
            nearest_weekdays_mask: 0,
            last_dow_mask: 0,
            nth_dows: Vec::new(),
        }
    }

    pub fn single(kind: FieldKind, val: u8) -> Self {
        Self {
            kind,
            mask: 1u64 << val,
            is_wildcard: false,
            has_question_mark: false,
            has_last_dom: false,
            has_last_weekday: false,
            nearest_weekdays_mask: 0,
            last_dow_mask: 0,
            nth_dows: Vec::new(),
        }
    }

    pub fn values(&self) -> Vec<u8> {
        let (min, max) = self.kind.bounds();
        let mut out = Vec::new();
        for v in min..=max {
            if (self.mask & (1u64 << v)) != 0 {
                out.push(v);
            }
        }
        out
    }

    pub fn next_at_or_after(&self, val: u8) -> Option<u8> {
        if val >= 64 {
            return None;
        }
        let shifted = self.mask >> val;
        if shifted == 0 {
            None
        } else {
            Some(val + shifted.trailing_zeros() as u8)
        }
    }

    pub fn prev_at_or_before(&self, val: u8) -> Option<u8> {
        if val >= 64 {
            return None;
        }
        let low_mask = if val == 63 {
            u64::MAX
        } else {
            (1u64 << (val + 1)) - 1
        };
        let masked = self.mask & low_mask;
        if masked == 0 {
            None
        } else {
            Some(63 - masked.leading_zeros() as u8)
        }
    }

    pub fn min_value(&self) -> Option<u8> {
        if self.mask == 0 {
            None
        } else {
            Some(self.mask.trailing_zeros() as u8)
        }
    }

    pub fn max_value(&self) -> Option<u8> {
        if self.mask == 0 {
            None
        } else {
            Some(63 - self.mask.leading_zeros() as u8)
        }
    }

    pub fn stringify(&self) -> String {
        if self.has_question_mark {
            return "?".to_string();
        }
        let (min, max) = self.kind.bounds();
        let full_mask = range_mask(min, max);
        let has_special = self.has_last_dom
            || self.has_last_weekday
            || self.nearest_weekdays_mask != 0
            || self.last_dow_mask != 0
            || !self.nth_dows.is_empty();

        if !has_special && self.mask == full_mask {
            return "*".to_string();
        }

        let mut parts: Vec<String> = Vec::new();
        let vals = self.values();
        if !vals.is_empty() {
            // Check if uniform step starting at min covering full range
            if vals.len() >= 2 && vals[0] == min {
                let step = vals[1] - vals[0];
                if step > 1 {
                    let expected: Vec<u8> = (min..=max).step_by(step as usize).collect();
                    if expected == vals {
                        parts.push(format!("*/{step}"));
                    }
                }
            }
            if parts.is_empty() {
                // Group contiguous runs
                let mut i = 0;
                while i < vals.len() {
                    let start = vals[i];
                    let mut end = start;
                    while i + 1 < vals.len() && vals[i + 1] == end + 1 {
                        i += 1;
                        end = vals[i];
                    }
                    if end == start {
                        parts.push(start.to_string());
                    } else if end == start + 1 {
                        parts.push(start.to_string());
                        parts.push(end.to_string());
                    } else {
                        parts.push(format!("{start}-{end}"));
                    }
                    i += 1;
                }
            }
        }
        if self.has_last_dom {
            parts.push("L".to_string());
        }
        if self.has_last_weekday {
            parts.push("LW".to_string());
        }
        for d in 1u8..=31 {
            if (self.nearest_weekdays_mask & (1u64 << d)) != 0 {
                parts.push(format!("{d}W"));
            }
        }
        for d in 0u8..=6 {
            if (self.last_dow_mask & (1u8 << d)) != 0 {
                parts.push(format!("{d}L"));
            }
        }
        for &(d, n) in &self.nth_dows {
            parts.push(format!("{d}#{n}"));
        }
        if parts.is_empty() {
            "*".to_string()
        } else {
            parts.join(",")
        }
    }
}

fn range_mask(min: u8, max: u8) -> u64 {
    let mut m = 0u64;
    for v in min..=max {
        m |= 1u64 << v;
    }
    m
}

/// Deterministic FNV-1a 64-bit hash for Jenkins `H` token resolution.
fn hash_seed_u64(seed: &str, field_idx: u64) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325 ^ field_idx.wrapping_mul(0x9e3779b97f4a7c15);
    for &b in seed.as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Strictly parse an unsigned integer consisting solely of ASCII digits.
/// Rejects fractional numbers (`0.5`), scientific notation (`1e5`), signs, and overflow.
fn parse_strict_u32(s: &str) -> Option<u32> {
    if s.is_empty() || s.len() > 10 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<u32>().ok()
}

fn parse_month_alias(s: &str) -> Option<u8> {
    match s.to_ascii_uppercase().as_str() {
        "JAN" => Some(1),
        "FEB" => Some(2),
        "MAR" => Some(3),
        "APR" => Some(4),
        "MAY" => Some(5),
        "JUN" => Some(6),
        "JUL" => Some(7),
        "AUG" => Some(8),
        "SEP" => Some(9),
        "OCT" => Some(10),
        "NOV" => Some(11),
        "DEC" => Some(12),
        _ => None,
    }
}

fn parse_dow_alias(s: &str) -> Option<u8> {
    match s.to_ascii_uppercase().as_str() {
        "SUN" => Some(0),
        "MON" => Some(1),
        "TUE" => Some(2),
        "WED" => Some(3),
        "THU" => Some(4),
        "FRI" => Some(5),
        "SAT" => Some(6),
        _ => None,
    }
}

fn parse_atom_value(kind: FieldKind, s: &str) -> Result<u8, CronError> {
    let (min, max) = kind.bounds();
    if kind == FieldKind::Month {
        if let Some(m) = parse_month_alias(s) {
            return Ok(m);
        }
    } else if kind == FieldKind::DayOfWeek {
        if let Some(d) = parse_dow_alias(s) {
            return Ok(d);
        }
    }
    let v = parse_strict_u32(s).ok_or_else(|| CronError::InvalidToken {
        field: kind.name(),
        token: s.to_string(),
    })?;
    if kind == FieldKind::DayOfWeek && v == 7 {
        return Ok(7); // Caller normalizes 7 -> 0 after range checks
    }
    if v < u32::from(min) || v > u32::from(max) {
        return Err(CronError::OutOfRange {
            field: kind.name(),
            value: v,
            min: u32::from(min),
            max: u32::from(max),
        });
    }
    Ok(v as u8)
}

/// Parse a strict positive integer step within `1..=max_step`.
/// Kills CVE-2026-137058 (unbounded H/<step> heap exhaustion) and the Nov 2026
/// fractional-step infinite hang (`H/0.1`, `*/0.5`).
fn parse_strict_step(kind: FieldKind, step_str: &str, max_step: u32) -> Result<u8, CronError> {
    let step = parse_strict_u32(step_str).ok_or_else(|| CronError::InvalidStep {
        field: kind.name(),
        token: step_str.to_string(),
    })?;
    if step == 0 || step > max_step {
        return Err(CronError::InvalidStep {
            field: kind.name(),
            token: step_str.to_string(),
        });
    }
    Ok(step as u8)
}

pub fn parse_field(kind: FieldKind, raw: &str, hash_seed: &str) -> Result<FieldSpec, CronError> {
    if raw.is_empty() {
        return Err(CronError::InvalidToken {
            field: kind.name(),
            token: raw.to_string(),
        });
    }

    let (min, max) = kind.bounds();
    let max_span = u32::from(max - min + 1);

    if raw == "*" {
        return Ok(FieldSpec::full_wildcard(kind));
    }

    if raw == "?" {
        if kind != FieldKind::DayOfMonth && kind != FieldKind::DayOfWeek {
            return Err(CronError::InvalidToken {
                field: kind.name(),
                token: raw.to_string(),
            });
        }
        let mut spec = FieldSpec::full_wildcard(kind);
        spec.has_question_mark = true;
        return Ok(spec);
    }

    let mut spec = FieldSpec {
        kind,
        mask: 0,
        is_wildcard: false,
        has_question_mark: false,
        has_last_dom: false,
        has_last_weekday: false,
        nearest_weekdays_mask: 0,
        last_dow_mask: 0,
        nth_dows: Vec::new(),
    };

    let mut atom_count = 0usize;
    for atom in raw.split(',') {
        atom_count += 1;
        if atom_count > MAX_ATOMS_PER_FIELD {
            return Err(CronError::TooManyAtoms {
                field: kind.name(),
                max: MAX_ATOMS_PER_FIELD,
            });
        }
        if atom.is_empty() {
            return Err(CronError::InvalidToken {
                field: kind.name(),
                token: raw.to_string(),
            });
        }

        // Check for '/' step syntax (must have at most one '/')
        let (base, step_opt) = match atom.split_once('/') {
            Some((b, s)) => {
                if s.contains('/') || b.is_empty() || s.is_empty() {
                    return Err(CronError::InvalidStep {
                        field: kind.name(),
                        token: atom.to_string(),
                    });
                }
                (b, Some(s))
            }
            None => (atom, None),
        };

        let upper_base = base.to_ascii_uppercase();

        // Jenkins Hash `H`, `H/step`, `H(a-b)`, `H(a-b)/step`
        if upper_base == "H" || upper_base.starts_with("H(") {
            let (h_min, h_max) = if upper_base == "H" {
                (min, kind.hash_max())
            } else if upper_base.ends_with(')') {
                let inner = &base[2..base.len() - 1];
                let (a_str, b_str) =
                    inner
                        .split_once('-')
                        .ok_or_else(|| CronError::InvalidRange {
                            field: kind.name(),
                            token: atom.to_string(),
                        })?;
                let a = parse_atom_value(kind, a_str)?;
                let b = parse_atom_value(kind, b_str)?;
                let upper_bound = if kind == FieldKind::DayOfWeek { 7 } else { max };
                if a > b || a < min || b > upper_bound {
                    return Err(CronError::InvalidRange {
                        field: kind.name(),
                        token: atom.to_string(),
                    });
                }
                (a, b)
            } else {
                return Err(CronError::InvalidToken {
                    field: kind.name(),
                    token: atom.to_string(),
                });
            };

            let span = u32::from(h_max - h_min + 1);
            let h = hash_seed_u64(hash_seed, kind.index());
            if let Some(step_str) = step_opt {
                // Strictly bounded: step in 1..=span (kills CVE-2026-137058, Oct 11 & Nov 16 CVEs)
                let step = parse_strict_step(kind, step_str, span)?;
                let offset = (h % u64::from(step)) as u8;
                let mut v = h_min.saturating_add(offset);
                while v <= h_max {
                    let bit = if kind == FieldKind::DayOfWeek && v == 7 {
                        0
                    } else {
                        v
                    };
                    spec.mask |= 1u64 << bit;
                    match v.checked_add(step) {
                        Some(next) if next > v => v = next,
                        _ => break,
                    }
                }
            } else {
                let v = h_min + (h % u64::from(span)) as u8;
                let bit = if kind == FieldKind::DayOfWeek && v == 7 {
                    0
                } else {
                    v
                };
                spec.mask |= 1u64 << bit;
            }
            continue;
        }

        // Special DayOfMonth tokens: L, LW, nW
        if kind == FieldKind::DayOfMonth {
            if upper_base == "L" && step_opt.is_none() {
                spec.has_last_dom = true;
                continue;
            }
            if upper_base == "LW" && step_opt.is_none() {
                spec.has_last_weekday = true;
                continue;
            }
            if upper_base.ends_with('W') && step_opt.is_none() && base.len() >= 2 {
                let num_str = &base[..base.len() - 1];
                let d = parse_atom_value(kind, num_str)?;
                spec.nearest_weekdays_mask |= 1u64 << d;
                continue;
            }
        }

        // Special DayOfWeek tokens: dL, d#n
        if kind == FieldKind::DayOfWeek && step_opt.is_none() {
            if upper_base.ends_with('L') && base.len() >= 2 {
                let d_str = &base[..base.len() - 1];
                let mut d = parse_atom_value(kind, d_str)?;
                if d == 7 {
                    d = 0;
                }
                spec.last_dow_mask |= 1u8 << d;
                continue;
            }
            if let Some((d_str, n_str)) = base.split_once('#') {
                let mut d = parse_atom_value(kind, d_str)?;
                if d == 7 {
                    d = 0;
                }
                let n = parse_strict_u32(n_str).ok_or_else(|| CronError::InvalidToken {
                    field: kind.name(),
                    token: atom.to_string(),
                })?;
                if !(1..=5).contains(&n) {
                    return Err(CronError::OutOfRange {
                        field: kind.name(),
                        value: n,
                        min: 1,
                        max: 5,
                    });
                }
                if !spec.nth_dows.contains(&(d, n as u8)) {
                    spec.nth_dows.push((d, n as u8));
                }
                continue;
            }
        }

        // Standard wildcard, range, or single value with optional step
        let (start, end) = if base == "*" {
            (min, max)
        } else if let Some((a_str, b_str)) = base.split_once('-') {
            if b_str.contains('-') {
                return Err(CronError::InvalidRange {
                    field: kind.name(),
                    token: atom.to_string(),
                });
            }
            let a = parse_atom_value(kind, a_str)?;
            let b = parse_atom_value(kind, b_str)?;
            // For DayOfWeek: 7 means Sunday at the end of a range (e.g. 5-7 -> 5, 6, 0).
            if kind == FieldKind::DayOfWeek && b == 7 {
                if a > 7 {
                    return Err(CronError::InvalidRange {
                        field: kind.name(),
                        token: atom.to_string(),
                    });
                }
                (a, 7)
            } else {
                if a > b {
                    return Err(CronError::InvalidRange {
                        field: kind.name(),
                        token: atom.to_string(),
                    });
                }
                (a, b)
            }
        } else {
            let v = parse_atom_value(kind, base)?;
            if kind == FieldKind::DayOfWeek && v == 7 {
                // `7` or `7/step` on DayOfWeek resolves to Sunday only (matches cron-parser v5).
                (7, 7)
            } else if step_opt.is_some() {
                // `5/15` means `5..=max` step 15 (standard cron-parser behavior)
                (v, max)
            } else {
                (v, v)
            }
        };

        let step = if let Some(step_str) = step_opt {
            parse_strict_step(kind, step_str, max_span)?
        } else {
            1
        };

        let mut v = start;
        while v <= end {
            let bit = if kind == FieldKind::DayOfWeek && v == 7 {
                0
            } else {
                v
            };
            spec.mask |= 1u64 << bit;
            match v.checked_add(step) {
                Some(next) if next > v => v = next,
                _ => break,
            }
        }
    }

    if spec.mask == 0
        && !spec.has_last_dom
        && !spec.has_last_weekday
        && spec.nearest_weekdays_mask == 0
        && spec.last_dow_mask == 0
        && spec.nth_dows.is_empty()
    {
        return Err(CronError::InvalidToken {
            field: kind.name(),
            token: raw.to_string(),
        });
    }

    Ok(spec)
}
