//! Sorting: sort keys into a row order.
//!
//! The order [`order`] produces:
//!
//! - **NULLs** go first or last per key, independent of the direction
//!   (rule S3: `nulls` is always explicit and not flipped by `desc`).
//! - **Strings** compare byte-wise, which for UTF-8 is codepoint order — the
//!   `binary` collation of rule S4, so `"Z" < "z" < "ä"`. A key that carries
//!   [`SortKeys`] orders by those instead (a locale's collation, rule S4a),
//!   and strings the collation calls equal by their bytes.
//! - **Floats** follow the IEEE 754 total order ([`f64::total_cmp`]), except that
//!   every `NaN` is one, after every number, whatever its sign bit. `-0.0` is
//!   before `0.0` (rule S7 for sorting; the
//!   *comparison* of S7, where `-0.0 = 0.0`, is the engine's business).
//! - **Booleans:** `false` before `true`.
//! - **Ties keep their input order.** S6 leaves ties undefined, but the grid
//!   pages through a sort that is nothing but ties, and every window has to
//!   agree with every other. The input position is therefore the last key: the
//!   order is total, the same for every `end`, and the sort may stop once it
//!   has the rows a page needs.
//!
//! Two paths to that one order:
//!
//! - **One key:** the typed values paired with their position, sorted directly.
//! - **Several keys:** every row's keys encoded once into bytes that compare
//!   with `memcmp` exactly as the values would — one byte comparison per pair
//!   instead of a walk through typed columns. The position is the final key.

use std::cmp::Ordering;

use crate::{Column, Decimals, Values};

/// One sort key: a column and how to order it.
#[derive(Clone, Copy, Debug)]
pub struct SortKey<'a> {
    pub column: &'a Column,
    pub descending: bool,
    pub nulls_first: bool,
    /// The collation keys of a string column, one per row: the column orders
    /// by them, then by its bytes. `None` is the binary order.
    pub collated: Option<&'a SortKeys>,
}

/// One byte string per row that compares, byte by byte, as a collation orders
/// the row's text — what a collator calls a sort key. The row of a NULL holds
/// an empty one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SortKeys {
    bytes: Vec<u8>,
    ends: Vec<usize>,
    /// For a column of few distinct texts (issue #467): the key of each distinct text is in
    /// `bytes`/`ends`, and row `i` has the key `codes[i]`.
    codes: Option<Vec<u32>>,
}

impl SortKeys {
    pub fn with_capacity(rows: usize) -> Self {
        Self {
            bytes: Vec::new(),
            ends: Vec::with_capacity(rows),
            codes: None,
        }
    }

    /// Appends the key of the next row (or of the next distinct text, for [`Self::by_codes`]).
    pub fn push(&mut self, key: &[u8]) {
        self.bytes.extend_from_slice(key);
        self.ends.push(self.bytes.len());
    }

    /// These keys, one per distinct text, shared by the rows: row `i` has the key `codes[i]`.
    pub fn by_codes(self, codes: Vec<u32>) -> Self {
        Self {
            codes: Some(codes),
            ..self
        }
    }

    /// The number of rows.
    pub fn len(&self) -> usize {
        self.codes.as_ref().map_or(self.ends.len(), Vec::len)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn get(&self, row: usize) -> &[u8] {
        let key = self.codes.as_ref().map_or(row, |codes| codes[row] as usize);
        let start = if key == 0 { 0 } else { self.ends[key - 1] };
        &self.bytes[start..self.ends[key]]
    }
}

/// The first `end` input positions in sort order (all of them when `end` is
/// larger than the column).
///
/// Positions are four bytes, so a table of more than `u32::MAX` rows is refused
/// rather than wrapped — a wasm32 address space holds far fewer rows anyway.
///
/// # Panics
/// When `keys` is empty or the key columns differ in length; the executor
/// resolves the keys against one table.
pub fn order(keys: &[SortKey<'_>], end: usize) -> Result<Vec<u32>, String> {
    let rows = keys.first().expect("at least one sort key").column.len();
    assert!(
        keys.iter().all(|key| key.column.len() == rows
            && key.collated.is_none_or(|collated| collated.len() == rows)),
        "sort keys come from one table"
    );
    u32::try_from(rows).map_err(|_| format!("{rows} rows are too many to sort"))?;
    let end = end.min(rows);
    Ok(match keys {
        [key] => one_key(key, end),
        _ => several_keys(keys, rows, end),
    })
}

fn one_key(key: &SortKey<'_>, end: usize) -> Vec<u32> {
    let column = key.column;
    let mut nulls = Vec::with_capacity(column.null_count());
    let mut present = Vec::with_capacity(column.len() - column.null_count());
    for row in 0..column.len() {
        if column.is_null(row) {
            nulls.push(row as u32);
        } else {
            present.push(row as u32);
        }
    }

    let (null_rows, value_rows) = if key.nulls_first {
        let null_rows = nulls.len().min(end);
        (null_rows, end - null_rows)
    } else {
        let value_rows = present.len().min(end);
        (end - value_rows, value_rows)
    };
    let desc = key.descending;
    // Every fixed-width type orders as an `i64` key (floats through the total
    // order, decimals up to 18 digits exactly), so one sorter serves them all;
    // only wide decimals and strings need their own.
    let sorted = match column.values() {
        Values::Bool(values) => by_top(&present, |at| i64::from(values[at]), desc, value_rows),
        Values::Int64(values) => by_top(&present, |at| values.get(at), desc, value_rows),
        Values::Timestamp(values) => by_top(&present, |at| values[at], desc, value_rows),
        Values::Float64(values) => by_top(&present, |at| total_key(values[at]), desc, value_rows),
        Values::Date(values) => by_top(&present, |at| i64::from(values[at]), desc, value_rows),
        // A decimal of up to 18 digits fits an `i64`, and half the bytes move.
        Values::Decimal(Decimals::I64(values)) => {
            by_top(&present, |at| values[at], desc, value_rows)
        }
        Values::Decimal(values) => by_top(&present, |at| values.get(at), desc, value_rows),
        Values::Utf8(_) => match key.collated {
            None => by_top(&present, |at| column.str(at).as_bytes(), desc, value_rows),
            Some(collated) => by_top(
                &present,
                |at| (collated.get(at), column.str(at).as_bytes()),
                desc,
                value_rows,
            ),
        },
        // A list has no order (issue #185): the query model refuses a sort on
        // one, and here every list keys the same, so the rows keep their order.
        Values::ListInt64 { .. } | Values::ListUtf8 { .. } => {
            by_top(&present, |_| 0i64, desc, value_rows)
        }
    };

    nulls.truncate(null_rows);
    if key.nulls_first {
        nulls.extend(sorted);
        nulls
    } else {
        let mut out = sorted;
        out.extend(nulls);
        out
    }
}

/// Each row with its key.
fn pairs<K>(rows: &[u32], key: impl Fn(usize) -> K) -> Vec<(K, u32)> {
    rows.iter().map(|at| (key(*at as usize), *at)).collect()
}

/// The first `need` rows ordered by their key, ties by position.
fn by<K: Ord>(mut pairs: Vec<(K, u32)>, desc: bool, need: usize) -> Vec<u32> {
    let compare = |a: &(K, u32), b: &(K, u32)| {
        let order = a.0.cmp(&b.0);
        let order = if desc { order.reverse() } else { order };
        order.then(a.1.cmp(&b.1))
    };
    first(&mut pairs, need, compare);
    pairs.into_iter().map(|(_, at)| at).collect()
}

/// [`by`] over the rows of `rows`, without a pair for every row when only a few are wanted.
///
/// A page of a big table — the first hundred rows of a million — keeps the best `need` and lets
/// the rest go by, so the memory is a page, not the table: the pairs of a million rows are 16 MB
/// that the module's memory, which never shrinks, keeps afterwards (issue #428).
fn by_top<K: Ord>(rows: &[u32], key: impl Fn(usize) -> K, desc: bool, need: usize) -> Vec<u32> {
    if need == 0 {
        return Vec::new();
    }
    if need.saturating_mul(TOP_RATIO) > rows.len() {
        return by(pairs(rows, key), desc, need);
    }
    let compare = |a: &(K, u32), b: &(K, u32)| {
        let order = a.0.cmp(&b.0);
        let order = if desc { order.reverse() } else { order };
        order.then(a.1.cmp(&b.1))
    };
    let mut best = Best::new(need);
    for &at in rows {
        let item = (key(at as usize), at);
        if best.admits(|bound| compare(&item, bound)) {
            best.push(item, compare);
        }
    }
    best.into_sorted(compare)
        .into_iter()
        .map(|(_, at)| at)
        .collect()
}

/// A page is taken without sorting the table when it is at most this fraction of it.
const TOP_RATIO: usize = 8;

/// The `need` smallest items seen so far, kept by letting the vector grow to twice the page and
/// then cutting it back to the page: O(1) amortised per item, O(page) memory.
struct Best<T> {
    items: Vec<T>,
    need: usize,
    /// Whether the vector has been cut back once: from then on `items[need - 1]` is the largest of
    /// the page, the bound a new item has to beat.
    cut: bool,
}

impl<T> Best<T> {
    fn new(need: usize) -> Self {
        Self {
            items: Vec::with_capacity(need.saturating_mul(2)),
            need,
            cut: false,
        }
    }

    /// Whether an item can still belong to the page: `against` compares it with the bound.
    fn admits(&self, against: impl Fn(&T) -> Ordering) -> bool {
        !self.cut || against(&self.items[self.need - 1]) == Ordering::Less
    }

    fn push(&mut self, item: T, compare: impl Fn(&T, &T) -> Ordering) {
        self.items.push(item);
        if self.items.len() >= self.need * 2 {
            self.items.select_nth_unstable_by(self.need - 1, &compare);
            self.items.truncate(self.need);
            self.cut = true;
        }
    }

    fn into_sorted(mut self, compare: impl Fn(&T, &T) -> Ordering) -> Vec<T> {
        if self.items.len() > self.need {
            self.items.select_nth_unstable_by(self.need - 1, &compare);
            self.items.truncate(self.need);
        }
        self.items.sort_unstable_by(compare);
        self.items
    }
}

/// Sorts the front `need` elements into place and drops the rest. The order is
/// total, so the front of a partial sort is the front of the full one.
///
/// Data that is already in order — the grid's default sort by `id` — is
/// recognised in one pass and only cut.
fn first<T>(items: &mut Vec<T>, need: usize, compare: impl Fn(&T, &T) -> Ordering) {
    if need == 0 {
        items.clear();
        return;
    }
    if items.is_sorted_by(|a, b| compare(a, b) != Ordering::Greater) {
        items.truncate(need);
        return;
    }
    if need < items.len() {
        items.select_nth_unstable_by(need - 1, &compare);
        items.truncate(need);
    }
    items.sort_unstable_by(compare);
}

fn several_keys(keys: &[SortKey<'_>], rows: usize, end: usize) -> Vec<u32> {
    if end == 0 {
        return Vec::new();
    }
    if end.saturating_mul(TOP_RATIO) <= rows {
        return several_keys_top(keys, rows, end);
    }
    let (bytes, starts) = encoded_rows(keys, rows);
    let mut pairs: Vec<(&[u8], u32)> = (0..rows)
        .map(|row| (&bytes[starts[row]..starts[row + 1]], row as u32))
        .collect();
    first(&mut pairs, end, |a, b| a.cmp(b));
    pairs.into_iter().map(|(_, at)| at).collect()
}

/// The encoded keys of every row in one buffer, and where each row's start (one more entry than
/// rows). The buffer is sized first, so it is not grown by doubling, which holds the old and the
/// new buffer at once — by every row, not by one: a single long text among short ones would
/// otherwise reserve its length for each of them (issue #700).
fn encoded_rows(keys: &[SortKey<'_>], rows: usize) -> (Vec<u8>, Vec<usize>) {
    let size = keys
        .iter()
        .flat_map(|key| (0..rows).map(|row| encoded_len(key, row)))
        .sum();
    let mut bytes = Vec::with_capacity(size);
    let mut starts = Vec::with_capacity(rows + 1);
    for row in 0..rows {
        starts.push(bytes.len());
        for key in keys {
            encode(key, row, &mut bytes);
        }
    }
    starts.push(bytes.len());
    (bytes, starts)
}

/// [`several_keys`] for a page that is a small part of the table: each row's key is encoded into
/// one scratch buffer and copied only when it can still belong to the page.
fn several_keys_top(keys: &[SortKey<'_>], rows: usize, end: usize) -> Vec<u32> {
    let compare = |a: &(Vec<u8>, u32), b: &(Vec<u8>, u32)| a.cmp(b);
    let mut best: Best<(Vec<u8>, u32)> = Best::new(end);
    let mut scratch = Vec::new();
    for row in 0..rows {
        scratch.clear();
        for key in keys {
            encode(key, row, &mut scratch);
        }
        let admitted = best
            .admits(|bound| (scratch.as_slice(), row as u32).cmp(&(bound.0.as_slice(), bound.1)));
        if admitted {
            best.push((scratch.clone(), row as u32), compare);
        }
    }
    best.into_sorted(compare)
        .into_iter()
        .map(|(_, at)| at)
        .collect()
}

/// Appends the order-preserving bytes of one key cell.
///
/// The NULL marker sits outside the direction: `0x00` sorts a NULL before every
/// value, `0x02` after, and `desc` inverts only the value bytes that follow a
/// value's `0x01`. Every value encoding is prefix-free, so inverting it reverses
/// its order.
fn encode(key: &SortKey<'_>, row: usize, out: &mut Vec<u8>) {
    let column = key.column;
    if column.is_null(row) {
        out.push(if key.nulls_first { 0x00 } else { 0x02 });
        return;
    }
    out.push(0x01);
    let start = out.len();
    match column.values() {
        Values::Bool(values) => out.push(u8::from(values[row])),
        Values::Int64(values) => {
            out.extend_from_slice(&(values.get(row) ^ i64::MIN).to_be_bytes());
        }
        Values::Timestamp(values) => {
            out.extend_from_slice(&(values[row] ^ i64::MIN).to_be_bytes());
        }
        Values::Float64(values) => {
            out.extend_from_slice(&(total_key(values[row]) ^ i64::MIN).to_be_bytes());
        }
        Values::Decimal(values) => {
            out.extend_from_slice(&(values.get(row) ^ i128::MIN).to_be_bytes());
        }
        Values::Date(values) => out.extend_from_slice(&(values[row] ^ i32::MIN).to_be_bytes()),
        Values::Utf8(_) => {
            if let Some(collated) = key.collated {
                terminated(collated.get(row), out);
            }
            terminated(column.str(row).as_bytes(), out);
        }
        // No order for lists (issue #185): every list encodes alike.
        Values::ListInt64 { .. } | Values::ListUtf8 { .. } => {}
    }
    if key.descending {
        for byte in &mut out[start..] {
            *byte = !*byte;
        }
    }
}

/// How many bytes [`encode`] appends for a cell. A zero byte in a text takes one more; there are
/// next to none, and the buffer grows if there are.
fn encoded_len(key: &SortKey<'_>, row: usize) -> usize {
    if key.column.is_null(row) {
        return 1;
    }
    1 + match key.column.values() {
        Values::Bool(_) => 1,
        Values::Int64(_) | Values::Timestamp(_) | Values::Float64(_) => 8,
        Values::Decimal(_) => 16,
        Values::Date(_) => 4,
        Values::Utf8(_) => {
            let collated = key
                .collated
                .map_or(0, |collated| collated.get(row).len() + 2);
            collated + key.column.str(row).len() + 2
        }
        Values::ListInt64 { .. } | Values::ListUtf8 { .. } => 0,
    }
}

/// Escaped and terminated, so no string is a prefix of another's encoding and
/// the byte order is kept.
fn terminated(bytes: &[u8], out: &mut Vec<u8>) {
    for byte in bytes {
        match byte {
            0x00 => out.extend_from_slice(&[0x00, 0xFF]),
            other => out.push(*other),
        }
    }
    out.extend_from_slice(&[0x00, 0x00]);
}

/// An integer that orders like [`f64::total_cmp`] — the same bit trick — with every NaN the same
/// one: `inf - inf` has the sign bit on x86, and rule S7 puts NaN after the numbers.
fn total_key(value: f64) -> i64 {
    let value = if value.is_nan() { f64::NAN } else { value };
    let bits = value.to_bits() as i64;
    bits ^ ((((bits >> 63) as u64) >> 1) as i64)
}

#[cfg(test)]
mod tests {
    use opengrid_types::{DataType, Date, Decimal, Timestamp, Value};
    use proptest::prelude::*;

    use super::*;
    use crate::ColumnBuilder;

    fn column(data_type: DataType, values: &[Value]) -> Column {
        let mut builder = ColumnBuilder::new(data_type, values.len());
        for value in values {
            builder.push(value).unwrap();
        }
        builder.finish()
    }

    /// The order spelled out on values — what the fast paths must agree with.
    fn compare(a: &Value, b: &Value) -> Ordering {
        match (a, b) {
            (Value::Bool(a), Value::Bool(b)) => a.cmp(b),
            (Value::Int64(a), Value::Int64(b)) => a.cmp(b),
            // Every NaN is the same one, after the numbers (rule S7).
            (Value::Float64(a), Value::Float64(b)) => {
                let one = |v: f64| if v.is_nan() { f64::NAN } else { v };
                one(*a).total_cmp(&one(*b))
            }
            (Value::Decimal(a), Value::Decimal(b)) => a.value().cmp(&b.value()),
            (Value::Utf8(a), Value::Utf8(b)) => a.as_bytes().cmp(b.as_bytes()),
            (Value::Date(a), Value::Date(b)) => a.days_since_epoch().cmp(&b.days_since_epoch()),
            (Value::Timestamp(a), Value::Timestamp(b)) => a.micros().cmp(&b.micros()),
            other => panic!("not one type: {other:?}"),
        }
    }

    fn reference(columns: &[(Vec<Value>, bool, bool)], rows: usize) -> Vec<u32> {
        let mut positions: Vec<u32> = (0..rows as u32).collect();
        positions.sort_by(|a, b| {
            for (values, descending, nulls_first) in columns {
                let (a, b) = (&values[*a as usize], &values[*b as usize]);
                let order = match (a, b) {
                    (Value::Null, Value::Null) => Ordering::Equal,
                    (Value::Null, _) if *nulls_first => Ordering::Less,
                    (Value::Null, _) => Ordering::Greater,
                    (_, Value::Null) if *nulls_first => Ordering::Greater,
                    (_, Value::Null) => Ordering::Less,
                    (a, b) if *descending => compare(a, b).reverse(),
                    (a, b) => compare(a, b),
                };
                if order != Ordering::Equal {
                    return order;
                }
            }
            a.cmp(b)
        });
        positions
    }

    fn typed_values(data_type: DataType) -> BoxedStrategy<Value> {
        let value: BoxedStrategy<Value> = match data_type {
            DataType::Bool => any::<bool>().prop_map(Value::Bool).boxed(),
            // Mostly small numbers, so that there are ties, and numbers of every width among them
            // (issue #447): the column is as wide as its widest value.
            DataType::Int64 => prop_oneof![
                6 => -3i64..3,
                2 => any::<i16>().prop_map(i64::from),
                1 => any::<i32>().prop_map(i64::from),
                1 => prop_oneof![any::<i64>(), Just(i64::MIN), Just(i64::MAX)],
            ]
            .prop_map(Value::Int64)
            .boxed(),
            DataType::Float64 => prop_oneof![
                Just(f64::NAN),
                Just(-f64::NAN),
                Just(0.0),
                Just(-0.0),
                Just(f64::INFINITY),
                Just(f64::NEG_INFINITY),
                -2.0f64..2.0,
            ]
            .prop_map(Value::Float64)
            .boxed(),
            // Wide decimals get coefficients past `i64`, so a key that were
            // cut to 64 bits would misorder them.
            DataType::Decimal { precision, scale } => {
                let wide = i128::from(i64::MAX) * 4;
                let coefficient = if precision > 18 {
                    prop_oneof![-300i128..300, Just(wide), Just(-wide), Just(wide + 1)].boxed()
                } else {
                    (-300i128..300).boxed()
                };
                coefficient
                    .prop_map(move |v| Value::Decimal(Decimal::new(v, scale)))
                    .boxed()
            }
            DataType::Utf8 => prop_oneof![
                Just(String::new()),
                Just("\0".to_owned()),
                Just("a\0".to_owned()),
                Just("ä".to_owned()),
                "[aZz]{0,3}",
            ]
            .prop_map(Value::Utf8)
            .boxed(),
            DataType::Date => (-2i32..2)
                .prop_map(|d| Value::Date(Date::from_days_since_epoch(d)))
                .boxed(),
            DataType::Timestamp => (-2i64..2)
                .prop_map(|t| Value::Timestamp(Timestamp::from_micros(t)))
                .boxed(),
            // Lists have no order and are never sorted on (issue #185).
            DataType::ListUtf8 | DataType::ListInt64 => Just(Value::Null).boxed(),
        };
        prop_oneof![1 => Just(Value::Null), 4 => value].boxed()
    }

    fn data_types() -> impl Strategy<Value = DataType> {
        prop_oneof![
            Just(DataType::Bool),
            Just(DataType::Int64),
            Just(DataType::Float64),
            Just(DataType::Decimal {
                precision: 10,
                scale: 2
            }),
            // Past 18 digits the key stays an `i128`.
            Just(DataType::Decimal {
                precision: 38,
                scale: 2
            }),
            Just(DataType::Utf8),
            Just(DataType::Date),
            Just(DataType::Timestamp),
        ]
    }

    fn keys() -> impl Strategy<Value = Vec<(DataType, Vec<Value>, bool, bool)>> {
        (0usize..80, 1usize..4).prop_flat_map(|(rows, count)| {
            proptest::collection::vec(
                data_types().prop_flat_map(move |data_type| {
                    (
                        Just(data_type),
                        proptest::collection::vec(typed_values(data_type), rows),
                        any::<bool>(),
                        any::<bool>(),
                    )
                }),
                count,
            )
        })
    }

    proptest! {
        /// Both paths, every type, every direction and NULL placement, every
        /// page end: the order is the one spelled out on values.
        #[test]
        fn order_matches_the_reference(keys in keys(), end in 0usize..14) {
            let rows = keys[0].1.len();
            let columns: Vec<Column> = keys
                .iter()
                .map(|(data_type, values, _, _)| column(*data_type, values))
                .collect();
            let sort_keys: Vec<SortKey<'_>> = keys
                .iter()
                .zip(&columns)
                .map(|((_, _, descending, nulls_first), column)| SortKey {
                    column,
                    descending: *descending,
                    nulls_first: *nulls_first,
                    collated: None,
                })
                .collect();
            let spelled: Vec<(Vec<Value>, bool, bool)> = keys
                .iter()
                .map(|(_, values, d, n)| (values.clone(), *d, *n))
                .collect();
            let mut expected = reference(&spelled, rows);
            expected.truncate(end);
            prop_assert_eq!(order(&sort_keys, end).unwrap(), expected.clone());
            // The same order through the byte path: a second key that is
            // constant changes nothing.
            let constant = column(DataType::Int64, &vec![Value::Int64(0); rows]);
            let mut two = sort_keys.clone();
            two.push(SortKey { column: &constant, descending: false, nulls_first: false, collated: None });
            prop_assert_eq!(order(&two, end).unwrap(), expected);
        }
    }

    proptest! {
        /// Issue #428: a small page of a big table is taken without sorting the table, and is the
        /// page of the whole order — with keys that are mostly distinct, so the page is cut back
        /// many times on the way, and with a second key that takes the byte path.
        #[test]
        fn a_small_page_of_a_big_table_is_the_start_of_the_order(
            values in proptest::collection::vec(any::<i32>(), 300..700),
            need in 1usize..40,
            descending in any::<bool>(),
        ) {
            let rows = values.len();
            let spelled: Vec<Value> = values.iter().map(|v| Value::Int64(i64::from(*v))).collect();
            let key = column(DataType::Int64, &spelled);
            let sort_key = SortKey { column: &key, descending, nulls_first: false, collated: None };
            let mut expected = reference(&[(spelled.clone(), descending, false)], rows);
            expected.truncate(need);
            prop_assert_eq!(order(std::slice::from_ref(&sort_key), need).unwrap(), expected.clone());
            let constant = column(DataType::Int64, &vec![Value::Int64(0); rows]);
            let two = [
                sort_key,
                SortKey { column: &constant, descending: false, nulls_first: false, collated: None },
            ];
            prop_assert_eq!(order(&two, need).unwrap(), expected);
        }
    }

    #[test]
    fn total_key_orders_like_total_cmp() {
        let values = [
            f64::NEG_INFINITY,
            -1.5,
            -0.0,
            0.0,
            f64::MIN_POSITIVE,
            2.0,
            f64::INFINITY,
            f64::NAN,
        ];
        for a in values {
            for b in values {
                assert_eq!(total_key(a).cmp(&total_key(b)), a.total_cmp(&b), "{a} {b}");
            }
        }
    }

    /// Rule S7: a NaN is after every number, whatever its sign bit, on both paths (issue #700).
    #[test]
    fn a_negative_nan_is_after_the_numbers_too() {
        let floats = column(
            DataType::Float64,
            &[-f64::NAN, 1.0, f64::NAN, f64::INFINITY].map(Value::Float64),
        );
        let constant = column(DataType::Int64, &vec![Value::Int64(0); 4]);
        let key = |column| SortKey {
            column,
            descending: false,
            nulls_first: false,
            collated: None,
        };
        assert_eq!(order(&[key(&floats)], 4).unwrap(), [1, 3, 0, 2]);
        let two = [key(&floats), key(&constant)];
        assert_eq!(order(&two, 4).unwrap(), [1, 3, 0, 2]);
    }

    /// Issue #700: one long text in the first row is one long key, not one for every row.
    #[test]
    fn the_key_buffer_is_sized_by_every_row() {
        let rows = 1_000;
        let mut texts = vec![Value::Utf8("x".repeat(20_000)), Value::Null];
        texts.resize(rows, Value::Utf8("y".to_owned()));
        let columns = [
            column(DataType::Utf8, &texts),
            column(DataType::Bool, &vec![Value::Bool(true); rows]),
            column(DataType::Int64, &vec![Value::Int64(1); rows]),
            column(DataType::Float64, &vec![Value::Float64(1.0); rows]),
            column(
                DataType::decimal(12, 2).unwrap(),
                &vec![Value::Decimal(Decimal::new(100, 2)); rows],
            ),
            column(
                DataType::Date,
                &vec![Value::Date(Date::from_days_since_epoch(1)); rows],
            ),
        ];
        let mut collated = SortKeys::with_capacity(rows);
        for row in 0..rows {
            collated.push(&[1; 3][..row % 4]);
        }
        let mut keys: Vec<SortKey<'_>> = columns
            .iter()
            .map(|column| SortKey {
                column,
                descending: false,
                nulls_first: false,
                collated: None,
            })
            .collect();
        for with_collation in [false, true] {
            keys[0].collated = with_collation.then_some(&collated);
            let (bytes, starts) = encoded_rows(&keys, rows);
            assert_eq!(starts.len(), rows + 1);
            // Exactly what was written: too little would double the buffer.
            assert_eq!(bytes.capacity(), bytes.len());
        }
    }
}
