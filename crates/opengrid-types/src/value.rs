use std::fmt;

use crate::{DataType, ValueError};

// ---------------------------------------------------------------------------
// Civil-calendar helpers (Howard Hinnant's algorithms), no external date crate.
// ---------------------------------------------------------------------------

fn is_leap_year(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Days since 1970-01-01 for a civil date.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400; // [0, 399]
    let day_of_year =
        (153 * (if month > 2 { month - 3 } else { month + 9 }) as i64 + 2) / 5 + day as i64 - 1; // [0, 365]
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year; // [0, 146096]
    era * 146097 + day_of_era - 719468
}

/// Civil `(year, month, day)` for a day count since 1970-01-01.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let day_of_era = z - era * 146097; // [0, 146096]
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146096) / 365; // [0, 399]
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100); // [0, 365]
    let month_prime = (5 * day_of_year + 2) / 153; // [0, 11]
    let day = (day_of_year - (153 * month_prime + 2) / 5 + 1) as u32; // [1, 31]
    let month = (if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    }) as u32; // [1, 12]
    let year = if month <= 2 { year + 1 } else { year };
    (year, month, day)
}

// ---------------------------------------------------------------------------
// Decimal
// ---------------------------------------------------------------------------

/// Exact fixed-point number: `value * 10^(-scale)`, backed by `i128`.
///
/// The scale is unsigned, so a negative scale cannot be represented (point 03).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Decimal {
    value: i128,
    scale: u8,
}

impl Decimal {
    /// Wraps a coefficient and its scale.
    pub fn new(value: i128, scale: u8) -> Self {
        Self { value, scale }
    }

    /// The `i128` coefficient.
    pub fn value(&self) -> i128 {
        self.value
    }

    /// Digits after the decimal point.
    pub fn scale(&self) -> u8 {
        self.scale
    }

    /// Number of decimal digits in the coefficient (at least 1).
    pub fn digit_count(&self) -> u32 {
        let magnitude = self.value.unsigned_abs();
        let mut digits = 1;
        let mut rest = magnitude;
        while rest >= 10 {
            rest /= 10;
            digits += 1;
        }
        digits
    }

    /// Returns the value at `target_scale`, or `None` when that would lose digits.
    fn rescale(&self, target_scale: u8) -> Option<Self> {
        match target_scale.cmp(&self.scale) {
            std::cmp::Ordering::Equal => Some(*self),
            std::cmp::Ordering::Less => {
                let factor = pow10((self.scale - target_scale) as u32)?;
                if self.value % factor != 0 {
                    return None;
                }
                Some(Self::new(self.value / factor, target_scale))
            }
            std::cmp::Ordering::Greater => {
                let factor = pow10((target_scale - self.scale) as u32)?;
                Some(Self::new(self.value.checked_mul(factor)?, target_scale))
            }
        }
    }
}

fn pow10(exponent: u32) -> Option<i128> {
    let mut result: i128 = 1;
    for _ in 0..exponent {
        result = result.checked_mul(10)?;
    }
    Some(result)
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let magnitude = self.value.unsigned_abs().to_string();
        let scale = self.scale as usize;
        if self.value < 0 {
            f.write_str("-")?;
        }
        if scale == 0 {
            f.write_str(&magnitude)
        } else if magnitude.len() <= scale {
            write!(f, "0.{}{}", "0".repeat(scale - magnitude.len()), magnitude)
        } else {
            let split = magnitude.len() - scale;
            write!(f, "{}.{}", &magnitude[..split], &magnitude[split..])
        }
    }
}

/// Parses a plain decimal string (`-?digits[.digits]`) into a [`Decimal`].
fn parse_decimal(s: &str) -> Result<Decimal, ValueError> {
    let (negative, rest) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    let (int_part, frac_part) = match rest.split_once('.') {
        Some((int_part, frac_part)) => (int_part, frac_part),
        None => (rest, ""),
    };
    if !int_part.bytes().all(|b| b.is_ascii_digit())
        || !frac_part.bytes().all(|b| b.is_ascii_digit())
        || (int_part.is_empty() && frac_part.is_empty())
    {
        return Err(ValueError::InvalidDecimal(s.to_owned()));
    }
    let scale =
        u8::try_from(frac_part.len()).map_err(|_| ValueError::InvalidDecimal(s.to_owned()))?;
    // The digits accumulate straight into the i128 — what `i128::parse` of the
    // concatenated digits did, without allocating the concatenation per cell
    // (point 45). An overflow is the same error it was.
    // Up to 18 digits cannot overflow a u64, and a 64-bit multiplication is far cheaper than a
    // checked 128-bit one (issue #429); more digits take the checked loop below.
    if int_part.len() + frac_part.len() <= 18 {
        let magnitude = int_part
            .bytes()
            .chain(frac_part.bytes())
            .fold(0u64, |value, digit| value * 10 + u64::from(digit - b'0'));
        let value = i128::from(magnitude);
        return Ok(Decimal::new(if negative { -value } else { value }, scale));
    }
    let mut magnitude: i128 = 0;
    for digit in int_part.bytes().chain(frac_part.bytes()) {
        magnitude = magnitude
            .checked_mul(10)
            .and_then(|value| value.checked_add(i128::from(digit - b'0')))
            .ok_or_else(|| ValueError::InvalidDecimal(s.to_owned()))?;
    }
    let value = if negative { -magnitude } else { magnitude };
    Ok(Decimal::new(value, scale))
}

/// `10^n` for every `n` a decimal precision can take (0..=38), as `u128`.
const POW10: [u128; 39] = {
    let mut table = [1u128; 39];
    let mut n = 1;
    while n < 39 {
        table[n] = table[n - 1] * 10;
        n += 1;
    }
    table
};

/// Whether a decimal has more digits than `precision` allows — what
/// `digit_count() > precision` says, with one comparison instead of a division
/// per digit (point 45).
fn exceeds_precision(value: &Decimal, precision: u8) -> bool {
    match POW10.get(usize::from(precision)) {
        // `digit_count` is at least 1, so a precision of 0 holds nothing.
        Some(_) if precision == 0 => true,
        Some(limit) => value.value().unsigned_abs() >= *limit,
        None => value.digit_count() > u32::from(precision),
    }
}

// ---------------------------------------------------------------------------
// Date and Timestamp
// ---------------------------------------------------------------------------

/// A calendar date without a time zone, stored as days since 1970-01-01.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    days: i32,
}

impl Date {
    /// A date from its civil year, month and day, if the combination exists.
    pub fn from_ymd(year: i32, month: u32, day: u32) -> Option<Self> {
        if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year as i64, month) {
            return None;
        }
        let days = days_from_civil(year as i64, month, day);
        i32::try_from(days).ok().map(|days| Self { days })
    }

    /// A date from a day count since 1970-01-01.
    pub fn from_days_since_epoch(days: i32) -> Self {
        Self { days }
    }

    /// Days since 1970-01-01 (negative before the epoch).
    pub fn days_since_epoch(&self) -> i32 {
        self.days
    }

    /// The civil `(year, month, day)`.
    pub fn ymd(&self) -> (i32, u32, u32) {
        let (year, month, day) = civil_from_days(self.days as i64);
        (year as i32, month, day)
    }

    /// Parses a strict `YYYY-MM-DD` string.
    pub fn parse(s: &str) -> Result<Self, ValueError> {
        let invalid = || ValueError::InvalidDate(s.to_owned());
        // Bytes, not `&s[4..5]`: a multi-byte character across byte 4 or 7 is
        // not a char boundary, and slicing there panics (issue #209).
        let bytes = s.as_bytes();
        if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' || !s.is_ascii() {
            return Err(invalid());
        }
        let year: i32 = s[0..4].parse().map_err(|_| invalid())?;
        let month: u32 = s[5..7].parse().map_err(|_| invalid())?;
        let day: u32 = s[8..10].parse().map_err(|_| invalid())?;
        Self::from_ymd(year, month, day).ok_or_else(invalid)
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (year, month, day) = self.ymd();
        write!(f, "{year:04}-{month:02}-{day:02}")
    }
}

const MICROS_PER_DAY: i64 = 86_400_000_000;

/// The number of up to nine ASCII digits; `None` if any byte is not one.
fn digits(bytes: &[u8]) -> Option<u32> {
    bytes.iter().try_fold(0u32, |number, byte| {
        byte.is_ascii_digit()
            .then(|| number * 10 + u32::from(byte - b'0'))
    })
}

/// An instant in UTC with microsecond resolution, stored as µs since the epoch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp {
    micros: i64,
}

impl Timestamp {
    /// A timestamp from microseconds since 1970-01-01T00:00:00Z.
    pub fn from_micros(micros: i64) -> Self {
        Self { micros }
    }

    /// Microseconds since 1970-01-01T00:00:00Z.
    pub fn micros(&self) -> i64 {
        self.micros
    }

    /// A timestamp from a civil time in UTC, if the fields are in range.
    pub fn from_ymd_hms(
        year: i32,
        month: u32,
        day: u32,
        hour: u32,
        minute: u32,
        second: u32,
        micro: u32,
    ) -> Option<Self> {
        let date = Date::from_ymd(year, month, day)?;
        if hour > 23 || minute > 59 || second > 59 || micro > 999_999 {
            return None;
        }
        let time = hour as i64 * 3_600_000_000
            + minute as i64 * 60_000_000
            + second as i64 * 1_000_000
            + micro as i64;
        let micros = (date.days_since_epoch() as i64)
            .checked_mul(MICROS_PER_DAY)?
            .checked_add(time)?;
        Some(Self { micros })
    }

    /// The civil date in **UTC** (rule S9 — no time zone is ever applied).
    ///
    /// Floor division, so it is the calendar day before the epoch too.
    pub fn date(&self) -> Date {
        Date::from_days_since_epoch(self.micros.div_euclid(MICROS_PER_DAY) as i32)
    }

    /// `YYYY-MM-DDTHH:MM:SSZ` or with exactly six fraction digits, digits only: `None` for any
    /// other shape or an out-of-range field, which the general reading then judges.
    fn parse_fixed(b: &[u8]) -> Option<Self> {
        let micro = match b.len() {
            20 => 0,
            27 if b[19] == b'.' => digits(&b[20..26])?,
            _ => return None,
        };
        if b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' || b[16] != b':' {
            return None;
        }
        if b[b.len() - 1] != b'Z' {
            return None;
        }
        Self::from_ymd_hms(
            digits(&b[0..4])? as i32,
            digits(&b[5..7])?,
            digits(&b[8..10])?,
            digits(&b[11..13])?,
            digits(&b[14..16])?,
            digits(&b[17..19])?,
            micro,
        )
    }

    /// Parses a strict `YYYY-MM-DDTHH:MM:SS[.ffffff]Z` string.
    pub fn parse(s: &str) -> Result<Self, ValueError> {
        // The spelling nearly every file has, read by position (issue #429); anything else —
        // and anything out of range — is read, and refused, by the general reading below.
        if let Some(timestamp) = Self::parse_fixed(s.as_bytes()) {
            return Ok(timestamp);
        }
        Self::parse_general(s)
    }

    fn parse_general(s: &str) -> Result<Self, ValueError> {
        let invalid = || ValueError::InvalidTimestamp(s.to_owned());
        let (date_part, rest) = s.split_once('T').ok_or_else(invalid)?;
        let time_part = rest.strip_suffix('Z').ok_or_else(invalid)?;
        let date = Date::parse(date_part).map_err(|_| invalid())?;
        let (hms, frac) = match time_part.split_once('.') {
            Some((hms, frac)) => (hms, frac),
            None => (time_part, ""),
        };
        if frac.len() > 6 || !frac.bytes().all(|b| b.is_ascii_digit()) {
            return Err(invalid());
        }
        let mut fields = hms.split(':');
        let mut number = || -> Result<u32, ValueError> {
            let raw = fields.next().ok_or_else(invalid)?;
            if raw.is_empty() || raw.len() > 2 || !raw.bytes().all(|b| b.is_ascii_digit()) {
                return Err(invalid());
            }
            raw.parse::<u32>().map_err(|_| invalid())
        };
        let hour = number()?;
        let minute = number()?;
        let second = number()?;
        if fields.next().is_some() {
            return Err(invalid());
        }
        // Up to six digits, padded on the right to microseconds — what parsing
        // `format!("{frac:0<6}")` did, without the string (point 45).
        let micro: u32 = frac
            .bytes()
            .chain(std::iter::repeat(b'0'))
            .take(6)
            .fold(0, |micro, digit| micro * 10 + u32::from(digit - b'0'));
        if hour > 23 || minute > 59 || second > 59 {
            return Err(invalid());
        }
        let time = i64::from(hour) * 3_600_000_000
            + i64::from(minute) * 60_000_000
            + i64::from(second) * 1_000_000
            + i64::from(micro);
        let micros = (date.days_since_epoch() as i64)
            .checked_mul(MICROS_PER_DAY)
            .and_then(|base| base.checked_add(time))
            .ok_or_else(invalid)?;
        Ok(Self { micros })
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let days = self.micros.div_euclid(MICROS_PER_DAY);
        let rem = self.micros.rem_euclid(MICROS_PER_DAY);
        let (year, month, day) = civil_from_days(days);
        let hour = rem / 3_600_000_000;
        let minute = (rem / 60_000_000) % 60;
        let second = (rem / 1_000_000) % 60;
        let micro = rem % 1_000_000;
        write!(
            f,
            "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}"
        )?;
        if micro != 0 {
            write!(f, ".{micro:06}")?;
        }
        f.write_str("Z")
    }
}

// ---------------------------------------------------------------------------
// Value
// ---------------------------------------------------------------------------

/// A single typed cell value: `Null` plus exactly one variant per [`DataType`].
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int64(i64),
    Float64(f64),
    Decimal(Decimal),
    Utf8(String),
    Date(Date),
    Timestamp(Timestamp),
    /// The elements of a list column (issue #185): all of its element type,
    /// none of them NULL, in the order given.
    List(Vec<Value>),
}

impl Value {
    /// Reads a value of the given column type from its string spelling in the
    /// wire format (E13): a decimal (S8: rescaled, never rounded), a date, a UTC
    /// timestamp (S9), one of the non-finite floats, or a string.
    ///
    /// This **is** the string branch of [`Value::from_json_typed`] — a JSON
    /// string and a CSV cell go through the same code, so the two formats cannot
    /// drift apart (plan point 45). It exists separately so that a caller holding
    /// a `&str` does not have to wrap it in a JSON value first.
    pub fn from_wire_str(text: &str, data_type: &DataType) -> Result<Self, ValueError> {
        match data_type {
            DataType::Utf8 => Ok(Value::Utf8(text.to_owned())),
            // A CSV cell holds a list as the JSON array it is on the wire.
            DataType::ListUtf8 | DataType::ListInt64 => {
                let json =
                    opengrid_json::Json::parse(text).map_err(|_| ValueError::TypeMismatch {
                        expected: *data_type,
                        found: "string",
                    })?;
                Value::from_json_typed(&json, data_type)
            }
            _ => coerce_str(text, data_type),
        }
    }

    /// The value as text in the wire notation, `None` for NULL: what a CSV
    /// cell holds and what a text parameter sends. A float is the shortest
    /// text that reads back to the same number, and `NaN`, `Infinity` and
    /// `-Infinity` are spelled as the wire spells them (E13); a decimal is
    /// exact (S8), a timestamp ISO-8601 in UTC (S9), a list the JSON array it
    /// is on the wire. [`Value::from_wire_str`] reads every string spelling
    /// back.
    pub fn to_wire_string(&self) -> Option<String> {
        Some(match self {
            Value::Null => return None,
            Value::Bool(flag) => flag.to_string(),
            Value::Int64(number) => number.to_string(),
            Value::Float64(number) => match non_finite_name(*number) {
                Some(name) => name.to_owned(),
                None => opengrid_json::write_f64(*number),
            },
            Value::Decimal(decimal) => decimal.to_string(),
            Value::Utf8(text) => text.clone(),
            Value::Date(date) => date.to_string(),
            Value::Timestamp(timestamp) => timestamp.to_string(),
            Value::List(_) => opengrid_json::ToJson::to_json(self).to_string(),
        })
    }
}

/// The JSON shapes a typed value can be read from.
pub(crate) enum Raw {
    Null,
    Bool(bool),
    Int(i64),
    UInt(u64),
    Float(f64),
    Str(String),
}

impl Raw {
    fn kind(&self) -> &'static str {
        match self {
            Raw::Null => "null",
            Raw::Bool(_) => "bool",
            Raw::Int(_) | Raw::UInt(_) => "integer",
            Raw::Float(_) => "number",
            Raw::Str(_) => "string",
        }
    }
}

/// The JSON notation for a non-finite `Float64`.
///
/// JSON has no `NaN` and no infinities, so a `serialize_f64` would silently emit
/// `null` and turn a NaN into a NULL — a different value with different semantics
/// (rule S1 vs S7). Non-finite floats therefore travel as strings, in both
/// directions (`docs/protocol.md`).
pub(crate) fn non_finite_name(value: f64) -> Option<&'static str> {
    if value.is_nan() {
        Some("NaN")
    } else if value == f64::INFINITY {
        Some("Infinity")
    } else if value == f64::NEG_INFINITY {
        Some("-Infinity")
    } else {
        None
    }
}

/// The inverse of [`non_finite_name`]. `None` for any other string, so a typo in a
/// query literal stays a type mismatch.
fn parse_non_finite(name: &str) -> Option<f64> {
    match name {
        "NaN" => Some(f64::NAN),
        "Infinity" => Some(f64::INFINITY),
        "-Infinity" => Some(f64::NEG_INFINITY),
        _ => None,
    }
}

pub(crate) fn coerce(raw: Raw, data_type: &DataType) -> Result<Value, ValueError> {
    let mismatch = |found: &'static str| ValueError::TypeMismatch {
        expected: *data_type,
        found,
    };
    match (raw, data_type) {
        (Raw::Null, _) => Ok(Value::Null),
        (Raw::Bool(b), DataType::Bool) => Ok(Value::Bool(b)),
        (Raw::Int(i), DataType::Int64) => Ok(Value::Int64(i)),
        (Raw::UInt(u), DataType::Int64) => i64::try_from(u)
            .map(Value::Int64)
            .map_err(|_| mismatch("integer")),
        // Rule S8: an integer compares with a decimal; a float does not.
        (Raw::Int(i), DataType::Decimal { precision, scale }) => {
            fit_decimal(Decimal::new(i128::from(i), 0), *precision, *scale)
        }
        (Raw::UInt(u), DataType::Decimal { precision, scale }) => {
            fit_decimal(Decimal::new(i128::from(u), 0), *precision, *scale)
        }
        (Raw::Float(f), DataType::Float64) => Ok(Value::Float64(f)),
        (Raw::Int(i), DataType::Float64) => Ok(Value::Float64(i as f64)),
        (Raw::UInt(u), DataType::Float64) => Ok(Value::Float64(u as f64)),
        // The owned string moves into the value; every other string goes
        // through the one parser both formats share.
        (Raw::Str(s), DataType::Utf8) => Ok(Value::Utf8(s)),
        (Raw::Str(s), _) => coerce_str(&s, data_type),
        (other, _) => Err(mismatch(other.kind())),
    }
}

/// A parsed decimal at the column's scale, or `DecimalOutOfRange` when it does
/// not fit the scale exactly or the precision.
fn fit_decimal(parsed: Decimal, precision: u8, scale: u8) -> Result<Value, ValueError> {
    let out_of_range = ValueError::DecimalOutOfRange { precision, scale };
    let rescaled = parsed.rescale(scale).ok_or(out_of_range.clone())?;
    if exceeds_precision(&rescaled, precision) {
        return Err(out_of_range);
    }
    Ok(Value::Decimal(rescaled))
}

/// The string spellings of every non-string type: what [`coerce`] does with a
/// JSON string, and what [`Value::from_wire_str`] does with a CSV cell.
fn coerce_str(s: &str, data_type: &DataType) -> Result<Value, ValueError> {
    match data_type {
        DataType::Float64 => {
            parse_non_finite(s)
                .map(Value::Float64)
                .ok_or(ValueError::TypeMismatch {
                    expected: *data_type,
                    found: "string",
                })
        }
        DataType::Utf8 => Ok(Value::Utf8(s.to_owned())),
        DataType::Decimal { precision, scale } => {
            fit_decimal(parse_decimal(s)?, *precision, *scale)
        }
        DataType::Date => Ok(Value::Date(Date::parse(s)?)),
        DataType::Timestamp => Ok(Value::Timestamp(Timestamp::parse(s)?)),
        // A JSON string is not a list; a CSV cell is read by `from_wire_str`.
        DataType::Bool | DataType::Int64 | DataType::ListUtf8 | DataType::ListInt64 => {
            Err(ValueError::TypeMismatch {
                expected: *data_type,
                found: "string",
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wire_string_reads_back() {
        let cases = [
            (Value::Float64(f64::INFINITY), DataType::Float64, "Infinity"),
            (
                Value::Float64(f64::NEG_INFINITY),
                DataType::Float64,
                "-Infinity",
            ),
            (
                Value::Decimal(Decimal::new(1250, 2)),
                DataType::Decimal {
                    precision: 12,
                    scale: 2,
                },
                "12.50",
            ),
            (
                Value::Date(Date::parse("2026-01-31").unwrap()),
                DataType::Date,
                "2026-01-31",
            ),
            (
                Value::List(vec![Value::Utf8("a, b".to_owned())]),
                DataType::ListUtf8,
                "[\"a, b\"]",
            ),
        ];
        for (value, data_type, text) in cases {
            assert_eq!(value.to_wire_string().as_deref(), Some(text));
            assert_eq!(Value::from_wire_str(text, &data_type).unwrap(), value);
        }
        assert_eq!(Value::Null.to_wire_string(), None);
        assert_eq!(
            Value::Float64(f64::NAN).to_wire_string().as_deref(),
            Some("NaN")
        );
        // The shortest text that reads back, as JSON writes it.
        assert_eq!(Value::Float64(0.1).to_wire_string().as_deref(), Some("0.1"));
        assert_eq!(
            Value::Float64(1e16).to_wire_string().as_deref(),
            Some("1e+16")
        );
    }

    /// Issue #429: the by-position reading of a timestamp gives what the general reading gives
    /// — the same instant, or a refusal — for valid text, every one-byte change of it, and noise.
    #[test]
    fn the_fixed_timestamp_reading_is_the_general_one() {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move |bound: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % bound
        };
        let alphabet = b"0123456789-:.TZz +/ae\xc3";
        let mut checked = 0;
        for _ in 0..200_000 {
            let fraction = match next(3) {
                0 => String::new(),
                1 => format!(".{:06}", next(1_000_000)),
                _ => format!(".{}", next(1000)),
            };
            let valid = format!(
                "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}{fraction}Z",
                next(10_000),
                1 + next(13),
                1 + next(32),
                next(25),
                next(61),
                next(61)
            );
            let mut bytes = valid.clone().into_bytes();
            let mut candidates = vec![valid];
            for _ in 0..3 {
                let at = next(bytes.len() as u64) as usize;
                bytes[at] = alphabet[next(alphabet.len() as u64) as usize];
                if let Ok(text) = String::from_utf8(bytes.clone()) {
                    candidates.push(text);
                }
            }
            for text in candidates {
                assert_eq!(
                    Timestamp::parse(&text),
                    Timestamp::parse_general(&text),
                    "{text:?}"
                );
                checked += 1;
            }
        }
        assert!(checked > 700_000);
        // The shapes the by-position reading takes, and one it must refuse.
        assert!(Timestamp::parse_fixed(b"2026-03-05T12:00:00Z").is_some());
        assert!(Timestamp::parse_fixed(b"2026-03-05T12:00:00.250000Z").is_some());
        assert!(Timestamp::parse_fixed(b"2026-03-05T12:00:00.25Z").is_none());
        assert!(Timestamp::parse_fixed(b"2026-02-30T12:00:00Z").is_none());
        assert!(Timestamp::parse_fixed(b"+026-03-05T12:00:00Z").is_none());
    }

    /// Issue #209: text from a filter literal, a CSV cell or the wire is not
    /// ASCII, and the parsers answer with an error for it instead of slicing
    /// through a character. A two-byte character is put at every position of a
    /// ten-byte string, so each slice boundary the parser touches is hit.
    #[test]
    fn a_date_or_timestamp_with_non_ascii_text_is_an_error_not_a_panic() {
        for at in 0..=8 {
            let mut text = "2024-01-15".to_owned();
            text.replace_range(at..at + 2, "ä");
            assert_eq!(text.len(), 10, "ä is two bytes: still ten bytes long");
            assert!(Date::parse(&text).is_err(), "{text:?}");
            assert!(Timestamp::parse(&format!("{text}T00:00:00Z")).is_err());
        }
        assert!(Date::parse("abcä-01-0").is_err());
        assert!(Timestamp::parse("2024-01-15T0ä:00:00Z").is_err());
        assert!(Date::parse("2024-01-15").is_ok());
    }

    /// Issue #429: the 64-bit reading of a short decimal gives what the checked 128-bit reading
    /// gives, for every length across the switch between them.
    #[test]
    fn a_short_decimal_reads_as_the_checked_reading_does() {
        let reference = |negative: bool, int: &str, frac: &str| {
            let mut magnitude: i128 = 0;
            for digit in int.bytes().chain(frac.bytes()) {
                magnitude = magnitude * 10 + i128::from(digit - b'0');
            }
            Decimal::new(
                if negative { -magnitude } else { magnitude },
                frac.len() as u8,
            )
        };
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut next = move |bound: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % bound
        };
        for _ in 0..100_000 {
            let digits = |count: u64, next: &mut dyn FnMut(u64) -> u64| -> String {
                (0..count)
                    .map(|_| {
                        if next(4) == 0 {
                            '9'
                        } else {
                            char::from(b'0' + next(10) as u8)
                        }
                    })
                    .collect()
            };
            let (a, b) = (next(20), next(20));
            let int = digits(a, &mut next);
            let frac = digits(b, &mut next);
            if int.is_empty() && frac.is_empty() {
                continue;
            }
            let negative = next(2) == 0;
            let text = format!(
                "{}{int}{}{frac}",
                if negative { "-" } else { "" },
                if next(3) == 0 && frac.is_empty() {
                    ""
                } else {
                    "."
                }
            );
            let (int_part, frac_part) = text
                .trim_start_matches('-')
                .split_once('.')
                .unwrap_or((text.trim_start_matches('-'), ""));
            assert_eq!(
                parse_decimal(&text),
                Ok(reference(negative, int_part, frac_part)),
                "{text:?}"
            );
        }
    }

    /// The parsers of point 45 read digits without building a string; these are
    /// the edges where that could differ from parsing the concatenation.
    #[test]
    fn decimal_and_fraction_parsing_keep_their_edges() {
        let decimal = |text: &str, precision, scale| {
            Value::from_wire_str(text, &DataType::decimal(precision, scale).unwrap())
        };
        assert_eq!(
            decimal("+0001.50", 12, 2),
            Ok(Value::Decimal(Decimal::new(150, 2)))
        );
        assert_eq!(decimal("-0", 12, 2), Ok(Value::Decimal(Decimal::new(0, 2))));
        assert_eq!(
            decimal(".5", 12, 2),
            Ok(Value::Decimal(Decimal::new(50, 2)))
        );
        assert_eq!(
            decimal("5.", 12, 2),
            Ok(Value::Decimal(Decimal::new(500, 2)))
        );
        // The precision boundary: 12 digits fit, 13 do not.
        assert_eq!(
            decimal("9999999999.99", 12, 2),
            Ok(Value::Decimal(Decimal::new(999_999_999_999, 2)))
        );
        assert!(decimal("10000000000.00", 12, 2).is_err());
        assert!(decimal("99999999999999999999999999999999999999", 38, 0).is_ok());
        // Past i128: the same error parsing the concatenation gave.
        assert!(matches!(
            decimal("1701411834604692317316873037158841057280", 38, 0),
            Err(ValueError::InvalidDecimal(_))
        ));
        assert!(decimal("1.2.3", 12, 2).is_err());
        assert!(decimal(".", 12, 2).is_err());

        for (text, micros) in [
            ("1970-01-01T00:00:00Z", 0),
            ("1970-01-01T00:00:00.1Z", 100_000),
            ("1970-01-01T00:00:00.12Z", 120_000),
            ("1970-01-01T00:00:00.000001Z", 1),
            ("1970-01-01T00:00:00.999999Z", 999_999),
        ] {
            assert_eq!(
                Timestamp::parse(text).map(|t| t.micros()),
                Ok(micros),
                "{text}"
            );
        }
        assert!(Timestamp::parse("1970-01-01T00:00:00.1234567Z").is_err());
        assert!(Timestamp::parse("1970-01-01T00:00:00.12aZ").is_err());
    }

    #[test]
    fn decimal_display() {
        assert_eq!(Decimal::new(12345, 2).to_string(), "123.45");
        assert_eq!(Decimal::new(-12345, 2).to_string(), "-123.45");
        assert_eq!(Decimal::new(5, 3).to_string(), "0.005");
        assert_eq!(Decimal::new(0, 0).to_string(), "0");
        assert_eq!(Decimal::new(-5, 0).to_string(), "-5");
        assert_eq!(
            Decimal::new(i128::MAX, 0).to_string(),
            i128::MAX.to_string()
        );
    }

    #[test]
    fn date_rejects_impossible_days() {
        assert!(Date::from_ymd(2024, 2, 29).is_some());
        assert!(Date::from_ymd(2023, 2, 29).is_none());
        assert!(Date::from_ymd(2024, 4, 31).is_none());
        assert!(Date::from_ymd(2024, 13, 1).is_none());
    }

    #[test]
    fn date_roundtrips_civil_conversion() {
        for (y, m, d) in [(1970, 1, 1), (2000, 2, 29), (1969, 12, 31), (9999, 12, 31)] {
            let date = Date::from_ymd(y, m, d).unwrap();
            assert_eq!(date.ymd(), (y, m, d));
            assert_eq!(Date::parse(&date.to_string()).unwrap(), date);
        }
        assert_eq!(Date::from_ymd(1970, 1, 1).unwrap().days_since_epoch(), 0);
    }

    #[test]
    fn timestamp_parses_and_formats() {
        let ts = Timestamp::parse("2024-01-15T10:30:00Z").unwrap();
        assert_eq!(ts.to_string(), "2024-01-15T10:30:00Z");
        let ts = Timestamp::parse("2024-01-15T10:30:00.123456Z").unwrap();
        assert_eq!(ts.to_string(), "2024-01-15T10:30:00.123456Z");
        let ts = Timestamp::parse("2024-01-15T10:30:00.5Z").unwrap();
        assert_eq!(ts.micros() % 1_000_000, 500_000);
        assert!(Timestamp::parse("2024-01-15T10:30:00").is_err());
        assert!(Timestamp::parse("2024-01-15 10:30:00Z").is_err());
    }

    #[test]
    fn non_finite_floats_survive_the_json_round_trip() {
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1.5, -0.0] {
            let json = opengrid_json::to_string(&Value::Float64(value));
            let back = Value::from_json_typed(
                &opengrid_json::Json::parse(&json).unwrap(),
                &DataType::Float64,
            )
            .unwrap();
            match back {
                Value::Float64(back) => assert!(
                    back == value || (back.is_nan() && value.is_nan()),
                    "{json} came back as {back}"
                ),
                other => panic!("{json} came back as {other:?}"),
            }
        }
        // A NaN must not quietly become a NULL: that would change rule S7 into S1.
        assert_eq!(
            opengrid_json::to_string(&Value::Float64(f64::NAN)),
            "\"NaN\""
        );
    }

    #[test]
    fn only_the_three_non_finite_spellings_are_accepted_for_floats() {
        for (text, expected) in [("NaN", f64::NAN), ("Infinity", f64::INFINITY)] {
            let value =
                Value::from_json_typed(&opengrid_json::Json::from(text), &DataType::Float64)
                    .unwrap();
            match value {
                Value::Float64(value) => assert!(
                    value == expected || (value.is_nan() && expected.is_nan()),
                    "{text}"
                ),
                other => panic!("{text} came back as {other:?}"),
            }
        }
        assert!(
            Value::from_json_typed(&opengrid_json::Json::from("nan"), &DataType::Float64).is_err()
        );
    }

    /// Issue #210, rule S8: an integer literal compares with a decimal column
    /// and is read at the column's scale; a float literal is still refused.
    #[test]
    fn an_integer_literal_on_a_decimal_column_is_read_at_its_scale() {
        let decimal = |precision, scale| DataType::Decimal { precision, scale };
        let read = |text: &str, data_type: &DataType| {
            Value::from_json_typed(&opengrid_json::Json::parse(text).unwrap(), data_type)
        };
        assert_eq!(
            read("-10", &decimal(12, 2)),
            Ok(Value::Decimal(Decimal::new(-1000, 2)))
        );
        assert_eq!(
            read("18446744073709551615", &decimal(38, 2)),
            Ok(Value::Decimal(Decimal::new(
                1_844_674_407_370_955_161_500,
                2
            )))
        );
        // Ten digits do not fit decimal(12,2): the scaled value has twelve+.
        assert_eq!(
            read("10000000000", &decimal(12, 2)),
            Err(ValueError::DecimalOutOfRange {
                precision: 12,
                scale: 2
            })
        );
        assert!(read("99999999999", &decimal(12, 0)).is_ok());
        // Float against decimal stays an error.
        assert!(read("10.5", &decimal(12, 2)).is_err());
        assert!(read("10.0", &decimal(12, 2)).is_err());
    }

    /// A list column reads a JSON array of its element type, and a CSV cell
    /// holds the same array (issue #185).
    #[test]
    fn a_list_reads_an_array_and_never_a_null_element() {
        use opengrid_json::Json;
        let read =
            |text: &str, data_type| Value::from_json_typed(&Json::parse(text).unwrap(), &data_type);
        assert_eq!(
            read(r#"["a","b","a"]"#, DataType::ListUtf8),
            Ok(Value::List(vec![
                Value::Utf8("a".into()),
                Value::Utf8("b".into()),
                Value::Utf8("a".into())
            ])),
            "order and duplicates stay"
        );
        assert_eq!(read("[]", DataType::ListInt64), Ok(Value::List(vec![])));
        assert_eq!(read("null", DataType::ListInt64), Ok(Value::Null));
        assert_eq!(
            read(r#"[1,null]"#, DataType::ListInt64),
            Err(ValueError::NullInList)
        );
        assert!(read(r#"["x"]"#, DataType::ListInt64).is_err());
        assert!(
            read(r#""[1]""#, DataType::ListInt64).is_err(),
            "a string is not a list"
        );
        assert!(read("[1]", DataType::Int64).is_err());
        assert_eq!(
            Value::from_wire_str("[1, 2]", &DataType::ListInt64),
            Ok(Value::List(vec![Value::Int64(1), Value::Int64(2)]))
        );
        assert!(Value::from_wire_str("1, 2", &DataType::ListInt64).is_err());
    }
}
