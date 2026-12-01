//! The filter row: reading it into entries, applying them, what a change of an operator or a value does, and the Clear button.

use super::*;

/// Whether `element` sits inside the filter row (and not in the grid table).
pub(super) fn is_filter_control(element: &Element) -> bool {
    element.closest("[data-filter]").ok().flatten().is_some()
}

/// Reads the filter row into [`FilterEntry`]s, one per output column.
///
/// A column's value control in the filter row: the text input, or for a
/// boolean column the choice of *any*, *yes*, *no* (issue #60). Every read
/// and write of a filter value goes through here, so the two cannot drift.
pub(super) enum ValueControl {
    Input(HtmlInputElement),
    Choice(HtmlSelectElement),
}

impl ValueControl {
    /// The control that is shown for column `col`.
    pub(super) fn of(root: &ShadowRoot, col: usize) -> Option<Self> {
        if let Ok(Some(node)) =
            root.query_selector(&format!("select[data-value-col=\"{col}\"]:not([hidden])"))
            && let Ok(choice) = node.dyn_into::<HtmlSelectElement>()
        {
            return Some(Self::Choice(choice));
        }
        root.query_selector(&format!("input[data-col=\"{col}\"]"))
            .ok()
            .flatten()
            .and_then(|node| node.dyn_into::<HtmlInputElement>().ok())
            .map(Self::Input)
    }

    /// The places and the notation of an input that is typed as the scaled
    /// number of a scaled integer column (issue #537): the input says so with
    /// `data-scale`, the notation is the page's.
    fn scaled(input: &HtmlInputElement) -> Option<(u8, opengrid_grid::paste::Notation)> {
        let scale = input.get_attribute("data-scale")?.parse().ok()?;
        let host = input
            .get_root_node()
            .dyn_into::<ShadowRoot>()
            .ok()?
            .host()
            .dyn_into::<HtmlElement>()
            .ok()?;
        Some((scale, paste::notation_of(&host)))
    }

    /// The value the control holds, as the page and the query see it: for a
    /// scaled column the stored integer's text, whatever was typed — text that
    /// cannot be read stays as typed, and the filter refuses it by that.
    pub(super) fn value(&self) -> String {
        match self {
            Self::Input(input) => match Self::scaled(input) {
                Some((scale, notation)) => {
                    opengrid_grid::scaled::stored_text(&input.value(), scale, &notation)
                }
                None => input.value(),
            },
            Self::Choice(choice) => choice.value(),
        }
    }

    /// Shows `value`, which is the stored one: a scaled column's input holds it
    /// as the scaled number, in the page's notation.
    pub(super) fn set_value(&self, value: &str) {
        match self {
            Self::Input(input) => match Self::scaled(input) {
                Some((scale, notation)) => {
                    input.set_value(&opengrid_grid::scaled::typed_text(value, scale, &notation))
                }
                None => input.set_value(value),
            },
            Self::Choice(choice) => {
                choice.set_value(value);
                // A key the lookup does not name — a view saved before the
                // page's map changed — is still the filter: it gets an option
                // of its own, named by the key as a cell names it
                // (issue #326). A boolean's three options are always there.
                if choice.value() != value
                    && let Some(option) = choice
                        .owner_document()
                        .and_then(|document| document.create_element("option").ok())
                {
                    let _ = option.set_attribute("value", value);
                    option.set_text_content(Some(value));
                    let _ = choice.append_child(&option);
                    choice.set_value(value);
                }
            }
        }
    }

    pub(super) fn set_disabled(&self, disabled: bool) {
        match self {
            Self::Input(input) => input.set_disabled(disabled),
            Self::Choice(choice) => choice.set_disabled(disabled),
        }
    }

    pub(super) fn is_disabled(&self) -> bool {
        match self {
            Self::Input(input) => input.disabled(),
            Self::Choice(choice) => choice.disabled(),
        }
    }

    pub(super) fn element(&self) -> &HtmlElement {
        match self {
            Self::Input(input) => input,
            Self::Choice(choice) => choice,
        }
    }
}

/// A column's operator in the filter row: the button inside its field
/// (issue #96). Every read and write of a filter's comparison goes through
/// here, like the value through [`ValueControl`].
pub(super) struct OperatorControl {
    button: HtmlElement,
}

impl OperatorControl {
    pub(super) fn of(root: &ShadowRoot, col: usize) -> Option<Self> {
        root.query_selector(&format!("[part=\"filter-operator\"][data-col=\"{col}\"]"))
            .ok()
            .flatten()
            .and_then(|node| node.dyn_into::<HtmlElement>().ok())
            .map(|button| Self { button })
    }

    /// The comparisons the column's type allows, in the menu's order.
    pub(super) fn allowed(&self) -> Vec<String> {
        self.button
            .get_attribute("data-ops")
            .map(|ops| ops.split_whitespace().map(str::to_owned).collect())
            .unwrap_or_default()
    }

    /// The chosen comparison; before one is chosen, the type's first.
    pub(super) fn value(&self) -> String {
        self.button
            .get_attribute("data-op")
            .filter(|op| !op.is_empty())
            .or_else(|| self.allowed().into_iter().next())
            .unwrap_or_default()
    }

    /// Chooses `op`, and says so: the sign on the button, the words in its
    /// name.
    pub(super) fn set_value(&self, op: &str) {
        let _ = self.button.set_attribute("data-op", op);
        self.button.set_text_content(Some(grid::operator_glyph(op)));
        let Some(host) = self
            .button
            .get_root_node()
            .dyn_into::<ShadowRoot>()
            .ok()
            .and_then(|root| root.host().dyn_into::<HtmlElement>().ok())
        else {
            return;
        };
        let texts = texts(&host);
        let column = self
            .button
            .get_attribute("data-col")
            .and_then(|col| col.parse::<usize>().ok())
            .and_then(|col| columns_of(&host).get(col).cloned())
            .unwrap_or_default();
        let word = operator_word(&texts, op);
        let _ = self.button.set_attribute(
            "aria-label",
            &format!("{}: {}", texts.operator_label(&column), word),
        );
        // The sign alone is terse: the empty field says the comparison in
        // words too. Not a label — the field has its name — a hint.
        if let Some(col) = self.button.get_attribute("data-col")
            && let Some(root) = host.shadow_root()
            && let Ok(Some(input)) = root.query_selector(&format!("input[data-col=\"{col}\"]"))
        {
            let _ = input.set_attribute("placeholder", &word);
        }
    }

    /// Back to the type's default: the first comparison it allows, or — while
    /// the type is not known yet — none chosen, so the first result picks it.
    pub(super) fn reset(&self) {
        match self.allowed().into_iter().next() {
            Some(first) => self.set_value(&first),
            None => {
                let _ = self.button.remove_attribute("data-op");
            }
        }
    }

    pub(super) fn element(&self) -> &HtmlElement {
        &self.button
    }
}

/// The word for `op`, as the menu and the button's name say it.
pub(super) fn operator_word(texts: &crate::texts::GridTexts, op: &str) -> String {
    let index = crate::shared::FILTER_OPERATORS
        .iter()
        .position(|candidate| *candidate == op)
        .unwrap_or(0);
    texts.operator(index, op)
}

/// The operator `select` and value `input` are ordinary form controls; a missing
/// control (should not happen after the skeleton) falls back to `eq`/empty.
pub(super) fn read_filter_entries(root: &ShadowRoot, columns: &[String]) -> Vec<FilterEntry> {
    columns
        .iter()
        .enumerate()
        .map(|(col, column)| {
            let op = OperatorControl::of(root, col)
                .map(|operator| operator.value())
                .unwrap_or_default();
            let value = ValueControl::of(root, col)
                .map(|control| control.value())
                .unwrap_or_default();
            FilterEntry {
                column: column.clone(),
                op: grid::FilterOp::parse(&op).unwrap_or(grid::FilterOp::Cmp(CmpOp::Eq)),
                value,
            }
        })
        .collect()
}

/// Applies the filter row: builds the `filter` expression, returns to the first
/// window and re-runs the query without moving focus (it stays in the control
/// the user typed into).
///
/// An input the column cannot hold does **not** become a query (point 51). It
/// lands in the status line instead, which is announced — the user typed it, so
/// the user hears about it, rather than the engine answering with a validation
/// error about a value nobody can see.
pub(super) fn apply_filters(host: &HtmlElement) {
    apply_filters_with(host, false);
}

/// Text typed into a filter field filters from this many characters on, unless
/// the page says `filter-min-chars` (issue #571). Three: one or two letters
/// match nearly every row, and on a source far away each one is a query.
const DEFAULT_MIN_CHARS: usize = 3;
/// How long the typing rests before the filter runs, in ms, unless the page
/// says `filter-delay`.
const DEFAULT_DELAY_MS: i32 = 250;

fn attribute_number<T: std::str::FromStr>(host: &HtmlElement, name: &str, default: T) -> T {
    host.get_attribute(name)
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(default)
}

thread_local! {
    /// The timer of each grid whose filter waits for the typing to rest.
    static FILTER_TIMERS: RefCell<HashMap<u32, i32>> = RefCell::new(HashMap::new());
}

/// Takes back the timer of `host`'s waiting filter, if there is one.
fn cancel_filter_timer(host: &HtmlElement) {
    let Some(id) = host::existing_id(host) else {
        return;
    };
    if let Some(timer) = FILTER_TIMERS.with(|timers| timers.borrow_mut().remove(&id))
        && let Some(window) = web_sys::window()
    {
        window.clear_timeout_with_handle(timer);
    }
}

/// Whether the text typed into column `col`'s filter field is too short to
/// filter by: a text field with something in it, but fewer than `min`
/// characters. Numbers, dates and choices have no such floor.
fn too_short(root: &ShadowRoot, col: usize, min: usize) -> bool {
    match ValueControl::of(root, col) {
        Some(ValueControl::Input(input)) => {
            input.type_() == "text"
                && !input.value().is_empty()
                && input.value().chars().count() < min
        }
        _ => false,
    }
}

/// Typing in a filter field (issue #571): the filter follows once the typing
/// has rested `filter-delay` ms, from `filter-min-chars` characters on for
/// text. `Enter` still applies at once, whatever the length.
pub(super) fn on_filter_input(event: Event) {
    let Some(root) = current_shadow_root(&event) else {
        return;
    };
    let Some(target) = event
        .target()
        .and_then(|node| node.dyn_into::<Element>().ok())
    else {
        return;
    };
    if target.get_attribute("data-col").is_none()
        || target.closest("[part=\"filter\"]").ok().flatten().is_none()
    {
        return;
    }
    let Ok(host) = root.host().dyn_into::<HtmlElement>() else {
        return;
    };
    cancel_filter_timer(&host);
    let delay = attribute_number(&host, grid::FILTER_DELAY_ATTRIBUTE, DEFAULT_DELAY_MS).max(0);
    if delay == 0 {
        apply_filters_with(&host, true);
        return;
    }
    let id = host::id(&host);
    let timer_host = host.clone();
    let callback = Closure::once_into_js(move || {
        FILTER_TIMERS.with(|timers| timers.borrow_mut().remove(&id));
        apply_filters_with(&timer_host, true);
    });
    if let Some(window) = web_sys::window()
        && let Ok(timer) = window
            .set_timeout_with_callback_and_timeout_and_arguments_0(callback.unchecked_ref(), delay)
    {
        FILTER_TIMERS.with(|timers| timers.borrow_mut().insert(id, timer));
    }
}

fn apply_filters_with(host: &HtmlElement, typing: bool) {
    cancel_filter_timer(host);
    let Some(root) = host.shadow_root() else {
        return;
    };
    let Some(runtime) = runtime(host) else {
        return;
    };
    let columns = columns_of(host);
    let mut entries = read_filter_entries(&root, &columns);
    if typing {
        // Text below the floor is no filter yet: a field emptied down to two
        // letters stops filtering by what was there.
        let min = attribute_number(host, grid::FILTER_MIN_CHARS_ATTRIBUTE, DEFAULT_MIN_CHARS);
        let kept = entries
            .into_iter()
            .enumerate()
            .filter(|(col, _)| !too_short(&root, *col, min))
            .map(|(_, entry)| entry)
            .collect();
        entries = kept;
    }
    let schema = runtime.borrow().state.schema().clone();

    let filter = match grid::filter_expr(&entries, &schema) {
        Ok(filter) => filter,
        Err(problems) => {
            let texts = texts(host);
            let message = problems
                .iter()
                .map(|problem| texts.filter_invalid(&problem.column, &problem.value))
                .collect::<Vec<_>>()
                .join(" ");
            runtime
                .borrow_mut()
                .state
                .set_status(GridStatus::Error(message));
            render(host, false);
            return;
        }
    };
    // Typing that changes nothing — a third letter that was the second one's
    // filter already, a letter under the floor — asks no question.
    if typing && runtime.borrow().state.filter() == filter.as_ref() {
        return;
    }

    let pool = pool_of(host);
    {
        let mut runtime = runtime.borrow_mut();
        runtime.state.set_filter(filter);
        runtime.state.set_window(Window::new(0, pool));
    }
    // A filter changes which rows exist, so the selection is gone (point 35).
    announce_if_cleared(host, &runtime);
    run_query(host, QueryKind::Data, false);
    dispatch_view(host);
}

/// An operator control changed: bring its value field in line.
pub(super) fn on_filter_change(event: Event) {
    if let Some(target) = event
        .target()
        .and_then(|node| node.dyn_into::<Element>().ok())
        && target.closest("[part=\"facets\"]").ok().flatten().is_some()
        && let Some(root) = current_shadow_root(&event)
        && let Ok(host) = root.host().dyn_into::<HtmlElement>()
    {
        on_facet_change(&host, &target);
        return;
    }
    let Some(root) = current_shadow_root(&event) else {
        return;
    };
    let Ok(host) = root.host().dyn_into::<HtmlElement>() else {
        return;
    };
    // A column-visibility checkbox (point 36): ordinary form behaviour, so the
    // keyboard needs nothing special.
    if let Some(target) = event
        .target()
        .and_then(|node| node.dyn_into::<Element>().ok())
        && let Some(name) = target.get_attribute("data-column")
        && let Ok(input) = target.dyn_into::<HtmlInputElement>()
        && input.type_() == "checkbox"
    {
        set_column_hidden(&host, &name, !input.checked());
        return;
    }
    let Some(runtime) = runtime(&host) else {
        return;
    };
    let schema = runtime.borrow().state.schema().clone();
    fix_operator_choices(
        &root,
        &schema,
        &presentation::styles(&host),
        host.has_attribute(grid::FILTER_CASE_SENSITIVE_ATTRIBUTE),
    );
}

/// What [`fix_operator_choices`] and [`fix_presentation`] work from: the
/// columns' types and the markers the page's configuration gives them.
#[derive(PartialEq)]
pub(super) struct Decorated {
    schema: opengrid_types::Schema,
    markers: Vec<Vec<(&'static str, String)>>,
    /// The grid-wide `edit-locked` (issue #494): every cell says `aria-readonly`.
    locked: bool,
    /// What each column says about editing (issue #523).
    edits: Vec<ColumnEdit>,
}

/// What a column says about editing (issue #523): whether it is read-only —
/// said by `aria-readonly` on its cells — and which mark it is drawn with,
/// `data-edit` on its header and cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ColumnEdit {
    pub(super) readonly: bool,
    pub(super) mark: Option<&'static str>,
}

impl ColumnEdit {
    /// `edits`: whether the grid edits at all — not locked, not a tree, not
    /// grouped without a key; a grid that edits nothing draws no marks.
    pub(super) fn of(readonly: bool, declared: bool, edits: bool) -> Self {
        let mark = match (edits, readonly, declared) {
            (false, _, _) => None,
            (true, true, _) => Some("readonly"),
            (true, false, true) => Some("editable"),
            (true, false, false) => None,
        };
        Self { readonly, mark }
    }
}

impl Decorated {
    /// The mark column `col` is drawn with (issue #523).
    pub(super) fn mark(&self, col: usize) -> Option<&'static str> {
        self.edits.get(col).and_then(|edit| edit.mark)
    }

    pub(super) fn of(
        schema: &opengrid_types::Schema,
        styles: &presentation::ColumnStyles,
        locked: bool,
        edits: Vec<ColumnEdit>,
    ) -> Self {
        Self {
            locked,
            edits,
            schema: schema.clone(),
            markers: schema
                .fields()
                .iter()
                .map(|field| styles.markers(field.name.as_str(), field.data_type))
                .collect(),
        }
    }
}

/// Moves a column's operator control onto an operator its type allows.
///
/// The options are built before the types are known (point 51), so the default
/// selection can be one the column does not offer — `contains` on a number.
/// Patches can disable that option, but the *selection* is a DOM property, so it
/// is corrected here, after the frame landed.
/// Writes the presentation markers of point 60 onto the header and the pool.
///
/// The same reason `fix_operator_choices` exists next to it: the skeleton is
/// built at connect, from the **display schema** of point 23 where every column
/// is `Utf8` — and the real types only arrive with the first result. An
/// alignment derived at build time would say "text, so left" about every
/// column, including the numbers, and would stay wrong for the life of the
/// grid.
///
/// Written per result rather than per frame: [`render`] calls it only when the
/// [`Decorated`] it would write differs from the last one.
pub(super) fn fix_presentation(
    root: &ShadowRoot,
    schema: &opengrid_types::Schema,
    styles: &presentation::ColumnStyles,
    locked: bool,
    edits: &[ColumnEdit],
) {
    for (col, field) in schema.fields().iter().enumerate() {
        let mut markers = styles.markers(field.name.as_str(), field.data_type);
        let edit = edits.get(col).copied().unwrap_or(ColumnEdit {
            readonly: false,
            mark: None,
        });
        // Said, not only drawn: a reader who cannot see that the column never
        // opens an editor hears it (issues #153, #523).
        if edit.readonly {
            markers.push(("aria-readonly", "true".to_owned()));
        }
        if let Some(mark) = edit.mark {
            markers.push(("data-edit", mark.to_owned()));
        }
        let Ok(cells) = root.query_selector_all(&format!("[data-col=\"{col}\"]")) else {
            continue;
        };
        for index in 0..cells.length() {
            let Some(cell) = cells
                .item(index)
                .and_then(|node| node.dyn_into::<Element>().ok())
            else {
                continue;
            };
            // Only the table's own cells: the filter row shares `data-col`.
            if !matches!(cell.tag_name().as_str(), "TD" | "TH") {
                continue;
            }
            for name in [
                "data-mono",
                "data-emphasis",
                "data-muted",
                "aria-readonly",
                "data-edit",
            ] {
                let locked_cell = locked && name == "aria-readonly" && cell.tag_name() == "TD";
                if !locked_cell && !markers.iter().any(|(marker, _)| *marker == name) {
                    let _ = cell.remove_attribute(name);
                }
            }
            if locked && cell.tag_name() == "TD" {
                let _ = cell.set_attribute("aria-readonly", "true");
            }
            for (name, value) in &markers {
                let _ = cell.set_attribute(name, value);
            }
        }
    }
}

pub(super) fn fix_operator_choices(
    root: &ShadowRoot,
    schema: &opengrid_types::Schema,
    styles: &presentation::ColumnStyles,
    case_sensitive: bool,
) {
    for (col, field) in schema.fields().iter().enumerate() {
        let Some(operator) = OperatorControl::of(root, col) else {
            continue;
        };
        let allowed = grid::operators_of(
            field.data_type,
            field.nullable,
            styles.lookup(field.name.as_str()).is_some(),
            styles.case_sensitive(field.name.as_str(), case_sensitive),
        );
        let chosen = operator
            .element()
            .get_attribute("data-op")
            .filter(|op| allowed.contains(&op.as_str()));
        // Written every time, not only on a change: the button's sign and name
        // come from here, and the first result is when its type is known.
        let op = chosen.unwrap_or_else(|| allowed.first().copied().unwrap_or("eq").to_owned());
        operator.set_value(&op);

        // The two operators that take no value say so: their input is disabled
        // rather than silently ignored.
        if let Some(control) = ValueControl::of(root, col) {
            control.set_disabled(!grid::takes_value(&op));
        }
    }
}

/// Clears every value input and applies the (now empty) filter.
pub(super) fn on_filter_clear(event: Event) {
    let Some(root) = current_shadow_root(&event) else {
        return;
    };
    let Some(target) = event
        .target()
        .and_then(|node| node.dyn_into::<Element>().ok())
    else {
        return;
    };
    // The column list opens and closes from its own button (point 36), as a
    // panel under it (issue #101).
    if let Ok(Some(button)) = target.closest("button[part=\"columns-toggle\"]")
        && let Some(root) = current_shadow_root(&event)
    {
        if button.get_attribute("aria-expanded").as_deref() == Some("true") {
            close_columns(&root, false);
        } else {
            open_columns(&root, true);
        }
        return;
    }

    // An option or a chip of a combobox (issue #185).
    if let Ok(host) = root.host().dyn_into::<HtmlElement>()
        && combo::on_click(&host, &target)
    {
        return;
    }

    // The buttons of the bulk panel (issue #187).
    if let Ok(host) = root.host().dyn_into::<HtmlElement>()
        && bulk::on_click(&host, &target)
    {
        return;
    }

    // The buttons of a paste preview (issue #184).
    if let Ok(host) = root.host().dyn_into::<HtmlElement>()
        && paste::on_preview_click(&host, &target)
    {
        return;
    }

    // The "Refresh" button of a changed source (issue #328).
    if let Ok(host) = root.host().dyn_into::<HtmlElement>()
        && live::is_button(&target)
    {
        live::refresh(&host);
        return;
    }

    // The button of a row's detail panel (issue #318).
    if let Ok(host) = root.host().dyn_into::<HtmlElement>()
        && detail::on_click(&host, &target)
    {
        return;
    }

    // An action button of a row (issue #189).
    if let Ok(host) = root.host().dyn_into::<HtmlElement>()
        && on_action_click(&host, &target)
    {
        return;
    }

    // The same listener serves the paging buttons (point 38); keyboard
    // activation fires a click too, so `Enter`/`Space` on them works natively.
    if let Ok(host) = root.host().dyn_into::<HtmlElement>()
        && on_pager_click(&host, &target)
    {
        return;
    }

    // The empty state's reset (point 68): the same as "Remove all" (65), not
    // a second way with its own behaviour.
    if target
        .closest("[data-empty-reset]")
        .ok()
        .flatten()
        .is_some()
        && let Ok(host) = root.host().dyn_into::<HtmlElement>()
    {
        clear_chips(&host);
        // The button is gone with the rows back; the focus goes to the top of
        // the grid rather than to the document.
        if let Some(runtime) = runtime(&host)
            && root
                .query_selector("[data-toolbar=\"filter-row\"]")
                .ok()
                .flatten()
                .is_none()
        {
            runtime
                .borrow_mut()
                .set_active(ActiveCell::Header { col: 0 });
            focus_active(&host);
        }
        return;
    }

    // A suggestion of the search field (point 67).
    if let Ok(Some(option)) = target.closest("[part=\"search-list\"] [role=\"option\"]")
        && let Ok(host) = root.host().dyn_into::<HtmlElement>()
    {
        take_suggestion(&host, &option);
        return;
    }

    // The facet sidebar (point 66): its switch, its pills, its reset.
    if let Ok(host) = root.host().dyn_into::<HtmlElement>() {
        // The switch for editing (issue #527) sets and removes `edit-locked`.
        if target
            .closest("[data-toolbar=\"edit\"]")
            .ok()
            .flatten()
            .is_some()
        {
            toggle_editing(&host);
            return;
        }
        if target
            .closest("[data-toolbar=\"facets\"]")
            .ok()
            .flatten()
            .is_some()
        {
            let _ = if host.has_attribute(grid::FACETS_ATTRIBUTE) {
                host.remove_attribute(grid::FACETS_ATTRIBUTE)
            } else {
                host.set_attribute(grid::FACETS_ATTRIBUTE, "")
            };
            return;
        }
        if let Ok(Some(pill)) = target.closest("[part=\"facet-pill\"]") {
            toggle_facet_value(&host, &pill);
            return;
        }
        if target
            .closest("[data-facets-reset]")
            .ok()
            .flatten()
            .is_some()
        {
            reset_facets(&host);
            return;
        }
    }

    // The filter row's operator button and its menu (issue #96).
    if let Ok(host) = root.host().dyn_into::<HtmlElement>() {
        if let Ok(Some(item)) = target.closest("[part=\"operator-menu\"] [role=\"menuitemradio\"]")
        {
            pick_operator(&host, &item);
            return;
        }
        if let Ok(Some(button)) = target.closest("[part=\"filter-operator\"]")
            && let Some(col) = button
                .get_attribute("data-col")
                .and_then(|col| col.parse::<usize>().ok())
        {
            if button.get_attribute("aria-expanded").as_deref() == Some("true") {
                close_operator_menu(&host, true);
            } else {
                open_operator_menu(&host, col, false);
            }
            return;
        }
    }

    // The quick doors of issue #34: their buttons, the dialog's, the menu's.
    if let Ok(host) = root.host().dyn_into::<HtmlElement>() {
        if target
            .closest("[data-toolbar=\"add-filter\"]")
            .ok()
            .flatten()
            .is_some()
        {
            open_filter_dialog(&host);
            return;
        }
        // The builder of the nested filter (issue #324), from the toolbar
        // and from the filter's chip.
        let chip = target.closest("[data-chip-edit]").ok().flatten().is_some();
        if chip
            || target
                .closest("[data-toolbar=\"filter-builder\"]")
                .ok()
                .flatten()
                .is_some()
        {
            builder::open(&host, chip);
            return;
        }
        if let Ok(Some(button)) = target.closest("[data-toolbar=\"add-grouping\"]") {
            if button.get_attribute("aria-disabled").as_deref() != Some("true") {
                open_group_menu(&host);
            }
            return;
        }
        if let Ok(Some(action)) = target.closest("[data-dialog-action]") {
            match action.get_attribute("data-dialog-action").as_deref() {
                Some("apply") => apply_filter_dialog(&host),
                _ => close_quick(&host, "filter-dialog", "add-filter", true),
            }
            return;
        }
        if let Ok(Some(item)) = target.closest("[part=\"grouping-menu\"] [role=\"menuitem\"]") {
            pick_grouping(&host, &item);
            return;
        }
    }

    // The toolbar and the chips (point 65).
    if let Ok(host) = root.host().dyn_into::<HtmlElement>() {
        if target
            .closest("[data-toolbar=\"filter-row\"]")
            .ok()
            .flatten()
            .is_some()
        {
            toggle_filter_row(&host);
            return;
        }
        // A segment of the page's presets (issue #532).
        if let Ok(Some(button)) = target.closest("[part=\"preset\"]") {
            super::presets::on_click(&host, &button);
            return;
        }
        if let Ok(Some(button)) = target.closest("[data-density]")
            && let Some(density) = button.get_attribute("data-density")
        {
            let _ = host.set_attribute(grid::DENSITY_ATTRIBUTE, &density);
            return;
        }
        if let Ok(Some(button)) = target.closest("[data-chip-remove]") {
            remove_chip(&host, &button);
            return;
        }
        if target
            .closest("[data-chips-clear]")
            .ok()
            .flatten()
            .is_some()
        {
            clear_chips(&host);
            return;
        }
    }

    // The column menu (point 64): its trigger opens it, its entries act.
    if let Ok(host) = root.host().dyn_into::<HtmlElement>() {
        if let Ok(Some(item)) = target.closest("[part=\"column-menu\"] [data-action]") {
            activate_menu_item(&host, &item);
            return;
        }
        if let Ok(Some(item)) = target.closest("[part=\"cell-menu\"] [data-action]") {
            super::cell_menu::activate(&host, &item);
            return;
        }
        // The page's own items in the toolbar and their menus (issue #531).
        if let Ok(Some(item)) = target.closest("[part=\"toolbar-menu\"] [data-action]") {
            super::toolbar_items::activate(&host, &item);
            return;
        }
        if let Ok(Some(button)) = target.closest("[data-toolbar-item]") {
            super::toolbar_items::on_click(&host, &button);
            return;
        }
        if let Ok(Some(trigger)) = target.closest("[part=\"column-menu-button\"]")
            && let Some(col) = trigger
                .closest("th")
                .ok()
                .flatten()
                .and_then(|th| th.get_attribute("data-col"))
                .and_then(|col| col.parse::<usize>().ok())
        {
            open_column_menu(&host, col);
            return;
        }
    }

    // A group row (point 62): a click anywhere on it opens or closes it — the
    // pointer path to what `Enter` does.
    if let Ok(Some(row)) = target.closest("tr[data-kind=\"group\"]")
        && let Ok(host) = root.host().dyn_into::<HtmlElement>()
        && let Some(position) = row
            .query_selector("td[data-row]")
            .ok()
            .flatten()
            .and_then(|cell| cell.get_attribute("data-row"))
            .and_then(|row| row.parse::<u64>().ok())
    {
        toggle_group(&host, position);
        return;
    }

    // A tree's node (issue #135): a click on its first cell — where the
    // chevron is — opens or closes it; a leaf has nothing to open.
    if let Ok(Some(cell)) = target.closest("tr[data-tree][aria-expanded] td[data-col=\"0\"]")
        && let Ok(host) = root.host().dyn_into::<HtmlElement>()
        && let Some(position) = cell
            .get_attribute("data-row")
            .and_then(|row| row.parse::<u64>().ok())
    {
        toggle_tree(&host, position);
        return;
    }

    // The selection column (point 61). The mouse path only: the keys already
    // reach it through the grid matrix, and a `click` here would otherwise fire
    // a second time for the keyboard activation.
    if let Ok(Some(cell)) = target.closest("[data-select]")
        && let Ok(host) = root.host().dyn_into::<HtmlElement>()
        && let Some(runtime) = runtime(&host)
    {
        // Grouped, both select by key or — without a `row-key` — not at all.
        match active_from_element(&cell) {
            Some(ActiveCell::SelectAll) => {
                toggle_all(&host, &runtime);
                return;
            }
            Some(ActiveCell::Select { row }) => {
                // `Shift`+click extends from the last toggled row, as
                // `Shift`+`Space` does (issue #567).
                let extend = event
                    .dyn_ref::<web_sys::MouseEvent>()
                    .is_some_and(|click| click.shift_key());
                toggle_row(&host, &runtime, row, extend);
                return;
            }
            _ => {}
        }
    }
    // A column's header (issue #561): the pointer path to what `Enter` does —
    // sorts by the column, `Shift` adds a key. Its menu button was handled
    // above; an action's header, a band and the selection column are not
    // `part="header"` cells with a column of their own, so they sort nothing.
    // The edge that resizes a column is not the header's sort (issue #563).
    let on_edge = event
        .dyn_ref::<web_sys::MouseEvent>()
        .zip(root.host().dyn_into::<HtmlElement>().ok())
        .is_some_and(|(click, host)| {
            super::pointer::click_is_on_edge(&host, &target, f64::from(click.client_x()))
        });
    if !on_edge
        && let Ok(Some(th)) = target.closest("th[part=\"header\"][data-col]")
        && let Some(col) = th
            .get_attribute("data-col")
            .and_then(|col| col.parse::<usize>().ok())
        && let Ok(host) = root.host().dyn_into::<HtmlElement>()
        && let Some(runtime) = runtime(&host)
    {
        let multi = event
            .dyn_ref::<web_sys::MouseEvent>()
            .is_some_and(|click| click.shift_key());
        runtime.borrow_mut().set_active(ActiveCell::Header { col });
        activate_header(&host, &runtime, multi);
        return;
    }
    if target
        .closest("[data-filter-clear]")
        .ok()
        .flatten()
        .is_none()
    {
        return;
    }
    let Ok(host) = root.host().dyn_into::<HtmlElement>() else {
        return;
    };
    if let Ok(inputs) = root.query_selector_all("input[data-col]") {
        for index in 0..inputs.length() {
            if let Some(node) = inputs.item(index)
                && let Ok(input) = node.dyn_into::<HtmlInputElement>()
            {
                input.set_value("");
            }
        }
    }
    if let Ok(choices) = root.query_selector_all("select[data-value-col]") {
        for index in 0..choices.length() {
            if let Some(node) = choices.item(index)
                && let Ok(choice) = node.dyn_into::<HtmlSelectElement>()
            {
                choice.set_value("");
            }
        }
    }
    apply_filters(&host);
}

/// The text columns of `schema` whose filters take the capitals as written
/// (`exact`) or ignore them (issue #625): the page's `caseSensitive` for the
/// column, else the grid's `filter-case-sensitive`.
pub(super) fn text_columns(
    host: &HtmlElement,
    schema: &opengrid_types::Schema,
    exact: bool,
) -> Vec<String> {
    let styles = presentation::styles(host);
    let grid_wide = host.has_attribute(grid::FILTER_CASE_SENSITIVE_ATTRIBUTE);
    schema
        .fields()
        .iter()
        .filter(|field| field.data_type == opengrid_types::DataType::Utf8)
        .filter(|field| styles.case_sensitive(field.name.as_str(), grid_wide) == exact)
        .map(|field| field.name.as_str().to_owned())
        .collect()
}
