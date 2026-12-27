//! The pivot's model: attribute parsing, the view and its field changes, the sort, and the result read as a table.

use super::*;

/// A comma-separated attribute as a list of names, empties dropped.
pub fn parse_dimensions(raw: Option<&str>) -> Vec<String> {
    raw.unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Builds the pivot request JSON from the host attributes.
///
/// The measures are passed through as they were written: if they are not JSON,
/// or not an array, the element says so instead of sending something the server
/// would reject with a less helpful sentence.
pub fn pivot_json(
    source: &str,
    rows: &[String],
    columns: &[String],
    values: Option<&str>,
    sort: &[PivotOrder],
    filter: Option<&Value>,
) -> Result<String, String> {
    let raw = values.unwrap_or_default().trim();
    if raw.is_empty() {
        return Err("the values attribute is empty: a pivot needs a measure".to_owned());
    }
    let values: Value = opengrid_json::from_str(raw)
        .map_err(|error| format!("the values attribute is not JSON: {error}"))?;
    if !values.is_array() {
        return Err("the values attribute must be a JSON array of measures".to_owned());
    }
    let mut request = json!({
        "source": source,
        "rows": rows,
        "columns": columns,
        "values": values,
    });
    if let Value::Object(object) = &mut request {
        // Only when there is one: a server from before rule P9 reads the rest.
        if !sort.is_empty() {
            object.insert(
                "sort".to_owned(),
                Value::Array(sort.iter().map(PivotOrder::to_json).collect()),
            );
        }
        if let Some(filter) = filter {
            object.insert("filter".to_owned(), filter.clone());
        }
    }
    Ok(request.to_string())
}

/// The `filter` attribute: absent or empty is none; anything but a JSON object
/// is an error the page can fix. What the object says is the engine's to check.
pub fn parse_filter(raw: Option<&str>) -> Result<Option<Value>, String> {
    let raw = raw.unwrap_or_default().trim();
    if raw.is_empty() {
        return Ok(None);
    }
    opengrid_json::from_str::<Value>(raw)
        .ok()
        .filter(Value::is_object)
        .map(Some)
        .ok_or_else(|| "the filter attribute must be a JSON filter object".to_owned())
}

/// The clauses a filter's chips show: the parts of a top-level `and`, or the
/// filter whole.
pub fn clauses(filter: Option<&Value>) -> Vec<Value> {
    match filter {
        None => Vec::new(),
        Some(filter) => match filter["and"].as_array() {
            Some(parts) => parts.clone(),
            None => vec![filter.clone()],
        },
    }
}

/// The filter of `clauses`: none, the one, or their `and`.
pub fn join_clauses(mut clauses: Vec<Value>) -> Option<Value> {
    match clauses.len() {
        0 => None,
        1 => clauses.pop(),
        _ => Some(json!({ "and": Value::Array(clauses) })),
    }
}

/// A clause as a chip says it: `country is DE`, the field by its title and
/// the operator in the page's words. Anything else — an `or`, a `not` — is
/// shown as the page wrote it.
pub fn clause_text(clause: &Value, texts: &GridTexts, look: &dyn PivotLook) -> String {
    let (Some(field), Some(op)) = (clause["field"].as_str(), clause["op"].as_str()) else {
        return clause.to_string();
    };
    let index = crate::shared::FILTER_OPERATORS
        .iter()
        .position(|known| *known == op)
        .unwrap_or(usize::MAX);
    let operator = texts.operator(index, op);
    match &clause["value"] {
        Value::Null => format!("{} {operator}", look.title(field)),
        value => format!(
            "{} {operator} {}",
            look.title(field),
            plain(value).unwrap_or_default()
        ),
    }
}

/// One level's order (rule P9): by its own values, or `by` a measure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PivotOrder {
    /// The row dimension — the level.
    pub field: String,
    /// A measure alias; `None` orders the level by its own values.
    pub by: Option<String>,
    pub descending: bool,
}

impl PivotOrder {
    pub fn to_json(&self) -> Value {
        let direction = if self.descending { "desc" } else { "asc" };
        match &self.by {
            Some(by) => json!({ "field": self.field, "by": by, "direction": direction }),
            None => json!({ "field": self.field, "direction": direction }),
        }
    }

    /// `{ field, by?, direction? }`, or `None` when it is not that.
    fn from_json(value: &Value) -> Option<Self> {
        let object = value.as_object()?;
        let field = object.get("field")?.as_str()?.to_owned();
        let by = match object.get("by") {
            None => None,
            Some(by) => Some(by.as_str()?.to_owned()),
        };
        let descending = match object.get("direction").map(Value::as_str) {
            None => false,
            Some(Some("asc")) => false,
            Some(Some("desc")) => true,
            Some(_) => return None,
        };
        Some(Self {
            field,
            by,
            descending,
        })
    }
}

/// The `sort` attribute as orders. Absent or empty is none; anything that is
/// not a list of `{ field, by?, direction }` is an error the page can fix.
pub fn parse_sort(raw: Option<&str>) -> Result<Vec<PivotOrder>, String> {
    let raw = raw.unwrap_or_default().trim();
    if raw.is_empty() {
        return Ok(Vec::new());
    }
    opengrid_json::from_str::<Value>(raw)
        .ok()
        .and_then(|value| {
            value
                .as_array()?
                .iter()
                .map(PivotOrder::from_json)
                .collect::<Option<Vec<_>>>()
        })
        .ok_or_else(|| {
            "the sort attribute must be a JSON array of { field, by?, direction }".to_owned()
        })
}

/// The `collapsed` attribute as group paths. Absent or empty is none; anything
/// that is not a list of lists is an error the page can fix.
pub fn parse_collapsed(raw: Option<&str>) -> Result<Vec<Vec<Value>>, String> {
    let raw = raw.unwrap_or_default().trim();
    if raw.is_empty() {
        return Ok(Vec::new());
    }
    opengrid_json::from_str::<Value>(raw)
        .ok()
        .and_then(|value| {
            value
                .as_array()?
                .iter()
                .map(|path| path.as_array().cloned())
                .collect::<Option<Vec<_>>>()
        })
        .ok_or_else(|| "the collapsed attribute must be a JSON list of group paths".to_owned())
}

/// The `collapsed` attribute for `paths`; empty when nothing is folded.
pub fn collapsed_attribute(paths: &[Vec<Value>]) -> String {
    if paths.is_empty() {
        return String::new();
    }
    Value::Array(paths.iter().cloned().map(Value::Array).collect()).to_string()
}

/// `paths` with `path` folded if it was open, opened if it was folded.
pub fn toggle_collapsed(paths: &[Vec<Value>], path: &[Value]) -> Vec<Vec<Value>> {
    if paths.iter().any(|folded| folded == path) {
        paths
            .iter()
            .filter(|folded| *folded != path)
            .cloned()
            .collect()
    } else {
        let mut next = paths.to_vec();
        next.push(path.to_vec());
        next
    }
}

/// One of the pivot's three axes, as the toolbar names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Rows,
    Columns,
    Values,
}

impl Axis {
    pub const ALL: [Axis; 3] = [Axis::Rows, Axis::Columns, Axis::Values];

    /// The token in `data-axis`.
    pub fn token(self) -> &'static str {
        match self {
            Axis::Rows => "rows",
            Axis::Columns => "columns",
            Axis::Values => "values",
        }
    }

    pub fn from_token(token: &str) -> Option<Self> {
        Axis::ALL.into_iter().find(|axis| axis.token() == token)
    }
}

/// What the page offers the reader (issue #112): fields to pivot by and
/// measures to add, whole.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offer {
    pub fields: Vec<String>,
    pub measures: Vec<Value>,
}

impl Offer {
    /// The `fields` and `measures` attributes. `measures` that is not a list
    /// of measures is an error the page can fix.
    pub fn from_attributes(fields: Option<&str>, measures: Option<&str>) -> Result<Self, String> {
        let raw = measures.unwrap_or_default().trim();
        let measures = if raw.is_empty() {
            Vec::new()
        } else {
            opengrid_json::from_str::<Value>(raw)
                .ok()
                .and_then(|value| value.as_array().cloned())
                .filter(|list| list.iter().all(is_measure))
                .ok_or_else(|| {
                    "the measures attribute must be a JSON list of { field?, fn, as }".to_owned()
                })?
        };
        Ok(Self {
            fields: parse_dimensions(fields),
            measures,
        })
    }

    /// What the add button of `axis` would offer now: offered, and not in use.
    pub fn open(&self, view: &PivotView, axis: Axis) -> Vec<String> {
        match axis {
            Axis::Values => self
                .measures
                .iter()
                .filter_map(|measure| measure["as"].as_str())
                .filter(|alias| {
                    !view
                        .values
                        .iter()
                        .any(|value| value["as"].as_str() == Some(*alias))
                })
                .map(str::to_owned)
                .collect(),
            Axis::Rows | Axis::Columns => self
                .fields
                .iter()
                .filter(|field| !view.rows.contains(field) && !view.columns.contains(field))
                .cloned()
                .collect(),
        }
    }
}

/// What a reader does in the toolbar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldAction {
    Add(Axis, String),
    Remove(Axis, String),
    /// Moves a field one place, later or earlier.
    Move(Axis, String, bool),
    /// Shows the measure with this alias as a calculation (issue #329), or
    /// as itself again.
    ShowAs(String, Option<Calc>),
}

/// What the measure `value` is shown as: its `calc`, when the contract has it.
pub fn calc_of(value: &Value) -> Option<Calc> {
    value["calc"].as_str().and_then(Calc::from_name)
}

/// The calculated measures among `values`, by alias — what the headers and
/// the export name them by.
pub fn calcs(values: &[Value]) -> Vec<(String, Calc)> {
    values
        .iter()
        .filter_map(|value| Some((value["as"].as_str()?.to_owned(), calc_of(value)?)))
        .collect()
}

/// The calculations a reader is offered for `value` (rule P10): all four for
/// a sum and a count, the running total alone for an average, a smallest and
/// a largest value — a share of those the engine refuses. Whether a smallest
/// or largest value is a number at all, the pivot cannot know without the
/// schema; the engine says so if it is not.
pub fn offered(value: &Value) -> &'static [Calc] {
    match value["fn"].as_str() {
        Some("sum" | "count") => &Calc::ALL,
        Some("avg" | "min" | "max") => &[Calc::RunningTotal],
        _ => &[],
    }
}

/// The names on `axis` of `view`: dimensions, or measure aliases.
pub fn names(view: &PivotView, axis: Axis) -> Vec<String> {
    match axis {
        Axis::Rows => view.rows.clone(),
        Axis::Columns => view.columns.clone(),
        Axis::Values => view
            .values
            .iter()
            .filter_map(|value| value["as"].as_str().map(str::to_owned))
            .collect(),
    }
}

/// The view after `action`, cleaned: a sort that names what is gone goes,
/// and the folded groups go when the rows change — their paths would name
/// other groups.
pub fn apply_field(view: &PivotView, offer: &Offer, action: &FieldAction) -> PivotView {
    let mut next = view.clone();
    let alias_of = |value: &Value| value["as"].as_str().map(str::to_owned);
    match action {
        FieldAction::Add(Axis::Rows, field) => next.rows.push(field.clone()),
        FieldAction::Add(Axis::Columns, field) => next.columns.push(field.clone()),
        FieldAction::Add(Axis::Values, alias) => {
            if let Some(measure) = offer
                .measures
                .iter()
                .find(|measure| alias_of(measure).as_deref() == Some(alias))
            {
                next.values.push(measure.clone());
            }
        }
        FieldAction::Remove(Axis::Rows, field) => next.rows.retain(|name| name != field),
        FieldAction::Remove(Axis::Columns, field) => next.columns.retain(|name| name != field),
        FieldAction::Remove(Axis::Values, alias) => next
            .values
            .retain(|value| alias_of(value).as_deref() != Some(alias)),
        FieldAction::ShowAs(alias, calc) => {
            if let Some(Value::Object(measure)) = next
                .values
                .iter_mut()
                .find(|value| alias_of(value).as_deref() == Some(alias))
            {
                match calc {
                    Some(calc) => measure.insert("calc".to_owned(), calc.as_str()),
                    None => {
                        measure.remove("calc");
                    }
                }
            }
        }
        FieldAction::Move(axis, name, later) => {
            let position = names(&next, *axis).iter().position(|other| other == name);
            if let Some(from) = position {
                let to = if *later {
                    from + 1
                } else {
                    from.wrapping_sub(1)
                };
                let length = names(&next, *axis).len();
                if to < length {
                    match axis {
                        Axis::Rows => next.rows.swap(from, to),
                        Axis::Columns => next.columns.swap(from, to),
                        Axis::Values => next.values.swap(from, to),
                    }
                }
            }
        }
    }
    let aliases = names(&next, Axis::Values);
    next.sort.retain(|order| {
        next.rows.contains(&order.field) && order.by.as_ref().is_none_or(|by| aliases.contains(by))
    });
    if next.rows != view.rows {
        next.collapsed.clear();
    }
    next
}

/// What a header sorts by when the reader presses it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortTarget<'a> {
    /// A row dimension's own values, at its level.
    Dimension(&'a str),
    /// A measure, at every level.
    Measure(&'a str),
}

/// The order after the reader pressed `target` (issue #108).
///
/// A dimension toggles its level between ascending — the default, so its
/// entry goes — and descending; a level ordered by a measure starts again
/// ascending by its values. A measure orders every level by itself: ascending
/// first, descending when it already orders every level ascending.
pub fn next_sort(current: &[PivotOrder], rows: &[String], target: SortTarget) -> Vec<PivotOrder> {
    match target {
        SortTarget::Dimension(field) => {
            let descending = !matches!(
                current.iter().find(|order| order.field == field),
                Some(PivotOrder {
                    by: None,
                    descending: true,
                    ..
                })
            ) && !matches!(
                current.iter().find(|order| order.field == field),
                Some(PivotOrder { by: Some(_), .. })
            );
            let mut next: Vec<PivotOrder> = current
                .iter()
                .filter(|order| order.field != field)
                .cloned()
                .collect();
            if descending {
                next.push(PivotOrder {
                    field: field.to_owned(),
                    by: None,
                    descending: true,
                });
            }
            next
        }
        SortTarget::Measure(measure) => {
            let descending = measure_order(current, rows, measure) == Some(false);
            rows.iter()
                .map(|field| PivotOrder {
                    field: field.clone(),
                    by: Some(measure.to_owned()),
                    descending,
                })
                .collect()
        }
    }
}

/// Whether `measure` orders every level, and which way (`Some(true)` is
/// descending).
pub(super) fn measure_order(
    current: &[PivotOrder],
    rows: &[String],
    measure: &str,
) -> Option<bool> {
    let mut direction = None;
    for field in rows {
        let order = current.iter().find(|order| order.field == *field)?;
        if order.by.as_deref() != Some(measure) || direction.is_some_and(|d| d != order.descending)
        {
            return None;
        }
        direction = Some(order.descending);
    }
    direction
}

/// `aria-sort` of a row dimension's header: its level's order by its values
/// — ascending unless said otherwise — or `none` while a measure orders it.
pub(super) fn dimension_aria_sort(sort: &[PivotOrder], field: &str) -> &'static str {
    match sort.iter().find(|order| order.field == field) {
        None => "ascending",
        Some(PivotOrder { by: Some(_), .. }) => "none",
        Some(PivotOrder {
            descending: true, ..
        }) => "descending",
        Some(_) => "ascending",
    }
}

/// The attributes the view is, in the order [`PivotView::attributes`] writes
/// them. The ones that may be absent are removed rather than written empty.
pub const VIEW_ATTRIBUTES: [(&str, bool); 6] = [
    (ROWS_ATTRIBUTE, false),
    (COLUMNS_ATTRIBUTE, false),
    (VALUES_ATTRIBUTE, false),
    (SORT_ATTRIBUTE, true),
    (COLLAPSED_ATTRIBUTE, true),
    (FILTER_ATTRIBUTE, true),
];

/// The pivot's view (issue #106): what it pivots by and what it measures.
///
/// **The attributes are the view.** `rows`, `columns` and `values` say it on
/// the element, so the view is read from them and written to them — there is
/// no second copy to fall out of step. `sort`, `collapsed` and `filters` join
/// it later.
#[derive(Clone, Debug, PartialEq)]
pub struct PivotView {
    pub rows: Vec<String>,
    pub columns: Vec<String>,
    /// The measures, as the contract's own JSON: `[{ field?, fn, as }]`.
    pub values: Vec<Value>,
    /// Rule P9's orders; empty is every level ascending by its values.
    pub sort: Vec<PivotOrder>,
    /// The folded groups, as their paths (issue #110).
    pub collapsed: Vec<Vec<Value>>,
    /// The filter on the raw rows, as the wire writes it (issue #114).
    pub filter: Option<Value>,
}

impl PivotView {
    /// The view the attributes say. A `values` that does not read as a list
    /// is no measures — the status line already says why.
    pub fn from_attributes(
        rows: Option<&str>,
        columns: Option<&str>,
        values: Option<&str>,
        sort: Option<&str>,
        collapsed: Option<&str>,
        filter: Option<&str>,
    ) -> Self {
        Self {
            rows: parse_dimensions(rows),
            columns: parse_dimensions(columns),
            values: values
                .and_then(|raw| opengrid_json::from_str::<Value>(raw.trim()).ok())
                .and_then(|values| values.as_array().cloned())
                .unwrap_or_default(),
            sort: parse_sort(sort).unwrap_or_default(),
            collapsed: parse_collapsed(collapsed).unwrap_or_default(),
            filter: parse_filter(filter).unwrap_or_default(),
        }
    }

    /// The attributes, in the order of [`VIEW_ATTRIBUTES`].
    pub fn attributes(&self) -> [String; 6] {
        [
            self.rows.join(","),
            self.columns.join(","),
            Value::Array(self.values.clone()).to_string(),
            if self.sort.is_empty() {
                String::new()
            } else {
                Value::Array(self.sort.iter().map(PivotOrder::to_json).collect()).to_string()
            },
            collapsed_attribute(&self.collapsed),
            self.filter
                .as_ref()
                .map(Value::to_string)
                .unwrap_or_default(),
        ]
    }

    pub fn to_json(&self) -> Value {
        json!({
            "rows": self.rows,
            "columns": self.columns,
            "values": Value::Array(self.values.clone()),
            "sort": Value::Array(self.sort.iter().map(PivotOrder::to_json).collect()),
            "collapsed": Value::Array(self.collapsed.iter().cloned().map(Value::Array).collect()),
            "filter": self.filter.clone().unwrap_or(Value::Null),
        })
    }

    /// Reads a view, refusing it whole when any part does not hold — a pivot
    /// that looks restored and is not is the worse failure. A part left out
    /// is empty; a key the pivot does not know yet is ignored.
    pub fn from_json(value: &Value) -> Result<Self, Vec<String>> {
        let Some(object) = value.as_object() else {
            return Err(vec!["the view is not an object".to_owned()]);
        };
        let mut problems = Vec::new();
        let mut names = |key: &str| -> Vec<String> {
            let Some(list) = object.get(key) else {
                return Vec::new();
            };
            let names: Option<Vec<String>> = list.as_array().and_then(|list| {
                list.iter()
                    .map(|name| name.as_str().filter(|name| !name.trim().is_empty()))
                    .map(|name| name.map(str::to_owned))
                    .collect()
            });
            names.unwrap_or_else(|| {
                problems.push(format!("{key} is not a list of field names"));
                Vec::new()
            })
        };
        let rows = names("rows");
        let columns = names("columns");
        let values = match object.get("values") {
            None => Vec::new(),
            Some(list) => match list.as_array() {
                Some(list) if list.iter().all(is_measure) => list.clone(),
                _ => {
                    problems.push("values is not a list of measures { field?, fn, as }".to_owned());
                    Vec::new()
                }
            },
        };
        let sort = match object.get("sort") {
            None => Vec::new(),
            Some(list) => match list
                .as_array()
                .and_then(|list| list.iter().map(PivotOrder::from_json).collect())
            {
                Some(sort) => sort,
                None => {
                    problems.push("sort is not a list of { field, by?, direction }".to_owned());
                    Vec::new()
                }
            },
        };
        let collapsed = match object.get("collapsed") {
            None => Vec::new(),
            Some(list) => match list
                .as_array()
                .and_then(|list| list.iter().map(|path| path.as_array().cloned()).collect())
            {
                Some(paths) => paths,
                None => {
                    problems.push("collapsed is not a list of group paths".to_owned());
                    Vec::new()
                }
            },
        };
        let filter = match object.get("filter") {
            None | Some(Value::Null) => None,
            Some(filter) if filter.is_object() => Some(filter.clone()),
            Some(_) => {
                problems.push("filter is not a filter object".to_owned());
                None
            }
        };
        if problems.is_empty() {
            Ok(Self {
                rows,
                columns,
                values,
                sort,
                collapsed,
                filter,
            })
        } else {
            Err(problems)
        }
    }
}

/// A measure as the contract writes it: `fn` and `as` are names, `field` and
/// `calc` are when they are there. Whether the source has the field, and the
/// contract the calculation, is the engine's to say.
pub(super) fn is_measure(value: &Value) -> bool {
    let Some(measure) = value.as_object() else {
        return false;
    };
    let name = |key: &str| measure.get(key).and_then(Value::as_str).is_some();
    name("fn")
        && name("as")
        && ["field", "calc"].iter().all(|key| {
            measure
                .get(key)
                .is_none_or(|value| value.as_str().is_some())
        })
}

/// How the page wants the pivot to read (issue #104): its titles for fields
/// and measures, and its formats for their values.
///
/// Display only — `get_pivot` exports names and raw values.
pub trait PivotLook {
    /// What the dimension or measure called `name` is called where a reader
    /// reads it.
    fn title(&self, name: &str) -> String;
    /// The text of `value`, a value of the dimension or measure `name`. Never
    /// asked for NULL: a header has its own word for it, a cell is empty.
    fn text(&self, name: &str, value: &Value) -> String;
}

/// Field names and the values' own notation: the look without a page.
pub struct PlainLook;

impl PivotLook for PlainLook {
    fn title(&self, name: &str) -> String {
        name.to_owned()
    }

    fn text(&self, _name: &str, value: &Value) -> String {
        plain(value).unwrap_or_default()
    }
}

/// One generated column: what it stands for, and the measure it holds.
#[derive(Clone, Debug, PartialEq)]
pub struct ColumnHeader {
    /// The column-dimension values, as JSON. Empty when the pivot has no
    /// column dimension.
    pub path: Vec<Value>,
    /// The measure alias.
    pub measure: String,
}

/// A pivot answer, ready to render.
#[derive(Clone, Debug, PartialEq)]
pub struct PivotModel {
    /// The row dimensions, outermost first.
    pub row_dimensions: Vec<String>,
    /// The column dimensions, as the request named them — the answer does not
    /// carry them, and a format of a column dimension needs its name.
    pub column_dimensions: Vec<String>,
    /// The orders the request asked for (rule P9): what the headers say.
    pub sort: Vec<PivotOrder>,
    /// The folded groups (issue #110): their rows below are not drawn.
    pub collapsed: Vec<Vec<Value>>,
    /// Whether every value is a button to the rows behind it (issue #330).
    pub drill_down: bool,
    /// The calculated measures the request asked for, by alias (issue #329):
    /// the answer does not say, and a header names them by what they show.
    pub calcs: Vec<(String, Calc)>,
    pub columns: Vec<ColumnHeader>,
    /// Per row: how many row dimensions are set. See
    /// [`opengrid_pivot::PivotResult::row_levels`] — a subtotal is marked by
    /// this number, never by a NULL.
    pub levels: Vec<u16>,
    /// Per row, one cell per row dimension and then per column, as JSON.
    /// NULL is a value a **header** must not render as nothing (see
    /// [`GridTexts::dimension`]).
    pub rows: Vec<Vec<Value>>,
}

impl PivotModel {
    /// Whether no row of the source is in the answer. The grand total is always
    /// there, so with a row dimension "nothing" is that row alone. Without one
    /// it is all there ever is: then no column value came, and the measures hold
    /// nothing — NULL, or 0 for one of `counts`, the aliases that count.
    pub fn nothing_matched(&self, counts: &[&str]) -> bool {
        if !self.row_dimensions.is_empty() {
            return self.rows.len() <= 1;
        }
        self.columns.iter().all(|column| column.path.is_empty())
            && self.rows.iter().all(|row| {
                row.iter().zip(&self.columns).all(|(value, column)| {
                    value.is_null()
                        || (counts.contains(&column.measure.as_str())
                            && value.as_f64() == Some(0.0))
                })
            })
    }

    /// The group path of row `index`: its dimension values down to its level.
    pub fn path(&self, index: usize) -> &[Value] {
        let level = usize::from(self.levels[index]).min(self.row_dimensions.len());
        &self.rows[index][..level]
    }

    /// Whether row `index` lies inside a folded group — below it, not its
    /// own subtotal, which is what stays.
    pub fn folded(&self, index: usize) -> bool {
        let path = self.path(index);
        self.collapsed
            .iter()
            .any(|folded| folded.len() < path.len() && path[..folded.len()] == folded[..])
    }

    /// How many rows are drawn inside the group at `path`, its subtotal aside.
    pub fn shown_below(&self, path: &[Value]) -> u64 {
        (0..self.rows.len())
            .filter(|&index| {
                let row = self.path(index);
                row.len() > path.len() && row[..path.len()] == *path && !self.folded(index)
            })
            .count() as u64
    }

    /// How many measures repeat under each column value.
    #[cfg(test)]
    pub fn measures(&self) -> usize {
        if self.columns.is_empty() {
            return 0;
        }
        let first = &self.columns[0].path;
        self.columns
            .iter()
            .take_while(|column| &column.path == first)
            .count()
    }

    /// A measure's header: its title, and what it is shown as when it is
    /// calculated — `Quantity · share of row`, joined as a path is.
    pub fn measure_title(&self, look: &dyn PivotLook, texts: &GridTexts, alias: &str) -> String {
        let title = look.title(alias);
        match self.calcs.iter().find(|(measure, _)| measure == alias) {
            Some((_, calc)) => format!("{title} \u{b7} {}", texts.calc(Some(*calc))),
            None => title,
        }
    }

    /// The distinct column-dimension values, in order.
    pub fn groups(&self) -> Vec<&[Value]> {
        let mut groups: Vec<&[Value]> = Vec::new();
        for column in &self.columns {
            if groups.last() != Some(&column.path.as_slice()) {
                groups.push(&column.path);
            }
        }
        groups
    }
}

/// Reads the pivot wire form.
pub fn parse_result(json: &str) -> Result<PivotModel, String> {
    let body: Value = opengrid_json::from_str(json).map_err(|error| error.to_string())?;

    let row_dimensions: Vec<String> = body["row_dimensions"]
        .as_array()
        .ok_or("result has no row_dimensions")?
        .iter()
        .map(|name| name.as_str().unwrap_or_default().to_owned())
        .collect();

    let columns: Vec<ColumnHeader> = body["columns"]
        .as_array()
        .ok_or("result has no columns")?
        .iter()
        .map(|column| ColumnHeader {
            path: column["path"].as_array().cloned().unwrap_or_default(),
            measure: column["measure"].as_str().unwrap_or_default().to_owned(),
        })
        .collect();

    let levels: Vec<u16> = body["levels"]
        .as_array()
        .ok_or("result has no levels")?
        .iter()
        .map(|level| level.as_u64().unwrap_or_default() as u16)
        .collect();

    // The cells are the ordinary result form (E17): column-oriented, so they
    // are transposed here and nowhere else.
    let cells = body["result"]["columns"]
        .as_array()
        .ok_or("result has no cells")?;
    let mut rows = Vec::with_capacity(levels.len());
    for index in 0..levels.len() {
        rows.push(
            cells
                .iter()
                .map(|column| column["values"].get(index).cloned().unwrap_or(Value::Null))
                .collect(),
        );
    }

    // The drawing slices the cells by dimension and by level, and the header by
    // the columns' paths: an answer that does not add up stops here, with a
    // sentence, and not there, with every element on the page (issue #753).
    if cells.len() != row_dimensions.len() + columns.len() {
        return Err(format!(
            "result has {} columns of cells, not one per dimension and column ({})",
            cells.len(),
            row_dimensions.len() + columns.len()
        ));
    }
    if let Some(level) = levels
        .iter()
        .find(|level| usize::from(**level) > row_dimensions.len())
    {
        return Err(format!(
            "result has a row of level {level}, but {} row dimensions",
            row_dimensions.len()
        ));
    }
    if columns
        .iter()
        .any(|column| column.path.len() != columns[0].path.len())
    {
        return Err("result has column paths of different lengths".to_owned());
    }

    Ok(PivotModel {
        row_dimensions,
        column_dimensions: Vec::new(),
        sort: Vec::new(),
        collapsed: Vec::new(),
        drill_down: false,
        calcs: Vec::new(),
        columns,
        levels,
        rows,
    })
}

/// A JSON scalar in its own notation, keeping NULL apart from the empty string.
///
/// A data cell renders both as nothing; a **header** must not (S14 —
/// `""` is not NULL, and an empty header cell is announced as silence).
pub fn plain(value: &Value) -> Option<String> {
    match value {
        Value::Null => None,
        Value::String(text) => Some(text.clone()),
        other => Some(other.to_string()),
    }
}

/// A dimension value as a header: NULL and the empty string keep their words,
/// so a format never blanks a header; every other value is the page's.
pub(super) fn header(look: &dyn PivotLook, texts: &GridTexts, name: &str, value: &Value) -> String {
    match plain(value).as_deref() {
        None | Some("") => texts.dimension(plain(value).as_deref()),
        Some(_) => look.text(name, value),
    }
}

/// The name of the group at `path`, as its header says it: formatted, and
/// NULL and the empty string in their words.
pub fn group_label(
    model: &PivotModel,
    look: &dyn PivotLook,
    texts: &GridTexts,
    path: &[Value],
) -> String {
    match (path.len().checked_sub(1), path.last()) {
        (Some(level), Some(value)) => header(look, texts, &model.row_dimensions[level], value),
        _ => texts.total.clone(),
    }
}

/// What `opengrid-drill-down` says of the cell in row `index` under the
/// generated column `at` (issue #330), or `None` when there is no such cell.
///
/// `query` is the rows behind the cell, as the wire writes a query: the
/// pivot's `source`, and as `filter` the pivot's `own` filter with one clause
/// per dimension the cell lies in — the row dimensions down to the row's
/// level, so a subtotal names fewer and the grand total none, and every column
/// dimension. A NULL group is `is_null` — `eq null` matches nothing (S1) — and
/// the empty string is `eq ""`, a different group (S14). Without a clause
/// there is no `filter`.
pub fn drill_down(
    model: &PivotModel,
    source: &str,
    own: Option<&Value>,
    index: usize,
    at: usize,
) -> Option<Value> {
    let column = model.columns.get(at)?;
    let value = model
        .rows
        .get(index)?
        .get(model.row_dimensions.len() + at)?;
    let row = model.path(index);
    let mut parts = clauses(own);
    for (key, field) in row
        .iter()
        .zip(&model.row_dimensions)
        .chain(column.path.iter().zip(&model.column_dimensions))
    {
        parts.push(match key {
            Value::Null => json!({ "field": field, "op": "is_null" }),
            key => json!({ "field": field, "op": "eq", "value": key.clone() }),
        });
    }
    let mut query = json!({ "source": source });
    if let (Some(filter), Value::Object(object)) = (join_clauses(parts), &mut query) {
        object.insert("filter".to_owned(), filter);
    }
    Some(json!({
        "query": query,
        "row": Value::Array(row.to_vec()),
        "column": Value::Array(column.path.clone()),
        "measure": column.measure.clone(),
        "value": value.clone(),
    }))
}

/// A data cell as text. NULL renders as nothing — there is a value or there
/// is not, and the column header says which column.
pub(super) fn cell(look: &dyn PivotLook, measure: &str, value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        value => look.text(measure, value),
    }
}
