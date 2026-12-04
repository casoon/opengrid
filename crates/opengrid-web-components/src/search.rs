//! The search field (plan point 67): free text, or a filter written out.
//!
//! # One input method, not a second truth (F5, decided 2026-09-24)
//!
//! `country = DE and amount ≥ 10` is parsed into **exactly the filter entries
//! the filter row holds** — the same `FilterEntry` values, written into the same
//! fields, applied by the same code. The field empties afterwards. So there is
//! still one place a filter lives, and the chips, the view and the filter row
//! all show what the query said.
//!
//! # `or` and parentheses (issue #324)
//!
//! ```text
//! expression = term   { OR  term }
//! term       = factor { AND factor }
//! factor     = "(" expression ")" | condition
//! condition  = column operator value
//! ```
//!
//! `and` binds tighter than `or`. The filter row holds one condition per
//! column, and-ed. An expression it cannot hold — one with an `or`, or one
//! that names a column twice (`amount > 1 and amount < 5`) — becomes the
//! grid's nested filter, a tree in the wire form
//! ([`opengrid_grid::filter_tree`]). Every other one goes to the row, exactly
//! as before: [`Parsed`] says which. Nothing a reader wrote is dropped.
//!
//! A value runs to the next joining word, to the parenthesis that closes its
//! group, or to the end; parentheses that pair up inside it are its own, and
//! in double quotes it is taken whole.
//!
//! # What does not parse is said, not guessed
//!
//! An expression that names no column, a column the grid does not show, an
//! operator the column's type does not take, a value that is not one of the
//! column's, a parenthesis without its partner — each is a sentence in the
//! status line. Falling back to a free-text search instead would look like it
//! worked and show the wrong rows.
//!
//! # Free text is values, not display
//!
//! The prototype searched the *formatted* text. That would put formatting into a
//! query, which phase E ruled out: sorting is binary (S4), a decimal is exact
//! (S8), and a search for "31.12." does not find a date. It is `contains` on the
//! values of the shown text columns, or-ed — and case-sensitive, because V1's
//! string operators are (S5).

use opengrid_grid::filter_tree;
use opengrid_grid::paste::Notation;
use opengrid_query::{CmpOp, FilterExpr};
use opengrid_types::{DataType, FieldName, Schema};

use crate::grid::{FilterEntry, FilterOp};

/// The operators the language knows, longest first so `>=` wins over `>`.
const OPERATORS: &[(&str, &str)] = &[
    ("!=", "ne"),
    (">=", "gte"),
    ("<=", "lte"),
    ("\u{2260}", "ne"),
    ("\u{2265}", "gte"),
    ("\u{2264}", "lte"),
    ("=", "eq"),
    (">", "gt"),
    ("<", "lt"),
    ("~", "contains"),
    ("^", "starts_with"),
];

/// How deep parentheses nest before the expression is refused: far beyond
/// what a person writes or a source takes, and well inside the stack — a
/// pasted wall of `(` must not end in a trap.
const MAX_DEPTH: usize = 64;

/// Why an expression did not become a filter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The column is not one the grid shows.
    UnknownColumn(String),
    /// A clause has a column and an operator but nothing after it.
    MissingValue(String),
    /// The column's type does not take this operator (`~` on a number).
    WrongOperator { column: String, operator: String },
    /// The value is not one of the column's (`amount > abc`).
    WrongValue { column: String, value: String },
    /// A `(` without its `)`.
    Unclosed,
    /// A `)` without its `(`.
    Unopened,
    /// Nothing where a condition belongs: `()`.
    MissingCondition,
    /// Text where only a joining word can stand: `(a = 1) b = 2`. The text.
    MissingJoin(String),
}

/// How numbers are typed where an expression is written (issue #537): the
/// scaled integer columns by name with their places — `amount >= 5` on a column
/// of cents means 500 — and the notation of the page.
#[derive(Default)]
pub struct Typing<'a> {
    pub scales: &'a [(String, u8)],
    pub notation: Notation,
    /// The columns whose `~` and `^` ignore case (issue #625): the grid's text
    /// columns that are not case sensitive. Empty, as for the pivot, they are
    /// exact.
    pub ignore_case: &'a [String],
}

/// What an expression became.
#[derive(Clone, Debug, PartialEq)]
pub enum Parsed {
    /// `and` alone and no column twice: the filter row's entries.
    Row(Vec<FilterEntry>),
    /// With an `or`, or with two conditions on one column: the nested filter.
    Tree(FilterExpr),
}

/// The start of a condition, split but not yet checked: `column`, the
/// operator's symbol, and where the value begins in `text`.
fn head(text: &str) -> Option<(&str, &'static str, usize)> {
    let start = text
        .char_indices()
        .find(|(_, c)| !(c.is_ascii_alphanumeric() || *c == '_'))
        .map(|(at, _)| at)
        .unwrap_or(text.len());
    let column = &text[..start];
    if column.is_empty() {
        return None;
    }
    let rest = text[start..].trim_start();
    let (symbol, _) = OPERATORS
        .iter()
        .find(|(symbol, _)| rest.starts_with(symbol))?;
    Some((column, *symbol, text.len() - rest.len() + symbol.len()))
}

/// The wire token of an operator symbol. `~` and `^` follow the column's case
/// (issue #625): they ignore it unless the page asked for the capitals to
/// count.
fn token_of(symbol: &str, ignore_case: bool) -> &'static str {
    let token = OPERATORS
        .iter()
        .find(|(candidate, _)| *candidate == symbol)
        .map_or("eq", |(_, token)| *token);
    if !ignore_case {
        return token;
    }
    match token {
        "contains" => "icontains",
        "starts_with" => "istarts_with",
        other => other,
    }
}

/// Whether a column of this type — a lookup compares its key — takes the
/// operator with this wire token in an expression.
fn takes(data_type: DataType, lookup: bool, token: &str) -> bool {
    crate::grid::operators_of(data_type, true, lookup, false).contains(&token)
}

/// The joining words, lower-cased, each with whether it is an `or`: the
/// page's translations and the English ones — both are accepted, so an
/// English habit still works on a German page.
///
/// Without an `or_word` nothing joins with `or`: the pivot's field, where
/// `or` stays a word of a value, as it was.
fn joins(and_word: &str, or_word: Option<&str>) -> Vec<(String, bool)> {
    [(and_word, false), ("and", false)]
        .into_iter()
        .chain(
            or_word
                .into_iter()
                .flat_map(|word| [(word, true), ("or", true)]),
        )
        .map(|(word, any)| (word.trim().to_lowercase(), any))
        .filter(|(word, _)| !word.is_empty())
        .collect()
}

/// The joining word that starts at `at`, if one does: whether it is an `or`,
/// and its length. It ends at whitespace or an opening parenthesis.
///
/// Compared on the original, not on a lower-cased copy: lower-casing can
/// change a character's length (`İ`), and a byte position of the input would
/// then land mid-character in the copy.
fn join_at(input: &str, at: usize, joins: &[(String, bool)]) -> Option<(bool, usize)> {
    joins.iter().find_map(|(word, any)| {
        let end = at + word.len();
        let here = input.get(at..end)?;
        let after = input[end..].chars().next()?;
        (here.to_lowercase() == *word && (after.is_whitespace() || after == '('))
            .then_some((*any, word.len()))
    })
}

/// A parsed expression before it is decided where it lives.
enum Node {
    /// A condition, as the filter row's entry and as the typed comparison.
    Leaf(FilterEntry, FilterExpr),
    /// Two or more members; `true` is `or`.
    Group(bool, Vec<Node>),
}

impl Node {
    fn has_or(&self) -> bool {
        match self {
            Node::Leaf(..) => false,
            Node::Group(any, members) => *any || members.iter().any(Node::has_or),
        }
    }

    /// The conditions in the order written — what an expression without `or`
    /// comes down to.
    fn entries(&self, out: &mut Vec<FilterEntry>) {
        match self {
            Node::Leaf(entry, _) => out.push(entry.clone()),
            Node::Group(_, members) => members.iter().for_each(|member| member.entries(out)),
        }
    }

    fn tree(self) -> Option<FilterExpr> {
        match self {
            Node::Leaf(_, filter) => Some(filter),
            Node::Group(any, members) => {
                filter_tree::group(any, members.into_iter().filter_map(Node::tree).collect())
            }
        }
    }
}

struct Parser<'a> {
    input: &'a str,
    at: usize,
    depth: usize,
    joins: Vec<(String, bool)>,
    schema: &'a Schema,
    lookups: &'a [String],
    typing: &'a Typing<'a>,
}

impl<'a> Parser<'a> {
    fn skip_whitespace(&mut self) {
        self.at = self.input.len() - self.input[self.at..].trim_start().len();
    }

    fn peek(&self) -> Option<char> {
        self.input[self.at..].chars().next()
    }

    /// `term { OR term }` when `any`, `factor { AND factor }` otherwise.
    fn joined(&mut self, any: bool) -> Result<Node, Problem> {
        let mut members = Vec::new();
        loop {
            members.push(if any {
                self.joined(false)?
            } else {
                self.factor()?
            });
            self.skip_whitespace();
            match join_at(self.input, self.at, &self.joins) {
                Some((kind, length)) if kind == any => self.at += length,
                _ => break,
            }
        }
        Ok(if members.len() == 1 {
            members.remove(0)
        } else {
            Node::Group(any, members)
        })
    }

    fn factor(&mut self) -> Result<Node, Problem> {
        self.skip_whitespace();
        if self.peek() != Some('(') {
            return self.condition();
        }
        self.at += 1;
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(Problem::Unclosed);
        }
        let inner = self.joined(true)?;
        self.depth -= 1;
        match self.peek() {
            Some(')') => {
                self.at += 1;
                Ok(inner)
            }
            None => Err(Problem::Unclosed),
            Some(_) => Err(Problem::MissingJoin(self.input[self.at..].to_owned())),
        }
    }

    fn condition(&mut self) -> Result<Node, Problem> {
        let input = self.input;
        let text = &input[self.at..];
        let Some((column, symbol, value_at)) = head(text) else {
            let word = text
                .split(|c: char| c.is_whitespace() || c == ')')
                .next()
                .unwrap_or("");
            return Err(if word.is_empty() {
                Problem::MissingCondition
            } else if self.schema.field(word).is_some() {
                Problem::MissingValue(word.to_owned())
            } else {
                Problem::UnknownColumn(word.to_owned())
            });
        };
        let value = self.value(self.at + value_at);
        let Some(field) = self.schema.field(column) else {
            return Err(Problem::UnknownColumn(column.to_owned()));
        };
        if value.is_empty() {
            return Err(Problem::MissingValue(column.to_owned()));
        }
        let ignore_case = self.typing.ignore_case.iter().any(|name| name == column);
        let token = token_of(symbol, ignore_case);
        let op = FilterOp::parse(token).filter(|_| {
            let lookup = self.lookups.iter().any(|name| name == column);
            takes(field.data_type, lookup, token)
        });
        let Some(op) = op else {
            return Err(Problem::WrongOperator {
                column: column.to_owned(),
                operator: symbol.to_owned(),
            });
        };
        // The entry holds the stored value, as the filter row's does; what the
        // reader wrote is what a refusal names.
        let stored = self
            .typing
            .scales
            .iter()
            .find(|(name, _)| name == column)
            .map(|(_, scale)| {
                opengrid_grid::scaled::stored_text(value, *scale, &self.typing.notation)
            });
        let entry = FilterEntry {
            column: column.to_owned(),
            op,
            value: stored.unwrap_or_else(|| value.to_owned()),
        };
        match filter_tree::condition(&entry, self.schema) {
            Ok(Some(filter)) => Ok(Node::Leaf(entry, filter)),
            _ => Err(Problem::WrongValue {
                column: entry.column,
                value: value.to_owned(),
            }),
        }
    }

    /// The value that starts at `from`, and the parser moved past it.
    ///
    /// In double quotes it is what stands between them. Otherwise it runs to
    /// the next joining word, to a `)` that has no `(` inside the value — the
    /// one that closes the group, or one too many, which the caller names —
    /// or to the end.
    fn value(&mut self, from: usize) -> &'a str {
        let input = self.input;
        let from = input.len() - input[from..].trim_start().len();
        if let Some(quoted) = input[from..].strip_prefix('"')
            && let Some(length) = quoted.find('"')
        {
            self.at = from + length + 2;
            return &quoted[..length];
        }
        let mut open = 0usize;
        let mut end = input.len();
        for (offset, c) in input[from..].char_indices() {
            let at = from + offset;
            match c {
                '(' => open += 1,
                ')' if open > 0 => open -= 1,
                ')' => {
                    end = at;
                    break;
                }
                c if c.is_whitespace()
                    && join_at(input, at + c.len_utf8(), &self.joins).is_some() =>
                {
                    end = at;
                    break;
                }
                _ => {}
            }
        }
        self.at = end;
        input[from..end].trim()
    }
}

/// The input without the parentheses and whitespace it starts with.
fn unopened(input: &str) -> &str {
    input.trim_start_matches(|c: char| c == '(' || c.is_whitespace())
}

/// Whether the input reads as a filter expression rather than free text: it
/// starts with a word and an operator — after any opening parentheses. What
/// the field shows as its hint ("Query · Enter") depends on this, before
/// anything is parsed in full.
///
/// The word need **not** be a column (point 72): `colour = red` is a filter
/// with a typo, and parsing it says "colour is not a column of this grid". A
/// check against the columns here would send it to the free-text search
/// instead — silently, and with no rows to show for it (E30).
pub fn looks_like_query(input: &str) -> bool {
    head(unopened(input)).is_some()
}

/// Parses an expression, checked against the schema: the filter row's entries
/// when it joins with `and` alone and names no column twice, the nested
/// filter otherwise. Without an `or_word` nothing joins with `or`.
pub fn parse(
    input: &str,
    and_word: &str,
    or_word: Option<&str>,
    schema: &Schema,
) -> Result<Parsed, Problem> {
    parse_for(input, and_word, or_word, schema, &[])
}

/// [`parse`] for a grid with lookup columns (issue #326), named by `lookups`:
/// an expression compares the stored key, and such a column takes `=` and `≠`
/// only, as its field in the filter row does.
pub fn parse_for(
    input: &str,
    and_word: &str,
    or_word: Option<&str>,
    schema: &Schema,
    lookups: &[String],
) -> Result<Parsed, Problem> {
    parse_typed(
        input,
        and_word,
        or_word,
        schema,
        lookups,
        &Typing::default(),
    )
}

/// [`parse_for`] for a grid with scaled integer columns (issue #537): their
/// values are written as the scaled number and kept as the stored integer.
pub fn parse_typed(
    input: &str,
    and_word: &str,
    or_word: Option<&str>,
    schema: &Schema,
    lookups: &[String],
    typing: &Typing,
) -> Result<Parsed, Problem> {
    let mut parser = Parser {
        input,
        at: 0,
        depth: 0,
        joins: joins(and_word, or_word),
        schema,
        lookups,
        typing,
    };
    let node = parser.joined(true)?;
    match parser.peek() {
        None => {}
        Some(')') => return Err(Problem::Unopened),
        Some(_) => return Err(Problem::MissingJoin(input[parser.at..].to_owned())),
    }
    let mut entries = Vec::new();
    node.entries(&mut entries);
    // The filter row holds one condition per column: two on one column are a
    // tree, like an `or`, so that neither is dropped.
    let twice = entries.iter().enumerate().any(|(at, entry)| {
        entries[..at]
            .iter()
            .any(|other| other.column == entry.column)
    });
    if node.has_or() || twice {
        // Every leaf is a condition, so the tree has members.
        return node
            .tree()
            .map(Parsed::Tree)
            .ok_or(Problem::MissingCondition);
    }
    Ok(Parsed::Row(entries))
}

/// What the input asks for next, read as a state: a column, then an operator,
/// then a value, then a joining word — and after that a column again. The text
/// is what has been typed of the next word.
#[derive(Debug, PartialEq, Eq)]
enum Next<'a> {
    /// Part of a column name; empty where a clause begins.
    Column(&'a str),
    /// A column and whitespace after it: the operator is next.
    Operator(&'a str),
    /// A complete condition: the start of a joining word, possibly nothing.
    Join(&'a str),
    /// A value being typed: of `column`, from byte `from` of the input (after
    /// the opening quote of a quoted one). `join` is the word begun after a
    /// word of it that could also start a joining word, or empty.
    Value {
        column: &'a str,
        from: usize,
        quoted: bool,
        join: &'a str,
    },
    /// Input that is no expression, or a value not to be continued.
    Nothing,
}

/// Reads the input to its end and says what comes next.
///
/// It reads a value as the parser does — in quotes it is taken whole,
/// parentheses that pair up inside it are its own, a joining word ends it — so
/// a joining word inside a quoted value is part of the value.
fn next<'a>(input: &'a str, joins: &[(String, bool)]) -> Next<'a> {
    let mut at = 0;
    let mut depth = 0usize;
    loop {
        // A clause: parentheses opened, a column, an operator, a value.
        let rest = input[at..].trim_start_matches(|c: char| c == '(' || c.is_whitespace());
        let from = input.len() - rest.len();
        depth += input[at..from].matches('(').count();
        let word = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        if word == 0 {
            return if rest.is_empty() {
                Next::Column("")
            } else {
                Next::Nothing
            };
        }
        let column = &rest[..word];
        let after_column = &rest[word..];
        if after_column.is_empty() {
            return Next::Column(column);
        }
        let operator = after_column.trim_start();
        if operator.is_empty() {
            return Next::Operator(column);
        }
        let Some((symbol, _)) = OPERATORS
            .iter()
            .find(|(symbol, _)| operator.starts_with(symbol))
        else {
            return Next::Nothing;
        };
        let value = operator[symbol.len()..].trim_start();
        let from = input.len() - value.len();

        at = if let Some(quoted) = value.strip_prefix('"') {
            match quoted.find('"') {
                Some(length) => from + length + 2,
                // A quote not yet closed: still the value.
                None => {
                    return Next::Value {
                        column,
                        from: from + 1,
                        quoted: true,
                        join: "",
                    };
                }
            }
        } else {
            let mut open = 0usize;
            let mut end = None;
            for (offset, c) in value.char_indices() {
                match c {
                    '(' => open += 1,
                    ')' if open > 0 => open -= 1,
                    ')' => {
                        end = Some(from + offset);
                        break;
                    }
                    c if c.is_whitespace()
                        && join_at(input, from + offset + c.len_utf8(), joins).is_some() =>
                    {
                        end = Some(from + offset);
                        break;
                    }
                    _ => {}
                }
            }
            if let Some(end) = end {
                end
            } else {
                // The value runs to the end. A joining word can be begun after
                // a word of it, once whitespace stands before it — and not
                // inside a parenthesis, nor on a value not yet begun.
                let tail = value.trim_end();
                let last = tail.rsplit(char::is_whitespace).next().unwrap_or("");
                return if open > 0 {
                    Next::Nothing
                } else if tail.is_empty() {
                    // The value is typed from the whitespace after its
                    // operator on, not from the operator itself.
                    if operator[symbol.len()..].len() > value.len() {
                        Next::Value {
                            column,
                            from,
                            quoted: false,
                            join: "",
                        }
                    } else {
                        Next::Nothing
                    }
                } else if value.len() > tail.len() {
                    Next::Join("")
                } else {
                    Next::Value {
                        column,
                        from,
                        quoted: false,
                        join: if last.len() < tail.len() && last.chars().all(char::is_alphanumeric)
                        {
                            last
                        } else {
                            ""
                        },
                    }
                };
            }
        };

        // After the value: parentheses closed, then a joining word.
        loop {
            let rest = input[at..].trim_start();
            let skipped = input.len() - at - rest.len();
            if let Some(more) = rest.strip_prefix(')') {
                if depth == 0 {
                    return Next::Nothing;
                }
                depth -= 1;
                at = input.len() - more.len();
                continue;
            }
            if rest.is_empty() {
                return Next::Join("");
            }
            if let Some((_, length)) = join_at(input, at + skipped, joins) {
                at += skipped + length;
                break;
            }
            return if skipped > 0 && rest.chars().all(char::is_alphanumeric) {
                Next::Join(rest)
            } else {
                Next::Nothing
            };
        }
    }
}

/// What is offered: a column, an operator or a joining word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Column,
    Operator,
    Join,
    /// A value of the column, as its facet lists it.
    Value,
}

impl Kind {
    /// The word an option carries as `data-kind`.
    pub fn token(self) -> &'static str {
        match self {
            Kind::Column => "column",
            Kind::Operator => "operator",
            Kind::Join => "join",
            Kind::Value => "value",
        }
    }

    /// [`Kind::token`] read back; anything unknown is a column.
    pub fn from_token(token: Option<&str>) -> Self {
        match token {
            Some("operator") => Kind::Operator,
            Some("join") => Kind::Join,
            Some("value") => Kind::Value,
            _ => Kind::Column,
        }
    }
}

/// One suggestion: the text that taking it puts into the input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    pub kind: Kind,
    pub text: String,
}

/// The operators in the order they are offered, as a reader types them.
const OFFERED: [&str; 8] = ["=", "\u{2260}", ">", "\u{2265}", "<", "\u{2264}", "~", "^"];

/// What the suggestions need to know of the columns.
pub struct Columns<'a> {
    pub schema: &'a Schema,
    /// The columns shown, by name.
    pub shown: &'a [String],
    /// As for [`parse_for`]: a lookup column takes `=` and `≠` only.
    pub lookups: &'a [String],
    /// As for [`Typing::ignore_case`].
    pub ignore_case: &'a [String],
    /// The values the page already knows of a column, as an expression
    /// writes them: what its list facet loaded. A column that is not here —
    /// no facet, not loaded yet — gets no values; nothing is asked for them.
    pub values: &'a [(String, Vec<String>)],
}

/// Most distinct values a column can have and still offer them: a list of
/// more is not "few", and a cut-off one would say less than the column has.
pub const MAX_VALUES: usize = 50;

/// What is said instead of values where none can be listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hint {
    /// A date is written `YYYY-MM-DD`.
    Date,
}

/// The values of a column that can be offered: those its facet loaded, if
/// there are few of them, for a type whose values are written as they are
/// stored; a bool has two, always.
fn values_of<'a>(columns: &'a Columns, column: &str) -> &'a [String] {
    const NONE: &[String] = &[];
    let Some(field) = columns.schema.field(column) else {
        return NONE;
    };
    let lookup = columns.lookups.iter().any(|name| name == column);
    match field.data_type {
        DataType::Utf8 | DataType::Int64 | DataType::Float64 | DataType::Decimal { .. }
            if !lookup =>
        {
            columns
                .values
                .iter()
                .find(|(name, _)| name == column)
                .map(|(_, values)| values.as_slice())
                .filter(|values| values.len() <= MAX_VALUES)
                .unwrap_or(NONE)
        }
        _ => NONE,
    }
}

/// Whether `value`, typed unquoted and followed by a space, is read by the
/// parser as exactly this value: it does not begin with a quote, has no
/// whitespace at its ends, no parenthesis left open or closed too many, and no
/// joining word after whitespace inside it.
fn reads_whole(value: &str, joins: &[(String, bool)]) -> bool {
    if value.is_empty() || value.starts_with('"') || value.trim() != value {
        return false;
    }
    let text = format!("{value} ");
    let mut open = 0usize;
    for (at, c) in text.char_indices() {
        match c {
            '(' => open += 1,
            ')' if open > 0 => open -= 1,
            ')' => return false,
            c if c.is_whitespace() && join_at(&text, at + c.len_utf8(), joins).is_some() => {
                return false;
            }
            _ => {}
        }
    }
    open == 0
}

/// `value` as it is written into an expression: bare where the parser reads it
/// whole, in double quotes where it does not (or where the reader opened a
/// quote). A value with a `"` in it cannot be quoted: `None`.
fn written(value: &str, joins: &[(String, bool)], quoted: bool) -> Option<String> {
    if value.is_empty() {
        return None;
    }
    if !quoted && reads_whole(value, joins) {
        return Some(value.to_owned());
    }
    (!value.contains('"')).then(|| format!("\"{value}\""))
}

/// What the input can be continued with.
///
/// * a bare word where a clause begins — the shown columns it is the start of;
/// * a complete column and whitespace — the operators its type takes, by the
///   parser's own rule (a bool takes `=` and `≠`, a lookup column too);
/// * a complete condition and whitespace, or a word begun after it — the
///   joining words of the page: `and`, and `or` when `or_word` is given.
///
/// * a value being typed — after the operator and whitespace, or begun — the
///   column's values that begin with it, in any case: a bool's two, or those
///   its facet loaded ([`Columns::values`], at most [`MAX_VALUES`]). `~` and
///   `^` get the same: a value is a good start for either. A value is offered
///   as typed in the list and written quoted by [`complete`] where it must be.
///
/// A word begun after a word of a value can be a joining word as well.
pub fn suggestions(
    input: &str,
    and_word: &str,
    or_word: Option<&str>,
    columns: &Columns,
) -> Vec<Suggestion> {
    let mut offered = Vec::new();
    match next(input, &joins(and_word, or_word)) {
        Next::Column(last) if !last.is_empty() => offered.extend(
            columns
                .shown
                .iter()
                .filter(|name| name.starts_with(last) && name.as_str() != last)
                .map(|name| (Kind::Column, name.clone())),
        ),
        Next::Operator(column) => {
            if let Some(field) = columns.schema.field(column) {
                let lookup = columns.lookups.iter().any(|name| name == column);
                let ignore_case = columns.ignore_case.iter().any(|name| name == column);
                offered.extend(
                    OFFERED
                        .iter()
                        .filter(|symbol| {
                            takes(field.data_type, lookup, token_of(symbol, ignore_case))
                        })
                        .map(|symbol| (Kind::Operator, (*symbol).to_owned())),
                );
            }
        }
        Next::Join(last) => offered.extend(join_words(and_word, or_word, last)),
        Next::Value {
            column, from, join, ..
        } => {
            let typed = input[from..].to_lowercase();
            let joins = joins(and_word, or_word);
            let bool_values = ["true".to_owned(), "false".to_owned()];
            let values = match columns.schema.field(column).map(|field| field.data_type) {
                Some(DataType::Bool) => bool_values.as_slice(),
                _ => values_of(columns, column),
            };
            offered.extend(
                values
                    .iter()
                    .filter(|value| {
                        value.to_lowercase().starts_with(&typed) && value.as_str() != &input[from..]
                    })
                    .filter(|value| written(value, &joins, false).is_some())
                    .map(|value| (Kind::Value, value.clone())),
            );
            if !join.is_empty() {
                offered.extend(join_words(and_word, or_word, join));
            }
        }
        _ => {}
    }
    offered
        .into_iter()
        .map(|(kind, text)| Suggestion { kind, text })
        .collect()
}

/// The joining words of the page that begin with `last` and are not it.
fn join_words<'a>(
    and_word: &'a str,
    or_word: Option<&'a str>,
    last: &str,
) -> impl Iterator<Item = (Kind, String)> + 'a {
    let last = last.to_lowercase();
    [Some(and_word), or_word]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|word| !word.is_empty())
        .filter(move |word| {
            let word = word.to_lowercase();
            word.starts_with(&last) && word != last
        })
        .map(|word| (Kind::Join, word.to_owned()))
}

/// What is said where a value is typed that cannot be listed: a date.
pub fn hint(input: &str, and_word: &str, or_word: Option<&str>, columns: &Columns) -> Option<Hint> {
    let Next::Value { column, .. } = next(input, &joins(and_word, or_word)) else {
        return None;
    };
    match columns.schema.field(column)?.data_type {
        DataType::Date => Some(Hint::Date),
        _ => None,
    }
}

/// The input with what was begun of the next word replaced by `suggestion` and
/// a space — what taking a suggestion does. Where nothing was begun the word
/// is set apart from what came before by a space.
pub fn complete(
    input: &str,
    and_word: &str,
    or_word: Option<&str>,
    suggestion: &Suggestion,
) -> String {
    let joins = joins(and_word, or_word);
    let (keep, separator) = match next(input, &joins) {
        Next::Value { from, quoted, .. } if suggestion.kind == Kind::Value => {
            // What was begun is replaced, a quote the reader opened with it.
            let text = written(&suggestion.text, &joins, quoted)
                .unwrap_or_else(|| suggestion.text.clone());
            return format!("{}{text} ", &input[..from - usize::from(quoted)]);
        }
        Next::Value { join, .. } if !join.is_empty() => (&input[..input.len() - join.len()], ""),
        Next::Column(last) | Next::Join(last) if !last.is_empty() => {
            (&input[..input.len() - last.len()], "")
        }
        _ if input.is_empty() || input.ends_with(char::is_whitespace) => (input, ""),
        _ => (input, " "),
    };
    format!("{keep}{separator}{} ", suggestion.text)
}

/// Free text as a filter: `contains` on every shown text column, or-ed.
///
/// On values, not display (phase E). It ignores case (`icontains`, S5a) — except
/// on the columns named in `exact`, whose capitals count (issue #625).
pub fn free_text(text: &str, schema: &Schema, exact: &[String]) -> Option<FilterExpr> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let mut parts: Vec<FilterExpr> = schema
        .fields()
        .iter()
        .filter(|field| field.data_type == DataType::Utf8)
        .filter_map(|field| FieldName::new(field.name.as_str()).ok())
        .map(|field| FilterExpr::Cmp {
            op: if exact.iter().any(|name| name == field.as_str()) {
                CmpOp::Contains
            } else {
                CmpOp::IContains
            },
            field,
            value: opengrid_json::Json::String(text.to_owned()),
        })
        .collect();
    match parts.len() {
        0 => None,
        1 => parts.pop(),
        _ => Some(FilterExpr::Or(parts)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opengrid_json::{Json, ToJson, json};
    use opengrid_types::Field;

    fn schema() -> Schema {
        Schema::new(vec![
            Field::new(FieldName::new("customer").unwrap(), DataType::Utf8),
            Field::new(FieldName::new("country").unwrap(), DataType::Utf8),
            Field::new(FieldName::new("amount").unwrap(), DataType::Int64),
            Field::new(FieldName::new("ordered_on").unwrap(), DataType::Date),
            Field::new(FieldName::new("active").unwrap(), DataType::Bool),
        ])
    }

    fn columns() -> Vec<String> {
        ["customer", "country", "amount", "ordered_on", "active"]
            .iter()
            .map(|name| (*name).to_owned())
            .collect()
    }

    fn entry(column: &str, op: &str, value: &str) -> FilterEntry {
        FilterEntry {
            column: column.to_owned(),
            op: FilterOp::parse(op).unwrap(),
            value: value.to_owned(),
        }
    }

    /// An expression with the English words, as the row's entries.
    fn row(input: &str) -> Result<Vec<FilterEntry>, Problem> {
        match parse(input, "and", Some("or"), &schema())? {
            Parsed::Row(entries) => Ok(entries),
            Parsed::Tree(tree) => panic!("{input:?} is a tree: {}", tree.to_json()),
        }
    }

    /// An expression with the English words, as the nested filter's JSON.
    fn tree(input: &str) -> Json {
        match parse(input, "and", Some("or"), &schema()) {
            Ok(Parsed::Tree(tree)) => tree.to_json(),
            other => panic!("{input:?} is no tree: {other:?}"),
        }
    }

    fn problem(input: &str) -> Problem {
        parse(input, "and", Some("or"), &schema()).expect_err(input)
    }

    fn is(column: &str, op: &str, value: impl Into<Json>) -> Json {
        json!({ "field": column, "op": op, "value": value.into() })
    }

    /// A lookup column is compared by its key, with `=` and `≠` only
    /// (issue #326): `~` on it is the wrong operator, as in its filter field —
    /// in a nested expression too.
    #[test]
    fn a_lookup_column_takes_is_and_is_not() {
        let lookups = ["customer".to_owned()];
        let parse = |input: &str| parse_for(input, "and", Some("or"), &schema(), &lookups);
        assert_eq!(
            parse("customer != A1"),
            Ok(Parsed::Row(vec![entry("customer", "ne", "A1")]))
        );
        let wrong = Err(Problem::WrongOperator {
            column: "customer".to_owned(),
            operator: "~".to_owned(),
        });
        assert_eq!(parse("customer ~ lph"), wrong);
        assert_eq!(parse("country = DE or (customer ~ lph)"), wrong);
        assert!(matches!(
            parse("customer = A1 or customer = B2"),
            Ok(Parsed::Tree(_))
        ));
        // The other columns are what they were.
        assert!(parse("country ~ D").is_ok());
    }

    /// A scaled integer column is written as the scaled number and kept as the
    /// stored integer (issue #537): `amount >= 5` on cents is 500, in the page's
    /// notation, in a nested expression too; what is refused is named as typed.
    #[test]
    fn a_scaled_column_is_written_in_its_scale_and_kept_as_the_stored_integer() {
        let scales = [("amount".to_owned(), 2)];
        let typing = Typing {
            scales: &scales,
            notation: Notation {
                decimal: ',',
                group: Some('.'),
            },
            ignore_case: &[],
        };
        let parse = |input: &str| parse_typed(input, "and", Some("or"), &schema(), &[], &typing);
        assert_eq!(
            parse("amount >= 5"),
            Ok(Parsed::Row(vec![entry("amount", "gte", "500")]))
        );
        assert_eq!(
            parse("amount = 1.234,5 and country = DE"),
            Ok(Parsed::Row(vec![
                entry("amount", "eq", "123450"),
                entry("country", "eq", "DE")
            ]))
        );
        let Ok(Parsed::Tree(tree)) = parse("amount < 1,5 or amount > 10") else {
            panic!("an or is a tree");
        };
        assert_eq!(
            tree.to_json(),
            json!({ "or": [
                { "field": "amount", "op": "lt", "value": 150 },
                { "field": "amount", "op": "gt", "value": 1000 },
            ] })
        );
        // More decimals than the scale are refused, by what was typed.
        assert_eq!(
            parse("amount > 1,234"),
            Err(Problem::WrongValue {
                column: "amount".to_owned(),
                value: "1,234".to_owned()
            })
        );
        // The other integer columns are what they were: whole numbers.
        let other = parse_typed(
            "amount >= 5",
            "and",
            Some("or"),
            &schema(),
            &[],
            &Typing::default(),
        );
        assert_eq!(other, Ok(Parsed::Row(vec![entry("amount", "gte", "5")])));
    }

    #[test]
    fn the_prototype_example_becomes_two_filter_row_entries() {
        assert_eq!(
            parse(
                "country = DE und amount \u{2265} 10",
                "und",
                Some("oder"),
                &schema()
            ),
            Ok(Parsed::Row(vec![
                entry("country", "eq", "DE"),
                entry("amount", "gte", "10")
            ]))
        );
    }

    #[test]
    fn the_english_word_works_on_a_translated_page_too() {
        assert_eq!(
            parse(
                "country = DE and amount >= 10",
                "und",
                Some("oder"),
                &schema()
            ),
            Ok(Parsed::Row(vec![
                entry("country", "eq", "DE"),
                entry("amount", "gte", "10")
            ]))
        );
        let german = parse(
            "country = DE oder amount >= 10",
            "und",
            Some("oder"),
            &schema(),
        );
        let english = parse(
            "country = DE or amount >= 10",
            "und",
            Some("oder"),
            &schema(),
        );
        assert!(matches!(german, Ok(Parsed::Tree(_))));
        assert_eq!(german, english);
    }

    /// The pivot's field joins with `and` alone: there `or` is a word of a
    /// value, as it always was, and nothing becomes a tree.
    #[test]
    fn without_an_or_word_nothing_joins_with_or() {
        assert_eq!(
            parse(
                "customer = this or that and amount > 1",
                "and",
                None,
                &schema()
            ),
            Ok(Parsed::Row(vec![
                entry("customer", "eq", "this or that"),
                entry("amount", "gt", "1")
            ]))
        );
    }

    #[test]
    fn an_operator_needs_no_spaces() {
        assert_eq!(row("amount>=10"), Ok(vec![entry("amount", "gte", "10")]));
        assert_eq!(
            row("customer~lph"),
            Ok(vec![entry("customer", "contains", "lph")])
        );
    }

    #[test]
    fn three_clauses() {
        let got = row("country != US and amount < 5 and customer ^ Al").unwrap();
        assert_eq!(got.len(), 3);
        assert_eq!(got[2], entry("customer", "starts_with", "Al"));
    }

    #[test]
    fn what_does_not_parse_is_named() {
        assert_eq!(problem(""), Problem::MissingCondition);
        assert_eq!(
            problem("country"),
            Problem::MissingValue("country".to_owned())
        );
        assert_eq!(
            problem("country ="),
            Problem::MissingValue("country".to_owned())
        );
        assert_eq!(
            problem("nope = 1"),
            Problem::UnknownColumn("nope".to_owned())
        );
        assert_eq!(
            problem("amount ~ 1"),
            Problem::WrongOperator {
                column: "amount".to_owned(),
                operator: "~".to_owned()
            }
        );
        assert_eq!(
            problem("amount > abc"),
            Problem::WrongValue {
                column: "amount".to_owned(),
                value: "abc".to_owned()
            }
        );
        // In the second half of an `or`, and inside parentheses, too.
        assert_eq!(
            problem("country = DE or nope = 1"),
            Problem::UnknownColumn("nope".to_owned())
        );
        assert_eq!(
            problem("(country = DE or amount > abc)"),
            Problem::WrongValue {
                column: "amount".to_owned(),
                value: "abc".to_owned()
            }
        );
    }

    /// The filter row holds one condition per column. Two on one column
    /// are kept both, as a tree — the row would have to drop one.
    #[test]
    fn two_conditions_on_one_column_are_both_kept() {
        let both = json!({ "and": [is("amount", "gt", 1), is("amount", "lt", 5)] });
        assert_eq!(tree("amount > 1 and amount < 5"), both);
        assert_eq!(tree("(amount > 1) and (amount < 5)"), both);
        // The whole expression goes, not only the column named twice.
        assert_eq!(
            tree("country = DE and amount > 1 and amount < 5"),
            json!({ "and": [is("country", "eq", "DE"), is("amount", "gt", 1), is("amount", "lt", 5)] })
        );
        // One condition per column is the row's, however many columns.
        assert_eq!(
            row("country = DE and amount > 1 and customer ~ Al").map(|entries| entries.len()),
            Ok(3)
        );
        // In the pivot's field too, which knows no `or`.
        assert_eq!(
            parse("amount > 1 and amount < 5", "and", None, &schema()).map(|parsed| match parsed {
                Parsed::Tree(tree) => tree.to_json(),
                Parsed::Row(_) => Json::Null,
            }),
            Ok(both)
        );
    }

    #[test]
    fn an_or_is_the_nested_filter_with_typed_values() {
        assert_eq!(
            tree("country = DE or amount \u{2265} 1000"),
            json!({ "or": [is("country", "eq", "DE"), is("amount", "gte", 1000)] })
        );
        // Both conditions on one column stand: a tree holds what the row cannot.
        assert_eq!(
            tree("amount < 5 or amount > 100"),
            json!({ "or": [is("amount", "lt", 5), is("amount", "gt", 100)] })
        );
    }

    #[test]
    fn and_binds_tighter_than_or() {
        let expected = json!({ "or": [
            is("country", "eq", "DE"),
            { "and": [is("amount", "gt", 1), is("customer", "contains", "Al")] },
        ] });
        assert_eq!(
            tree("country = DE or amount > 1 and customer ~ Al"),
            expected
        );
        // The same, said with parentheses.
        assert_eq!(
            tree("country = DE or (amount > 1 and customer ~ Al)"),
            expected
        );
        // And the other way round, whichever side the `and` stands on.
        assert_eq!(
            tree("amount > 1 and customer ~ Al or country = DE"),
            json!({ "or": [
                { "and": [is("amount", "gt", 1), is("customer", "contains", "Al")] },
                is("country", "eq", "DE"),
            ] })
        );
    }

    #[test]
    fn parentheses_group_against_the_precedence_and_nest() {
        assert_eq!(
            tree("(country = DE or amount > 1) and customer ~ Al"),
            json!({ "and": [
                { "or": [is("country", "eq", "DE"), is("amount", "gt", 1)] },
                is("customer", "contains", "Al"),
            ] })
        );
        assert_eq!(
            tree("((country = DE or (amount > 1 and (customer ~ Al or customer ~ Be))))"),
            json!({ "or": [
                is("country", "eq", "DE"),
                { "and": [
                    is("amount", "gt", 1),
                    { "or": [is("customer", "contains", "Al"), is("customer", "contains", "Be")] },
                ] },
            ] })
        );
        // Groups of the same kind are one group.
        assert_eq!(
            tree("country = DE or (amount > 1 or customer ~ Al)"),
            json!({ "or": [
                is("country", "eq", "DE"),
                is("amount", "gt", 1),
                is("customer", "contains", "Al"),
            ] })
        );
        // No spaces are needed around a parenthesis, and the words read in any case.
        assert_eq!(
            tree("(country=DE)OR(amount>1)"),
            json!({ "or": [is("country", "eq", "DE"), is("amount", "gt", 1)] })
        );
    }

    /// Parentheses that group nothing change nothing: `and` alone is the row's.
    #[test]
    fn parentheses_around_ands_still_go_to_the_filter_row() {
        assert_eq!(
            row("(country = DE and (amount >= 10))"),
            Ok(vec![
                entry("country", "eq", "DE"),
                entry("amount", "gte", "10")
            ])
        );
        assert_eq!(
            row("(country = DE)"),
            Ok(vec![entry("country", "eq", "DE")])
        );
    }

    #[test]
    fn a_parenthesis_without_its_partner_is_named() {
        assert_eq!(problem("(country = DE or amount > 1"), Problem::Unclosed);
        assert_eq!(problem("country = DE or (amount > 1"), Problem::Unclosed);
        assert_eq!(problem("((country = DE)"), Problem::Unclosed);
        assert_eq!(problem("country = DE or amount > 1)"), Problem::Unopened);
        assert_eq!(problem("(country = DE))"), Problem::Unopened);
        assert_eq!(problem("()"), Problem::MissingCondition);
        assert_eq!(problem("(country = DE or )"), Problem::MissingCondition);
        assert_eq!(
            problem("(country = DE) amount > 1"),
            Problem::MissingJoin("amount > 1".to_owned())
        );
        assert_eq!(
            problem("country = \"DE\" x or amount > 1"),
            Problem::MissingJoin("x or amount > 1".to_owned())
        );
        // A wall of parentheses is refused, not followed to the end of the stack.
        assert_eq!(problem(&"(".repeat(100_000)), Problem::Unclosed);
    }

    #[test]
    fn a_value_keeps_its_own_parentheses_and_quotes_keep_everything() {
        assert_eq!(
            row("customer = Acme (EU) and amount > 1"),
            Ok(vec![
                entry("customer", "eq", "Acme (EU)"),
                entry("amount", "gt", "1")
            ])
        );
        assert_eq!(
            tree("(customer = Acme (EU) or amount > 1)"),
            json!({ "or": [is("customer", "eq", "Acme (EU)"), is("amount", "gt", 1)] })
        );
        assert_eq!(
            tree("customer = \"Rock and Roll\" or customer ~ \":) or (\""),
            json!({ "or": [
                is("customer", "eq", "Rock and Roll"),
                is("customer", "contains", ":) or ("),
            ] })
        );
        // A quote that is not closed is a character, as it always was.
        assert_eq!(
            row("customer ~ 5\" pipe"),
            Ok(vec![entry("customer", "contains", "5\" pipe")])
        );
        assert_eq!(
            row("customer = \"x"),
            Ok(vec![entry("customer", "eq", "\"x")])
        );
        assert_eq!(
            problem("customer = \"\""),
            Problem::MissingValue("customer".to_owned())
        );
    }

    #[test]
    fn a_query_is_told_from_free_text_by_its_start() {
        assert!(looks_like_query("country = DE"));
        assert!(looks_like_query("amount>"));
        assert!(!looks_like_query("Alpha"));
        assert!(!looks_like_query("Alpha Beta"));
        // A typo in the column is still a filter — named by the parser, never
        // quietly searched as text (point 72, E30).
        assert!(looks_like_query("nope = 1"));
        // Parentheses before the first condition do not make it a search.
        assert!(looks_like_query("(country = DE or amount > 1)"));
        assert!(looks_like_query("( (amount>"));
        assert!(!looks_like_query("(Alpha)"));
    }

    /// What is offered for `input`, as `kind:text`, on a page with the words
    /// `und`/`oder`; `lookups` are compared by their key.
    fn offered_with(input: &str, lookups: &[String], ignore_case: &[String]) -> Vec<String> {
        let schema = schema();
        let shown = columns();
        let columns = Columns {
            schema: &schema,
            shown: &shown,
            lookups,
            ignore_case,
            values: &[],
        };
        suggestions(input, "und", Some("oder"), &columns)
            .into_iter()
            .map(|suggestion| {
                let kind = match suggestion.kind {
                    Kind::Column => "column",
                    Kind::Operator => "operator",
                    Kind::Join => "join",
                    Kind::Value => "value",
                };
                format!("{kind}:{}", suggestion.text)
            })
            .collect()
    }

    fn offered(input: &str) -> Vec<String> {
        offered_with(input, &[], &[])
    }

    /// The whole input after taking the first suggestion of `input`.
    fn taken(input: &str) -> String {
        let schema = schema();
        let shown = columns();
        let columns = Columns {
            schema: &schema,
            shown: &shown,
            lookups: &[],
            ignore_case: &[],
            values: &[],
        };
        let first = suggestions(input, "und", Some("oder"), &columns)
            .into_iter()
            .next()
            .unwrap_or_else(|| panic!("{input:?} offers nothing"));
        complete(input, "und", Some("oder"), &first)
    }

    fn operators(of: &[&str]) -> Vec<String> {
        of.iter().map(|sign| format!("operator:{sign}")).collect()
    }

    fn joins_offered() -> Vec<String> {
        vec!["join:und".to_owned(), "join:oder".to_owned()]
    }

    /// The first word of a clause is a column: its prefix gets the shown
    /// columns that begin with it.
    #[test]
    fn a_bare_word_gets_the_columns_it_begins() {
        assert_eq!(offered("c"), ["column:customer", "column:country"]);
        assert_eq!(offered("country = DE und am"), ["column:amount"]);
        assert_eq!(offered("country = DE oder am"), ["column:amount"]);
        assert_eq!(offered("country = DE ODER (am"), ["column:amount"]);
        assert_eq!(offered("((c"), ["column:customer", "column:country"]);
        // A complete column, a clause not begun, a word that is none: nothing.
        assert!(offered("amount").is_empty());
        assert!(offered("").is_empty());
        assert!(offered("country = DE oder ").is_empty());
        assert!(offered("nope ").is_empty());
        assert!(offered("amount foo").is_empty());
    }

    /// After a column and whitespace, the operators its type takes — the
    /// parser's own rule — in the order of the expression's grammar.
    #[test]
    fn a_column_gets_the_operators_its_type_takes() {
        assert_eq!(
            offered("country "),
            operators(&["=", "\u{2260}", ">", "\u{2265}", "<", "\u{2264}", "~", "^"])
        );
        // A number takes no `~` or `^`.
        assert_eq!(
            offered("amount "),
            operators(&["=", "\u{2260}", ">", "\u{2265}", "<", "\u{2264}"])
        );
        assert_eq!(
            offered("ordered_on "),
            operators(&["=", "\u{2260}", ">", "\u{2265}", "<", "\u{2264}"])
        );
        // A bool takes `=` and `≠`.
        assert_eq!(offered("active "), operators(&["=", "\u{2260}"]));
        // A lookup column compares its key: `=` and `≠` only.
        assert_eq!(
            offered_with("customer ", &["customer".to_owned()], &[]),
            operators(&["=", "\u{2260}"])
        );
        // Further on in the expression, and in parentheses.
        assert_eq!(
            offered("country = DE und (active  "),
            operators(&["=", "\u{2260}"])
        );
        assert_eq!(
            offered("country = DE oder active "),
            operators(&["=", "\u{2260}"])
        );
    }

    /// Without loaded values nothing is offered for a value, whatever its state.
    #[test]
    fn a_value_is_not_offered_anything_without_loaded_values() {
        for input in [
            "country =",
            "country = ",
            "country = D",
            "country=DE",
            "amount \u{2265} ",
            "country ~ Acme",
            // A parenthesis of the value that is not closed yet.
            "customer = Acme (EU",
            // A quote not closed yet: everything after it is the value.
            "customer = \"Rock und",
            "customer = \"Rock und ",
            // `and` as the word of a value that is only begun.
            "customer = und",
        ] {
            assert!(offered(input).is_empty(), "{input:?}: {:?}", offered(input));
        }
    }

    /// After a complete condition and whitespace, the page's joining words.
    #[test]
    fn a_condition_gets_the_joining_words_of_the_page() {
        assert_eq!(offered("country = DE "), joins_offered());
        assert_eq!(offered("amount > 1 "), joins_offered());
        assert_eq!(offered("country = DE und amount > 1 "), joins_offered());
        assert_eq!(offered("country = DE oder amount > 1 "), joins_offered());
        // A word begun after the value narrows them, in any case.
        assert_eq!(offered("country = DE u"), ["join:und"]);
        assert_eq!(offered("country = DE O"), ["join:oder"]);
        assert_eq!(
            offered("country = DE und a"),
            ["column:amount", "column:active"]
        );
        // What is already a joining word is not offered again.
        assert!(offered("country = DE und").is_empty());
        // A value that is only begun is not a condition yet.
        assert!(offered("country = DE").is_empty());
        // A value of several words: the join is offered after any of them.
        assert_eq!(offered("customer = Acme Corp "), joins_offered());
        // Without an `or` word, as in the pivot, only `and`.
        let schema = schema();
        let shown = columns();
        let columns = Columns {
            schema: &schema,
            shown: &shown,
            lookups: &[],
            ignore_case: &[],
            values: &[],
        };
        let only: Vec<String> = suggestions("country = DE ", "und", None, &columns)
            .into_iter()
            .map(|suggestion| suggestion.text)
            .collect();
        assert_eq!(only, ["und"]);
    }

    /// The join is read the way the parser reads a value: a quoted value is
    /// taken whole, so a joining word in it is no join and its end is a
    /// complete condition; a parenthesis that pairs up is the value's own.
    #[test]
    fn quotes_and_parentheses_of_a_value_are_read_as_the_parser_reads_them() {
        // The joining word is inside the quotes: still the value.
        assert!(offered("customer = \"Rock und Roll").is_empty());
        // Closed: a complete condition, with or without whitespace after it.
        assert_eq!(offered("customer = \"Rock und Roll\""), joins_offered());
        assert_eq!(offered("customer = \"Rock und Roll\" "), joins_offered());
        // A quoted value with `(` and `)` in it.
        assert_eq!(offered("customer ~ \":)\" "), joins_offered());
        // A quoted value, a join, and the next column is read from there.
        assert_eq!(offered("customer = \"a und b\" und am"), ["column:amount"]);
        assert_eq!(
            offered("customer = \"a und b\" und amount "),
            operators(&["=", "\u{2260}", ">", "\u{2265}", "<", "\u{2264}"])
        );
        // A value whose parentheses pair up is one value.
        assert_eq!(offered("customer = Acme (EU) "), joins_offered());
        assert!(offered("customer = Acme (EU").is_empty());
        // Inside a parenthesis of the value that is still open, a word is the value's.
        assert!(offered("customer = Acme (EU u").is_empty());
        assert!(offered("customer = Acme (EU ").is_empty());
    }

    /// Nested parentheses: a closing one ends the group, and what follows is
    /// read again as the end of a condition.
    #[test]
    fn nested_parentheses_are_followed() {
        assert_eq!(offered("(country = DE)"), joins_offered());
        assert_eq!(offered("(country = DE) "), joins_offered());
        assert_eq!(
            offered("((country = DE) oder (amount > 1)) "),
            joins_offered()
        );
        assert_eq!(
            offered("(country = DE oder amount > 1) und (ac"),
            ["column:active"]
        );
        assert_eq!(
            offered("(country = DE oder (amount > 1 und (active "),
            operators(&["=", "\u{2260}"])
        );
        assert_eq!(
            offered("(country = DE oder (amount > 1 und (active = true) ) "),
            joins_offered()
        );
        // A closing parenthesis nothing opened is no condition's end.
        assert!(offered("country = DE) ").is_empty());
        assert!(offered("(country = DE)) ").is_empty());
        // A word where only a join can stand, and a word that begins one.
        assert!(offered("(country = DE) x").is_empty());
        assert_eq!(offered("(country = DE) o"), ["join:oder"]);
    }

    /// The kind an option carries in the DOM comes back as the same kind: the
    /// grid's and the pivot's field both take a suggestion from its option.
    #[test]
    fn a_kind_survives_its_token() {
        for kind in [Kind::Column, Kind::Operator, Kind::Join, Kind::Value] {
            assert_eq!(Kind::from_token(Some(kind.token())), kind);
        }
        assert_eq!(Kind::Operator.token(), "operator");
        assert_eq!(Kind::from_token(None), Kind::Column);
        assert_eq!(Kind::from_token(Some("other")), Kind::Column);
    }

    /// Without an `or` — the pivot's expression has none — only `and` follows
    /// a condition.
    #[test]
    fn without_an_or_only_and_follows_a_condition() {
        let schema = schema();
        let shown = columns();
        let columns = Columns {
            schema: &schema,
            shown: &shown,
            lookups: &[],
            ignore_case: &[],
            values: &[],
        };
        let texts = |input: &str| -> Vec<String> {
            suggestions(input, "and", None, &columns)
                .into_iter()
                .map(|s| format!("{}:{}", s.kind.token(), s.text))
                .collect()
        };
        assert_eq!(texts("country = DE "), ["join:and"]);
        assert!(texts("country = DE o").is_empty());
        assert_eq!(texts("country = DE a"), ["join:and"]);
    }

    /// What taking a suggestion writes is input the parser accepts as far as
    /// it was written: a column then an operator then a value, joined.
    #[test]
    fn taking_a_suggestion_writes_input_the_parser_reads() {
        assert_eq!(taken("country = DE und am"), "country = DE und amount ");
        assert_eq!(taken("country = DE oder (am"), "country = DE oder (amount ");
        // An operator after the column's space.
        assert_eq!(taken("country "), "country = ");
        assert_eq!(taken("amount "), "amount = ");
        // The sign is the Unicode one; the parser reads it as `!=`.
        let schema = schema();
        let shown = columns();
        let columns = Columns {
            schema: &schema,
            shown: &shown,
            lookups: &[],
            ignore_case: &[],
            values: &[],
        };
        let sign = |input: &str, at: usize| {
            let all = suggestions(input, "und", Some("oder"), &columns);
            complete(input, "und", Some("oder"), &all[at])
        };
        let not_equal = sign("country ", 1);
        assert_eq!(not_equal, "country \u{2260} ");
        assert_eq!(
            row(&format!("{not_equal}DE")),
            Ok(vec![entry("country", "ne", "DE")])
        );
        let at_least = sign("amount ", 3);
        assert_eq!(
            row(&format!("{at_least}10")),
            Ok(vec![entry("amount", "gte", "10")])
        );
        // A join after a value, with the space it needs, or one begun.
        assert_eq!(taken("country = DE "), "country = DE und ");
        assert_eq!(taken("country = DE u"), "country = DE und ");
        assert_eq!(
            taken("customer = \"Rock und Roll\""),
            "customer = \"Rock und Roll\" und "
        );
        assert_eq!(taken("(country = DE)"), "(country = DE) und ");
        // And the whole of it reads back, with the English words.
        let joined = complete(
            "country = DE ",
            "and",
            Some("or"),
            &Suggestion {
                kind: Kind::Join,
                text: "or".to_owned(),
            },
        );
        assert_eq!(joined, "country = DE or ");
        assert_eq!(
            tree(&format!("{joined}amount > 1")),
            json!({ "or": [is("country", "eq", "DE"), is("amount", "gt", 1)] })
        );
    }

    /// A character whose lower case is longer than itself must not throw the
    /// clause split off its character boundaries.
    #[test]
    fn a_character_that_grows_when_lower_cased_does_not_break_the_split() {
        assert_eq!(
            row("customer = İstanbul and amount > 1"),
            Ok(vec![
                entry("customer", "eq", "İstanbul"),
                entry("amount", "gt", "1")
            ])
        );
        assert_eq!(row("customer = X AND amount > 1").map(|e| e.len()), Ok(2));
        assert_eq!(
            tree("customer = İİ or amount > 1"),
            json!({ "or": [is("customer", "eq", "İİ"), is("amount", "gt", 1)] })
        );
    }

    /// What the facets loaded, as the element hands it over.
    fn loaded() -> Vec<(String, Vec<String>)> {
        let list = |values: &[&str]| values.iter().map(|v| (*v).to_owned()).collect();
        vec![
            (
                "customer".to_owned(),
                list(&[
                    "Acme",
                    "Alpha Corp",
                    "Rock and Roll",
                    "Rock und Roll",
                    "Acme (EU",
                    "Say \"hi\" and go",
                ]),
            ),
            ("country".to_owned(), list(&["DE", "DK", "US"])),
            ("amount".to_owned(), list(&["1", "20", "25"])),
            ("ordered_on".to_owned(), list(&["2026-01-01"])),
        ]
    }

    fn with_values<T>(
        values: &[(String, Vec<String>)],
        lookups: &[String],
        then: impl FnOnce(&Columns) -> T,
    ) -> T {
        let schema = schema();
        let shown = columns();
        then(&Columns {
            schema: &schema,
            shown: &shown,
            lookups,
            ignore_case: &[],
            values,
        })
    }

    /// The values offered for `input`, in order.
    fn values_offered(input: &str) -> Vec<String> {
        with_values(&loaded(), &[], |columns| {
            suggestions(input, "und", Some("oder"), columns)
                .into_iter()
                .filter(|suggestion| suggestion.kind == Kind::Value)
                .map(|suggestion| suggestion.text)
                .collect()
        })
    }

    /// The input after taking the value `text` where `input` ends.
    fn value_taken(input: &str, text: &str) -> String {
        complete(
            input,
            "und",
            Some("oder"),
            &Suggestion {
                kind: Kind::Value,
                text: text.to_owned(),
            },
        )
    }

    /// After the operator and whitespace, or once a value is begun: the
    /// column's values that begin with it, in any case.
    #[test]
    fn a_value_gets_the_loaded_values_it_begins() {
        assert_eq!(
            values_offered("customer = "),
            [
                "Acme",
                "Alpha Corp",
                "Rock and Roll",
                "Rock und Roll",
                "Acme (EU"
            ]
        );
        assert_eq!(values_offered("country = d"), ["DE", "DK"]);
        assert_eq!(values_offered("country ~ D"), ["DE", "DK"]);
        assert_eq!(values_offered("country ^ us"), ["US"]);
        // A prefix, not a part: `e` is inside `DE` and begins nothing.
        assert!(values_offered("country = e").is_empty());
        assert_eq!(values_offered("country \u{2260} "), ["DE", "DK", "US"]);
        // The operator's own sign is enough to start a value without a space.
        assert_eq!(values_offered("country=D"), ["DE", "DK"]);
        // A value several words long, begun with its first words.
        assert_eq!(values_offered("customer = alpha c"), ["Alpha Corp"]);
        // What stands there verbatim is not offered again; another case is.
        assert_eq!(values_offered("country = DE"), Vec::<String>::new());
        assert_eq!(values_offered("country = de"), ["DE"]);
        // A number, by its prefix.
        assert_eq!(values_offered("amount > 2"), ["20", "25"]);
        // Further on in the expression, and in parentheses.
        assert_eq!(values_offered("country = DE und amount = 2"), ["20", "25"]);
        assert_eq!(
            values_offered("country = DE oder (country = d"),
            ["DE", "DK"]
        );
    }

    /// Where the operator is not yet followed by whitespace or a character, no
    /// value is begun.
    #[test]
    fn a_value_not_begun_gets_nothing() {
        for input in [
            "country=",
            "country =",
            "country",
            "country ",
            "country = DE ",
        ] {
            assert!(values_offered(input).is_empty(), "{input:?}");
        }
    }

    /// A column is offered values only where the page has them: its facet
    /// loaded few of them, and the type is written as stored.
    #[test]
    fn no_values_unless_loaded_few_and_written_as_stored() {
        // Not loaded: no facet, or its answer is not there yet.
        let none = with_values(&[], &[], |columns| {
            suggestions("country = ", "und", Some("oder"), columns)
        });
        assert!(none.is_empty());
        // More than a few: none, not a cut-off list.
        let many: Vec<(String, Vec<String>)> = vec![(
            "country".to_owned(),
            (0..=MAX_VALUES).map(|n| format!("c{n}")).collect(),
        )];
        assert!(
            with_values(&many, &[], |columns| suggestions(
                "country = c",
                "und",
                Some("oder"),
                columns
            ))
            .is_empty()
        );
        let few: Vec<(String, Vec<String>)> = vec![(
            "country".to_owned(),
            (0..MAX_VALUES).map(|n| format!("c{n}")).collect(),
        )];
        assert_eq!(
            with_values(&few, &[], |columns| suggestions(
                "country = c",
                "und",
                Some("oder"),
                columns
            ))
            .len(),
            MAX_VALUES
        );
        // A lookup column is compared by its key: the facet's keys are not
        // what a reader writes.
        let lookup = with_values(&loaded(), &["country".to_owned()], |columns| {
            suggestions("country = ", "und", Some("oder"), columns)
        });
        assert!(lookup.is_empty());
        // A column the schema does not have, and a date, get no values.
        assert!(values_offered("nope = ").is_empty());
        assert!(values_offered("ordered_on = ").is_empty());
    }

    /// A bool has two values and needs no facet.
    #[test]
    fn a_bool_gets_true_and_false() {
        assert_eq!(values_offered("active = "), ["true", "false"]);
        assert_eq!(values_offered("active \u{2260} t"), ["true"]);
        assert_eq!(value_taken("active = f", "false"), "active = false ");
        assert_eq!(
            row("active = false "),
            Ok(vec![entry("active", "eq", "false")])
        );
        assert!(values_offered("active = true").is_empty());
    }

    /// A date is told how it is written, not offered values; the hint holds
    /// while the value is typed and ends with it.
    #[test]
    fn a_date_gets_a_hint_and_no_option() {
        let hint_of = |input: &str| {
            with_values(&loaded(), &[], |columns| {
                (
                    hint(input, "und", Some("oder"), columns),
                    suggestions(input, "und", Some("oder"), columns),
                )
            })
        };
        assert_eq!(hint_of("ordered_on > ").0, Some(Hint::Date));
        assert_eq!(hint_of("ordered_on > 2026-0").0, Some(Hint::Date));
        assert_eq!(
            hint_of("country = DE und (ordered_on = ").0,
            Some(Hint::Date)
        );
        // No option to take: the hint is not a suggestion.
        assert!(hint_of("ordered_on > ").1.is_empty());
        // Not begun, ended, or another column.
        assert_eq!(hint_of("ordered_on >").0, None);
        assert_eq!(hint_of("ordered_on ").0, None);
        assert_eq!(hint_of("ordered_on > 2026-01-01 ").0, None);
        assert_eq!(hint_of("country = ").0, None);
        assert_eq!(hint_of("amount > ").0, None);
    }

    /// A value is written so the parser reads it as the value: bare where it
    /// can be, quoted where a joining word, a parenthesis or a quote of it would
    /// be read otherwise.
    #[test]
    fn a_value_is_written_quoted_where_it_must_be() {
        assert_eq!(
            value_taken("customer = al", "Alpha Corp"),
            "customer = Alpha Corp "
        );
        // The joining words of the page and the English ones.
        assert_eq!(
            value_taken("customer = ro", "Rock und Roll"),
            "customer = \"Rock und Roll\" "
        );
        assert_eq!(
            value_taken("customer = ro", "Rock and Roll"),
            "customer = \"Rock and Roll\" "
        );
        // A parenthesis that does not pair up.
        assert_eq!(
            value_taken("customer = ", "Acme (EU"),
            "customer = \"Acme (EU\" "
        );
        // A value that pairs up its own parentheses stays bare.
        assert_eq!(
            value_taken("customer = ", "Acme (EU)"),
            "customer = Acme (EU) "
        );
        // One that is quoted already by the reader stays quoted.
        assert_eq!(
            value_taken("customer = \"al", "Alpha Corp"),
            "customer = \"Alpha Corp\" "
        );
        // A value with a quote in it that would need quotes cannot be written.
        assert_eq!(
            values_offered("customer = say"),
            Vec::<String>::new(),
            "never offered"
        );
        // And every value offered reads back as exactly that value.
        let all = values_offered("customer = ");
        assert!(!all.is_empty());
        for value in all {
            let input = value_taken("customer = ", &value);
            assert_eq!(
                row(&format!("{input}and amount > 1")),
                Ok(vec![
                    entry("customer", "eq", &value),
                    entry("amount", "gt", "1")
                ]),
                "{input:?}"
            );
        }
    }

    /// A quote the reader opened takes everything to its end as the value, so
    /// joining words and parentheses in it do not end it; taking a value closes
    /// the quote.
    #[test]
    fn a_quoted_value_begun_is_matched_whole() {
        assert_eq!(
            values_offered("customer = \"rock "),
            ["Rock and Roll", "Rock und Roll"]
        );
        assert_eq!(values_offered("customer = \"rock und"), ["Rock und Roll"]);
        assert_eq!(values_offered("customer = \"acme ("), ["Acme (EU"]);
        assert_eq!(
            value_taken("customer = \"rock und", "Rock und Roll"),
            "customer = \"Rock und Roll\" "
        );
        // Inside nested parentheses, after joins.
        assert_eq!(
            value_taken("(country = DE oder (customer = \"rock a", "Rock and Roll"),
            "(country = DE oder (customer = \"Rock and Roll\" "
        );
        // Closed, it is a complete condition again.
        assert!(values_offered("customer = \"Alpha Corp\"").is_empty());
        assert_eq!(offered("customer = \"Alpha Corp\" "), joins_offered());
    }

    /// A word begun after a word of a value stays a joining word too, and
    /// taking either replaces what was begun.
    #[test]
    fn a_word_after_a_value_is_a_value_or_a_join() {
        let both = with_values(&loaded(), &[], |columns| {
            suggestions("customer = Acme o", "und", Some("oder"), columns)
                .into_iter()
                .map(|suggestion| format!("{}:{}", suggestion.kind.token(), suggestion.text))
                .collect::<Vec<_>>()
        });
        assert_eq!(both, ["join:oder"]);
        assert_eq!(taken("customer = Acme o"), "customer = Acme oder ");
        assert_eq!(
            value_taken("customer = alpha c", "Alpha Corp"),
            "customer = Alpha Corp "
        );
        // Nested parentheses and the next clause after a taken value.
        let done = value_taken("(country = d", "DK");
        assert_eq!(done, "(country = DK ");
        assert_eq!(offered(&done), joins_offered());
    }

    #[test]
    fn free_text_is_contains_on_every_text_column() {
        let Some(FilterExpr::Or(parts)) = free_text("Al", &schema(), &[]) else {
            panic!("two text columns are an or");
        };
        assert_eq!(parts.len(), 2);
        assert!(free_text("  ", &schema(), &[]).is_none());
    }

    /// Free text ignores case, except on the columns that are case sensitive
    /// (issue #625).
    #[test]
    fn free_text_ignores_case_except_on_the_exact_columns() {
        let ops = |exact: &[String]| -> Vec<CmpOp> {
            let Some(FilterExpr::Or(parts)) = free_text("Al", &schema(), exact) else {
                panic!("two text columns are an or");
            };
            parts
                .iter()
                .map(|part| match part {
                    FilterExpr::Cmp { op, .. } => *op,
                    other => panic!("a comparison, not {other:?}"),
                })
                .collect()
        };
        assert_eq!(ops(&[]), [CmpOp::IContains, CmpOp::IContains]);
        assert_eq!(
            ops(&["customer".to_owned()]),
            [CmpOp::Contains, CmpOp::IContains]
        );
    }

    /// `~` and `^` follow the grid's case (issue #625): they ignore it on the
    /// columns named, and are exact elsewhere, as the pivot has them.
    #[test]
    fn the_substring_signs_follow_the_columns_case() {
        let parse = |input: &str, ignore_case: &[String]| {
            let typing = Typing {
                ignore_case,
                ..Typing::default()
            };
            match parse_typed(input, "and", Some("or"), &schema(), &[], &typing) {
                Ok(Parsed::Row(entries)) => entries
                    .iter()
                    .map(|entry| entry.op.as_str().to_owned())
                    .collect::<Vec<_>>(),
                other => panic!("one entry, not {other:?}"),
            }
        };
        let folding = ["customer".to_owned()];
        assert_eq!(parse("customer ~ al", &folding), ["icontains"]);
        assert_eq!(parse("customer ^ al", &folding), ["istarts_with"]);
        // The columns not named are exact, so is a grid that is case sensitive.
        assert_eq!(parse("customer ~ al", &[]), ["contains"]);
        assert_eq!(parse("customer ^ al", &[]), ["starts_with"]);
        // Only the substring signs follow it.
        assert_eq!(parse("customer = al", &folding), ["eq"]);
    }
}
