//! `<opengrid-pivot>` — the browser glue.
//!
//! The same lifecycle as the table: an open shadow root, a whole render per
//! answer, and the engine never named — only the provider's JSON-in/JSON-out
//! Promise. What differs is what travels: a pivot request, and the pivot wire
//! form coming back.
//!
//! There is no interaction to preserve here, so a failure simply becomes the
//! status line's text. That is the point of Table Mode: nothing to lose.
//!
//! The answer the element shows is kept beside it, so that `get_pivot` exports
//! exactly that (issue #3).
//!
//! The view (issue #106) is the `rows`, `columns` and `values` attributes:
//! `set_view` writes them at once and runs one query, and every change of them
//! is reported as `opengrid-view-change`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::JsError;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{Element, Event, HtmlElement};

use crate::dom::element::{LABEL_ATTRIBUTE, attach_open_shadow_root, define};
use crate::dom::host::{existing_id, id as host_id, on_release};
use crate::dom::patch::{NodeAllocator, PatchBuffer};
use crate::dom::provider::provider;

use crate::element::{
    MenuAct, answer_size, apply_into, describe, dispatch, dispatch_query, is_latest, menu_items,
    menu_key, next_request, now,
};
use crate::grid_element_events::{DRILL_DOWN_EVENT, VIEW_EVENT};
use crate::pivot::{
    self, Axis, COLLAPSED_ATTRIBUTE, COLUMNS_ATTRIBUTE, DATASOURCE_ATTRIBUTE, DRILL_DOWN_ATTRIBUTE,
    FIELDS_ATTRIBUTE, FILTER_ATTRIBUTE, FieldAction, MEASURES_ATTRIBUTE, Offer, PIVOT_TAG,
    PivotLook, PivotModel, PivotView, PlainLook, ROWS_ATTRIBUTE, SORT_ATTRIBUTE, SortTarget,
    TOOLBAR_ATTRIBUTE, VALUES_ATTRIBUTE, VIEW_ATTRIBUTES,
};
use crate::texts;

/// Registers `<opengrid-pivot>`.
pub fn define_pivot() -> Result<(), JsValue> {
    define(
        PIVOT_TAG,
        pivot::OBSERVED,
        on_connected,
        |_host| {},
        on_attribute_changed,
    )
}

fn on_connected(host: HtmlElement) {
    if let Ok(root) = attach_open_shadow_root(&host)
        && root.child_element_count() == 0
    {
        crate::theme::adopt_table_look(&root);
        render(&host, None, "", "loading", &PlainLook);
        let callback = Closure::<dyn FnMut(Event)>::new(on_header_click).into_js_value();
        let _ = root.add_event_listener_with_callback("click", callback.unchecked_ref());
        let keys = Closure::<dyn FnMut(Event)>::new(on_menu_key).into_js_value();
        let _ = root.add_event_listener_with_callback("keydown", keys.unchecked_ref());
        // The expression field offers what can come next while it is typed.
        #[cfg(feature = "grid")]
        {
            let typing = Closure::<dyn FnMut(Event)>::new(on_filter_input).into_js_value();
            let _ = root.add_event_listener_with_callback("input", typing.unchecked_ref());
        }
        // A provider that replaced the source this pivot shows (issue #226).
        let replaced = Closure::<dyn FnMut(Event)>::new(on_source_replaced).into_js_value();
        let _ = host.add_event_listener_with_callback(
            crate::grid_element_events::SOURCE_REPLACED_EVENT,
            replaced.unchecked_ref(),
        );
    }
    // The view it starts with is not a change.
    report_view(&host, false);
    run(&host);
}

/// The source this pivot shows was replaced: the same view is asked again.
fn on_source_replaced(event: Event) {
    if let Some(host) = event
        .current_target()
        .and_then(|target| target.dyn_into::<HtmlElement>().ok())
    {
        #[cfg(feature = "grid")]
        if let Some(id) = existing_id(&host) {
            forget_schema(id);
        }
        run(&host);
    }
}

fn on_attribute_changed(
    host: HtmlElement,
    name: String,
    _old: Option<String>,
    new: Option<String>,
) {
    match name.as_str() {
        // A label is not a render cycle (as on the table and the grid).
        LABEL_ATTRIBUTE => {
            if let Some(root) = host.shadow_root() {
                crate::element::update_label(&root, new.as_deref());
            }
        }
        DATASOURCE_ATTRIBUTE => run(&host),
        // What the toolbar shows and offers (issue #112).
        TOOLBAR_ATTRIBUTE | FIELDS_ATTRIBUTE | MEASURES_ATTRIBUTE => run(&host),
        // Display only: drawn again from what the pivot holds, nothing asked.
        COLLAPSED_ATTRIBUTE => {
            if APPLYING.get() {
                return;
            }
            redraw(&host);
            report_view(&host, true);
        }
        // Display only, and not part of the view: the values as buttons.
        DRILL_DOWN_ATTRIBUTE => redraw(&host),
        ROWS_ATTRIBUTE | COLUMNS_ATTRIBUTE | VALUES_ATTRIBUTE | SORT_ATTRIBUTE
        | FILTER_ATTRIBUTE => {
            // `write_view` sets all three and owns the one query after.
            if APPLYING.get() {
                return;
            }
            run(&host);
            report_view(&host, true);
        }
        _ => {}
    }
}

/// Builds the request from the host attributes and runs it.
///
/// Missing attributes are "not ready yet", not errors — except the measures: an
/// empty or unreadable `values` is a mistake the page can fix, so it is shown.
pub(crate) fn run(host: &HtmlElement) {
    let Some(provider) = provider(host) else {
        return;
    };
    if host.shadow_root().is_none() {
        return;
    }
    let Some(source) = host.get_attribute(DATASOURCE_ATTRIBUTE) else {
        return;
    };
    let rows = pivot::parse_dimensions(host.get_attribute(ROWS_ATTRIBUTE).as_deref());
    let columns = pivot::parse_dimensions(host.get_attribute(COLUMNS_ATTRIBUTE).as_deref());

    let filter = pivot::parse_filter(host.get_attribute(FILTER_ATTRIBUTE).as_deref());
    let request_json = match offer(host)
        .and(pivot::parse_sort(
            host.get_attribute(SORT_ATTRIBUTE).as_deref(),
        ))
        .and_then(|sort| Ok((sort, filter?)))
        .and_then(|(sort, filter)| {
            pivot::pivot_json(
                &source,
                &rows,
                &columns,
                host.get_attribute(VALUES_ATTRIBUTE).as_deref(),
                &sort,
                filter.as_ref(),
            )
            .map(|json| (json, sort))
        }) {
        Ok(request) => request,
        Err(message) => {
            // A request that cannot be built supersedes an earlier one as
            // well: its error is what the element shows, not an answer that
            // arrives after it.
            next_request(host);
            let texts = texts::texts(host);
            render(host, None, &texts.error(&message), "error", &PlainLook);
            return;
        }
    };

    let (request_json, sort) = request_json;
    let request = next_request(host);
    let texts = texts::texts(host);
    render(host, None, &texts.loading, "loading", &PlainLook);

    let kind = provider.kind();
    let started = now();
    let promise = provider.pivot(&request_json, "");
    let host = host.clone();
    spawn_local(async move {
        let outcome = JsFuture::from(promise).await;
        let ms = now() - started;
        // A newer request was made since (an attribute changed again): its
        // answer is the one to draw, whenever it comes.
        if !is_latest(&host, request) {
            return;
        }
        let texts = texts::texts(&host);
        match outcome {
            Ok(value) => match pivot_json(&value) {
                Ok(json) => match pivot::parse_result(&json) {
                    Ok(mut model) => {
                        model.column_dimensions = columns;
                        model.sort = sort;
                        model.calcs = pivot::calcs(&view_of(&host).values);
                        // Measured like the grid's queries (issue #70); a
                        // pivot's rows are all it answers, subtotals included.
                        let (bytes, form) = answer_size(&value);
                        let rows = model.rows.len() as u64;
                        dispatch_query(&host, kind, ms, rows, rows, bytes, form);
                        let measures = view_of(&host).values;
                        let counts: Vec<&str> = measures
                            .iter()
                            .filter(|measure| {
                                measure.get("fn").and_then(opengrid_json::Json::as_str)
                                    == Some("count")
                            })
                            .filter_map(|measure| {
                                measure.get("as").and_then(opengrid_json::Json::as_str)
                            })
                            .collect();
                        let (mut status, state) = if model.nothing_matched(&counts) {
                            (texts.empty.clone(), "empty")
                        } else {
                            (texts.matches(model.rows.len() as u64), "ready")
                        };
                        let notice =
                            NOTICES.with(|notices| notices.borrow_mut().remove(&host_id(&host)));
                        if let Some(notice) = notice {
                            status = format!("{status} \u{00B7} {notice}");
                        }
                        match HostLook::new(&host) {
                            Ok(look) => {
                                render(&host, Some((&model, &json)), &status, state, &look);
                                refocus(&host);
                            }
                            Err(message) => {
                                render(&host, None, &texts.error(&message), "error", &PlainLook)
                            }
                        }
                    }
                    Err(message) => {
                        render(&host, None, &texts.error(&message), "error", &PlainLook)
                    }
                },
                Err(message) => render(&host, None, &texts.error(&message), "error", &PlainLook),
            },
            Err(value) => render(
                &host,
                None,
                &texts.error(&describe(&value)),
                "error",
                &PlainLook,
            ),
        }
        // An answer that is an error draws the toolbar too: the reader who
        // pressed something there gets the focus back all the same.
        refocus(&host);
    });
}

/// A provider's pivot answer as the pivot wire form, whichever form it came in.
///
/// The binary form (E35) is read strictly and written back as JSON: the pivot
/// renders and exports from that one form, so the headings read the same
/// whichever way the answer travelled. A pivot's size is bounded by its column
/// limit, so the detour is small.
fn pivot_json(value: &JsValue) -> Result<String, String> {
    match crate::element::answer(value) {
        Some(crate::element::Answer::Json(json)) => Ok(json),
        Some(crate::element::Answer::Binary(bytes)) => {
            let (result, rows) =
                opengrid_pivot::pivot_from_bytes(&bytes).map_err(|error| error.to_string())?;
            Ok(opengrid_pivot::pivot_to_json(&result, &rows))
        }
        None => Err(crate::element::NOT_AN_ANSWER.to_owned()),
    }
}

/// Clears the root and renders the whole pivot as one patch list: the model,
/// and the answer it was read from, which is what `get_pivot` exports.
fn render(
    host: &HtmlElement,
    shown: Option<(&PivotModel, &str)>,
    status: &str,
    state: &str,
    look: &dyn PivotLook,
) {
    let Some(root) = host.shadow_root() else {
        return;
    };
    let Some(document) = host.owner_document() else {
        return;
    };
    // Every answer redraws the toolbar and the table, so the control a reader
    // is on would be gone under them: it is found again by what it is, and the
    // text typed into the filter field stays (#124).
    let kept = focused_control(&root);
    let texts = texts::texts(host);
    // The status line is made once and then only changes its text: a live
    // region that is rebuilt with its text already inside is announced
    // unreliably (WCAG 4.1.3; the grid's status line says the same).
    let Some((layout, status_line)) = layout_of(&root, &document) else {
        return;
    };
    let mut child = layout.first_child();
    while let Some(node) = child {
        child = node.next_sibling();
        if !node.is_same_node(Some(&status_line)) {
            let _ = layout.remove_child(&node);
        }
    }
    // Kept and dropped with what is drawn, never apart from it: while a new
    // answer loads, or after an error, the table is empty and so is the export.
    remember(
        host,
        shown.map(|(model, answer)| (model, answer, status, state)),
    );
    // The folded groups are the attribute's, whenever it is drawn (#110).
    let folded = shown.map(|(model, _)| PivotModel {
        collapsed: pivot::parse_collapsed(host.get_attribute(COLLAPSED_ATTRIBUTE).as_deref())
            .unwrap_or_default(),
        drill_down: host.has_attribute(DRILL_DOWN_ATTRIBUTE),
        ..model.clone()
    });
    let model = folded.as_ref();

    let label = host.get_attribute(LABEL_ATTRIBUTE);
    let mut nodes = NodeAllocator::new();
    let mut buffer = PatchBuffer::new();
    // The toolbar is drawn in every state — loading, empty, an error — so a
    // reader can always take back the field that caused it.
    let toolbar = host
        .has_attribute(TOOLBAR_ATTRIBUTE)
        .then(|| (view_of(host), offer(host).unwrap_or_default()));
    pivot::build_pivot_redraw(
        &mut buffer,
        &mut nodes,
        label.as_deref(),
        model,
        &texts,
        look,
        toolbar.as_ref().map(|(view, offer)| (view, offer)),
    );
    // Built aside, then put around the status line: the toolbar before it, the
    // table after it. The line itself is never removed.
    let fragment = document.create_document_fragment();
    apply_into(fragment.clone().into(), document, &buffer);
    let table = fragment.last_child();
    while let Some(node) = fragment.first_child() {
        if table
            .as_ref()
            .is_some_and(|table| table.is_same_node(Some(&node)))
        {
            break;
        }
        let _ = layout.insert_before(&node, Some(&status_line));
    }
    if let Some(table) = table {
        let _ = layout.append_child(&table);
    }
    let _ = status_line.set_attribute("data-state", state);
    if texts.lang.is_empty() {
        let _ = status_line.remove_attribute("lang");
    } else {
        let _ = status_line.set_attribute("lang", &texts.lang);
    }
    status_line.set_text_content(Some(status));
    let Some((key, value, typed)) = kept else {
        return;
    };
    if let Ok(Some(control)) = root.query_selector(&selector_of(key, &value))
        && let Ok(control) = control.dyn_into::<HtmlElement>()
    {
        if let (Some(typed), Some(input)) = (typed, control.dyn_ref::<web_sys::HtmlInputElement>())
        {
            input.set_value(&typed);
        }
        let _ = control.focus();
    } else if model.is_none() && !is_pressed(host) {
        // The table is empty while its answer loads: a control of it waits for
        // the answer, as one the reader pressed does (issue #752).
        press(host, vec![(key.to_owned(), value)]);
    }
}

/// The layout box and the status line in it, made on the first draw.
fn layout_of(
    root: &web_sys::ShadowRoot,
    document: &web_sys::Document,
) -> Option<(Element, Element)> {
    if let Ok(Some(layout)) = root.query_selector(r#"[part="layout"]"#)
        && let Ok(Some(status)) = layout.query_selector(r#":scope > [part="status"]"#)
    {
        return Some((layout, status));
    }
    let layout = document.create_element("div").ok()?;
    layout.set_attribute("part", "layout").ok()?;
    let status = document.create_element("p").ok()?;
    for (name, value) in pivot::STATUS_ATTRIBUTES {
        status.set_attribute(name, value).ok()?;
    }
    layout.append_child(&status).ok()?;
    root.append_child(&layout).ok()?;
    Some((layout, status))
}

/// The attributes a pivot's controls are known by, in the order they are
/// tried: every redraw makes them anew, and these say which one is which.
const CONTROL_KEYS: [&str; 11] = [
    "data-sort-field",
    "data-sort-by",
    "data-path",
    "data-add",
    "data-calc",
    "data-move",
    "data-remove",
    "data-filter-remove",
    "data-filter-clear",
    "data-filter-input",
    "data-cell",
];

/// The selector that finds the control whose `key` is `value`. The value is
/// data — a group's name can hold a quote or a backslash — and a CSS string
/// takes neither as it is.
fn selector_of(key: &str, value: &str) -> String {
    let value = value.replace('\\', r"\\").replace('"', "\\\"");
    format!(r#"[{key}="{value}"]"#)
}

/// The control that has the focus, by its key and value to find it again — and
/// the filter field's typed text — or `None` when the focus is not on one.
fn focused_control(root: &web_sys::ShadowRoot) -> Option<(&'static str, String, Option<String>)> {
    let active = root.active_element()?;
    let key = CONTROL_KEYS
        .into_iter()
        .find(|key| active.has_attribute(key))?;
    let value = active.get_attribute(key).unwrap_or_default();
    let typed = active
        .dyn_ref::<web_sys::HtmlInputElement>()
        .map(web_sys::HtmlInputElement::value);
    Some((key, value, typed))
}

/// What the page offers the reader (issue #112); only read with a toolbar.
fn offer(host: &HtmlElement) -> Result<Offer, String> {
    if !host.has_attribute(TOOLBAR_ATTRIBUTE) {
        return Ok(Offer::default());
    }
    Offer::from_attributes(
        host.get_attribute(FIELDS_ATTRIBUTE).as_deref(),
        host.get_attribute(MEASURES_ATTRIBUTE).as_deref(),
    )
}

/// The page's look for a pivot (issue #104): its `set_formats`, by field or
/// measure name, and — with the grid's `set_columns` — its titles.
struct HostLook {
    formats: Rc<crate::formats::ColumnFormats>,
    #[cfg(feature = "grid")]
    titles: Vec<(String, String)>,
}

impl HostLook {
    /// A pivot takes a `title` and nothing else: an option that silently did
    /// nothing would hide the mistake, as it would at the table. A title for a
    /// name the pivot does not show now is fine — its dimensions change with
    /// its attributes.
    fn new(host: &HtmlElement) -> Result<Self, String> {
        #[cfg(feature = "grid")]
        let titles = {
            let raw = crate::presentation::raw(host);
            let mut problems = Vec::new();
            for (name, entry) in raw.iter() {
                for (given, option) in [
                    (entry.width.is_some(), "width"),
                    (entry.align.is_some(), "align"),
                    (entry.mono.is_some(), "mono"),
                    (entry.emphasis.is_some(), "emphasis"),
                    (entry.muted.is_some(), "muted"),
                    (entry.aggregate.is_some(), "aggregate"),
                    (entry.facet.is_some(), "facet"),
                    (entry.readonly.is_some(), "readonly"),
                    (entry.editable.is_some(), "editable"),
                    (entry.pin.is_some(), "pin"),
                    (entry.pin_narrow.is_some(), "pinNarrow"),
                    (entry.lookup.is_some(), "lookup"),
                    (entry.band.is_some(), "band"),
                    (entry.case_sensitive.is_some(), "caseSensitive"),
                    (entry.new_value.is_some(), "newValue"),
                ] {
                    if given {
                        problems.push(format!("{name}: a pivot takes a title, not {option}"));
                    }
                }
            }
            if !problems.is_empty() {
                return Err(problems.join(" "));
            }
            raw.iter()
                .filter_map(|(name, entry)| entry.title.clone().map(|title| (name.clone(), title)))
                .collect()
        };
        Ok(Self {
            formats: crate::formats::formats(host),
            #[cfg(feature = "grid")]
            titles,
        })
    }
}

impl PivotLook for HostLook {
    fn title(&self, name: &str) -> String {
        #[cfg(feature = "grid")]
        if let Some((_, title)) = self.titles.iter().find(|(field, _)| field == name) {
            return title.clone();
        }
        name.to_owned()
    }

    fn text(&self, name: &str, value: &opengrid_json::Json) -> String {
        let plain = pivot::plain(value).unwrap_or_default();
        let Some(function) = self.formats.function(name) else {
            // No format for this name: no boundary crossing.
            return plain;
        };
        let json = js_sys::JSON::parse(&value.to_string()).unwrap_or(JsValue::NULL);
        function
            .call2(&JsValue::NULL, &JsValue::from_str(&plain), &json)
            .ok()
            .and_then(|text| text.as_string())
            // A formatter that throws or answers nothing must not blank the
            // cell: the value is still there.
            .unwrap_or(plain)
    }
}

// ---------------------------------------------------------------------------
// The view (issue #106)
// ---------------------------------------------------------------------------

thread_local! {
    /// True while `write_view` sets the attributes: it runs the one query.
    static APPLYING: Cell<bool> = const { Cell::new(false) };
    /// The view each pivot last reported, by host id, as JSON text.
    static REPORTED: RefCell<HashMap<u32, String>> = RefCell::new(HashMap::new());
}

fn view_of(host: &HtmlElement) -> PivotView {
    PivotView::from_attributes(
        host.get_attribute(ROWS_ATTRIBUTE).as_deref(),
        host.get_attribute(COLUMNS_ATTRIBUTE).as_deref(),
        host.get_attribute(VALUES_ATTRIBUTE).as_deref(),
        host.get_attribute(SORT_ATTRIBUTE).as_deref(),
        host.get_attribute(COLLAPSED_ATTRIBUTE).as_deref(),
        host.get_attribute(FILTER_ATTRIBUTE).as_deref(),
    )
}

/// Remembers the view, and fires `opengrid-view-change` when `announce` and it
/// differs from the one last reported — setting what it has says nothing.
fn report_view(host: &HtmlElement, announce: bool) {
    if host.shadow_root().is_none() {
        // Upgrading: the attributes arrive before the element is connected,
        // and the view they make is the first one, not a change.
        return;
    }
    let view = view_of(host).to_json();
    let text = view.to_string();
    on_release(|id| {
        REPORTED.with(|map| map.borrow_mut().remove(&id));
    });
    let id = host_id(host);
    let changed = REPORTED.with(|map| map.borrow_mut().insert(id, text.clone())) != Some(text);
    if announce && changed {
        let detail = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&detail, &JsValue::from_str("view"), &to_js(&view));
        dispatch(host, VIEW_EVENT, &detail);
    }
}

fn to_js(value: &opengrid_json::Json) -> JsValue {
    js_sys::JSON::parse(&value.to_string()).unwrap_or(JsValue::NULL)
}

/// [`crate::element::get_view`] for a pivot: `null` before it is connected.
pub(crate) fn read_view(host: &HtmlElement) -> JsValue {
    if host.shadow_root().is_none() {
        return JsValue::NULL;
    }
    to_js(&view_of(host).to_json())
}

/// [`crate::element::set_view`] for a pivot: all three attributes, one query.
///
/// A view that does not hold is said in the status line and applied not at
/// all; the pivot shown stays.
pub(crate) fn write_view(host: &HtmlElement, value: &JsValue, notice: Option<String>) {
    if host.shadow_root().is_none() {
        return;
    }
    let text = js_sys::JSON::stringify(value)
        .ok()
        .and_then(|text| text.as_string())
        .unwrap_or_default();
    let view = opengrid_json::from_str(&text)
        .map_err(|_| vec!["the view is not an object".to_owned()])
        .and_then(|value| PivotView::from_json(&value));
    let view = match view {
        Ok(view) => view,
        Err(problems) => {
            say(host, &texts::texts(host).error(&problems.join(" ")));
            return;
        }
    };
    if view == view_of(host) {
        return;
    }
    // The page's reason, said with the result that follows (issue #146).
    if let Some(notice) = notice {
        NOTICES.with(|notices| notices.borrow_mut().insert(host_id(host), notice));
    }
    apply_view(host, &view);
}

thread_local! {
    /// The page's sentence for the next result of each pivot, by host id
    /// (issue #146): set with a view, said once.
    static NOTICES: RefCell<HashMap<u32, String>> = RefCell::new(HashMap::new());
}

/// Writes every attribute of `view` at once: one query, one report. Setting
/// what it has costs nothing and says nothing.
fn apply_view(host: &HtmlElement, view: &PivotView) {
    if *view == view_of(host) {
        return;
    }
    APPLYING.set(true);
    for ((name, optional), value) in VIEW_ATTRIBUTES.into_iter().zip(view.attributes()) {
        let _ = if optional && value.is_empty() {
            host.remove_attribute(name)
        } else {
            host.set_attribute(name, &value)
        };
    }
    APPLYING.set(false);
    run(host);
    report_view(host, true);
}

// ---------------------------------------------------------------------------
// Sorting (issue #108)
// ---------------------------------------------------------------------------

thread_local! {
    /// The sort or fold button each pivot's reader pressed, by host id, as its
    /// `(data attribute, value)`: it gets the focus back once the answer is
    /// drawn, since drawing replaces every node.
    static PRESSED: RefCell<HashMap<u32, Vec<(String, String)>>> = RefCell::new(HashMap::new());
}

/// Remembers the control that gets the focus back once the answer is drawn: the
/// first of `candidates` that is there then.
fn press(host: &HtmlElement, candidates: Vec<(String, String)>) {
    on_release(|id| {
        PRESSED.with(|map| map.borrow_mut().remove(&id));
    });
    let id = host_id(host);
    PRESSED.with(|map| map.borrow_mut().insert(id, candidates));
}

/// Whether a control waits for its answer already.
fn is_pressed(host: &HtmlElement) -> bool {
    existing_id(host).is_some_and(|id| PRESSED.with(|map| map.borrow().contains_key(&id)))
}

/// A sort button: its target goes into the `sort` attribute, and the
/// attribute's change runs the query and reports the view.
fn on_header_click(event: Event) {
    let Some(host) = event
        .current_target()
        .and_then(|target| target.dyn_into::<web_sys::ShadowRoot>().ok())
        .and_then(|root| root.host().dyn_into::<HtmlElement>().ok())
    else {
        return;
    };
    let target = event
        .target()
        .and_then(|target| target.dyn_into::<Element>().ok());
    if let Some(target) = &target
        && (on_filter_click(&host, target) || on_toolbar_click(&host, target))
    {
        return;
    }
    // A suggestion of the expression field, as in the grid's search field.
    #[cfg(feature = "grid")]
    if let Some(option) = target.as_ref().and_then(|target| {
        target
            .closest(r#"[part="search-list"] [role="option"]"#)
            .ok()
            .flatten()
    }) {
        take_suggestion(&host, &option);
        return;
    }
    if let Some(toggle) = target.as_ref().and_then(|target| {
        target
            .closest(r#"button[part="group-toggle"]"#)
            .ok()
            .flatten()
    }) {
        on_group_toggle(&host, &toggle);
        return;
    }
    if let Some(button) = target
        .as_ref()
        .and_then(|target| target.closest("button[data-cell]").ok().flatten())
    {
        on_drill_down(&host, &button);
        return;
    }
    let Some(button) = target.and_then(|target| {
        target
            .closest(r#"button[part="sort-button"]"#)
            .ok()
            .flatten()
    }) else {
        return;
    };
    let (key, value) = if let Some(field) = button.get_attribute("data-sort-field") {
        ("data-sort-field", field)
    } else if let Some(measure) = button.get_attribute("data-sort-by") {
        ("data-sort-by", measure)
    } else {
        return;
    };
    let target = if key == "data-sort-field" {
        SortTarget::Dimension(&value)
    } else {
        SortTarget::Measure(&value)
    };
    let view = view_of(&host);
    let sort = pivot::next_sort(&view.sort, &view.rows, target);
    let next = PivotView { sort, ..view };
    press(&host, vec![(key.to_owned(), value.clone())]);
    let sort = view_attribute(&next, SORT_ATTRIBUTE);
    let _ = if sort.is_empty() {
        host.remove_attribute(SORT_ATTRIBUTE)
    } else {
        host.set_attribute(SORT_ATTRIBUTE, &sort)
    };
}

// ---------------------------------------------------------------------------
// Drilling down (issue #330)
// ---------------------------------------------------------------------------

/// A value's button: the pivot says which rows are behind the cell and the
/// page shows them. Nothing is drawn and the focus stays on the button.
fn on_drill_down(host: &HtmlElement, button: &Element) {
    let cell = button.get_attribute("data-cell").unwrap_or_default();
    let Some((index, at)) = cell
        .split_once(':')
        .and_then(|(index, at)| Some((index.parse().ok()?, at.parse().ok()?)))
    else {
        return;
    };
    let (Some(shown), Some(source)) = (shown(host), host.get_attribute(DATASOURCE_ATTRIBUTE))
    else {
        return;
    };
    let own = pivot::parse_filter(host.get_attribute(FILTER_ATTRIBUTE).as_deref())
        .ok()
        .flatten();
    if let Some(detail) = pivot::drill_down(&shown.model, &source, own.as_ref(), index, at) {
        // A browser that does not focus a clicked button would leave the page
        // without the place to come back to.
        if let Some(button) = button.dyn_ref::<HtmlElement>() {
            let _ = button.focus();
        }
        dispatch(host, DRILL_DOWN_EVENT, &to_js(&detail));
    }
}

// ---------------------------------------------------------------------------
// Folding (issue #110)
// ---------------------------------------------------------------------------

thread_local! {
    /// What the status line says after a fold, by host id — the sentence of
    /// the press that caused it, said once when the pivot is drawn again.
    static SAY: RefCell<HashMap<u32, String>> = RefCell::new(HashMap::new());
}

fn shown(host: &HtmlElement) -> Option<Shown> {
    existing_id(host).and_then(|id| SHOWN.with(|map| map.borrow().get(&id).cloned()))
}

/// Draws what the pivot holds again, with the folded groups as they are now.
fn redraw(host: &HtmlElement) {
    let Some(shown) = shown(host) else {
        return;
    };
    let said = existing_id(host).and_then(|id| SAY.with(|map| map.borrow_mut().remove(&id)));
    let status = said.unwrap_or_else(|| shown.status.clone());
    match HostLook::new(host) {
        Ok(look) => render(
            host,
            Some((&shown.model, &shown.answer)),
            &status,
            &shown.state,
            &look,
        ),
        Err(_) => render(
            host,
            Some((&shown.model, &shown.answer)),
            &status,
            &shown.state,
            &PlainLook,
        ),
    }
    // The status line the next redraw keeps is the answer's, not the press's.
    if let Some(id) = existing_id(host) {
        SHOWN.with(|map| {
            if let Some(entry) = map.borrow_mut().get_mut(&id) {
                entry.status = shown.status.clone();
            }
        });
    }
    refocus(host);
}

/// A fold button: the group's path goes in or out of `collapsed`, and the
/// status line says what happened, in the grid's words.
fn on_group_toggle(host: &HtmlElement, button: &Element) {
    let Some(raw) = button.get_attribute("data-path") else {
        return;
    };
    let Some(path) = opengrid_json::from_str::<opengrid_json::Json>(&raw)
        .ok()
        .and_then(|path| path.as_array().cloned())
    else {
        return;
    };
    let Some(shown) = shown(host) else {
        return;
    };
    let folded = pivot::parse_collapsed(host.get_attribute(COLLAPSED_ATTRIBUTE).as_deref())
        .unwrap_or_default();
    let next = pivot::toggle_collapsed(&folded, &path);
    let open = !next.contains(&path);
    let model = PivotModel {
        collapsed: next.clone(),
        ..(*shown.model).clone()
    };
    let texts = texts::texts(host);
    let name = match HostLook::new(host) {
        Ok(look) => pivot::group_label(&model, &look, &texts, &path),
        Err(_) => pivot::group_label(&model, &PlainLook, &texts, &path),
    };
    let sentence = texts.group_toggled(&name, model.shown_below(&path), open);
    on_release(|id| {
        SAY.with(|map| map.borrow_mut().remove(&id));
    });
    let id = host_id(host);
    SAY.with(|map| map.borrow_mut().insert(id, sentence));
    press(host, vec![("data-path".to_owned(), raw)]);
    let value = pivot::collapsed_attribute(&next);
    let _ = if value.is_empty() {
        host.remove_attribute(COLLAPSED_ATTRIBUTE)
    } else {
        host.set_attribute(COLLAPSED_ATTRIBUTE, &value)
    };
}

// ---------------------------------------------------------------------------
// The field toolbar (issue #112)
// ---------------------------------------------------------------------------

/// Routes a click inside the toolbar or its menu; `true` when it was one.
fn on_toolbar_click(host: &HtmlElement, target: &Element) -> bool {
    let closest = |selector: &str| target.closest(selector).ok().flatten();
    if let Some(item) = closest(r#"[part="field-menu"] [role^="menuitem"]"#) {
        pick_field(host, &item);
    } else if let Some(button) = closest("button[data-add], button[data-calc]") {
        if button.get_attribute("aria-disabled").as_deref() != Some("true") {
            open_field_menu(host, &button);
        }
    } else if let Some(button) = closest("button[data-remove]") {
        let raw = button.get_attribute("data-remove").unwrap_or_default();
        if let Some((axis, name)) = handle(&raw) {
            act(
                host,
                FieldAction::Remove(axis, name),
                vec![add_button(axis)],
            );
        }
    } else if let Some(button) = closest("button[data-move]") {
        let raw = button.get_attribute("data-move").unwrap_or_default();
        let Some((rest, direction)) = raw.rsplit_once('|') else {
            return true;
        };
        if let Some((axis, name)) = handle(rest) {
            let later = direction == "later";
            let opposite = if later { "earlier" } else { "later" };
            act(
                host,
                FieldAction::Move(axis, name, later),
                vec![
                    ("data-move".to_owned(), raw.clone()),
                    ("data-move".to_owned(), format!("{rest}|{opposite}")),
                ],
            );
        }
    } else {
        return false;
    }
    true
}

/// `axis|name` as written on a chip's buttons.
fn handle(raw: &str) -> Option<(Axis, String)> {
    let (axis, name) = raw.split_once('|')?;
    Some((Axis::from_token(axis)?, name.to_owned()))
}

fn add_button(axis: Axis) -> (String, String) {
    ("data-add".to_owned(), axis.token().to_owned())
}

/// Applies a toolbar action as one view, and says where the focus goes back.
fn act(host: &HtmlElement, action: FieldAction, focus: Vec<(String, String)>) {
    let Ok(offer) = offer(host) else {
        return;
    };
    let next = pivot::apply_field(&view_of(host), &offer, &action);
    press_and_apply(host, &next, focus);
}

/// Opens the menu under `button`. An add button's: what is offered and not
/// in use. A measure's "show as" button's (issue #329): the aggregate itself
/// and the four calculations, the one in use checked.
fn open_field_menu(host: &HtmlElement, button: &Element) {
    let Some(root) = host.shadow_root() else {
        return;
    };
    close_field_menu(host, false);
    let shown = button.get_attribute("data-calc");
    let Some(axis) = (match &shown {
        Some(_) => Some(Axis::Values),
        None => button
            .get_attribute("data-add")
            .and_then(|token| Axis::from_token(&token)),
    }) else {
        return;
    };
    let Ok(offer) = offer(host) else {
        return;
    };
    let Some(document) = host.owner_document() else {
        return;
    };
    let Ok(menu) = document.create_element("div") else {
        return;
    };
    let texts = texts::texts(host);
    let look: Box<dyn PivotLook> = match HostLook::new(host) {
        Ok(look) => Box::new(look),
        Err(_) => Box::new(PlainLook),
    };
    let _ = menu.set_attribute("part", "field-menu");
    let _ = menu.set_attribute("role", "menu");
    let _ = menu.set_attribute("popover", "auto");
    let _ = menu.set_attribute("data-axis", axis.token());
    let label = match &shown {
        // The button's own name: of which measure, and what it shows now.
        Some(_) => button.get_attribute("aria-label").unwrap_or_default(),
        None => button
            .text_content()
            .unwrap_or_default()
            .trim_start_matches('+')
            .trim()
            .to_owned(),
    };
    let _ = menu.set_attribute("aria-label", &label);
    if !texts.lang.is_empty() {
        let _ = menu.set_attribute("lang", &texts.lang);
    }
    let view = view_of(host);
    if let Some(alias) = &shown {
        let _ = menu.set_attribute("data-calc-of", alias);
        let measure = view
            .values
            .iter()
            .find(|value| value["as"].as_str() == Some(alias));
        let current = measure.and_then(pivot::calc_of);
        let offered = measure.map_or(&[][..], pivot::offered);
        for calc in std::iter::once(None).chain(offered.iter().copied().map(Some)) {
            if let Ok(item) = document.create_element("div") {
                let _ = item.set_attribute("role", "menuitemradio");
                let _ = item.set_attribute("aria-checked", &(calc == current).to_string());
                let _ = item.set_attribute("tabindex", "-1");
                let _ =
                    item.set_attribute("data-calc-value", calc.map_or("", |calc| calc.as_str()));
                item.set_text_content(Some(texts.calc(calc)));
                let _ = menu.append_child(&item);
            }
        }
    } else {
        for name in offer.open(&view, axis) {
            if let Ok(item) = document.create_element("div") {
                let _ = item.set_attribute("role", "menuitem");
                let _ = item.set_attribute("tabindex", "-1");
                let _ = item.set_attribute("data-field", &name);
                item.set_text_content(Some(&look.title(&name)));
                let _ = menu.append_child(&item);
            }
        }
    }
    let Ok(menu) = menu.dyn_into::<HtmlElement>() else {
        return;
    };
    let _ = root.append_child(&menu);
    let _ = menu.show_popover();
    let _ = button.set_attribute("aria-expanded", "true");
    if let Ok(button) = button.clone().dyn_into::<HtmlElement>() {
        crate::element::place_under(&menu, &button);
    }
    // Light dismiss (a click outside) closes it; the button says so.
    let owner = host.clone();
    let toggle = Closure::<dyn FnMut(Event)>::new(move |event: Event| {
        let open = js_sys::Reflect::get(&event, &JsValue::from_str("newState"))
            .ok()
            .and_then(|state| state.as_string());
        if open.as_deref() == Some("closed") {
            close_field_menu(&owner, false);
        }
    })
    .into_js_value();
    let _ = menu.add_event_listener_with_callback("toggle", toggle.unchecked_ref());
    // The choice in use where there is one, else the first item.
    if let Ok(Some(first)) = menu.query_selector(r#"[aria-checked="true"], [role="menuitem"]"#)
        && let Ok(first) = first.dyn_into::<HtmlElement>()
    {
        let _ = first.focus();
    }
}

/// The button a menu was opened from, as a selector: a measure's "show as"
/// button, or the add button of the menu's axis.
fn opener(menu: &Element) -> String {
    match menu.get_attribute("data-calc-of") {
        Some(alias) => format!("button{}", selector_of("data-calc", &alias)),
        None => format!(
            "button{}",
            selector_of(
                "data-add",
                &menu.get_attribute("data-axis").unwrap_or_default()
            )
        ),
    }
}

/// Closes the open add menu, and gives its button the focus when asked.
fn close_field_menu(host: &HtmlElement, refocus: bool) {
    let Some(root) = host.shadow_root() else {
        return;
    };
    let Ok(Some(menu)) = root.query_selector(r#"[part="field-menu"]"#) else {
        return;
    };
    let opener = opener(&menu);
    if let Ok(menu) = menu.clone().dyn_into::<HtmlElement>() {
        let _ = menu.hide_popover();
    }
    menu.remove();
    if let Ok(Some(button)) = root.query_selector(&opener) {
        let _ = button.set_attribute("aria-expanded", "false");
        if refocus && let Ok(button) = button.dyn_into::<HtmlElement>() {
            let _ = button.focus();
        }
    }
}

/// A menu item: its field goes on the menu's axis, or — in a measure's "show
/// as" menu — its calculation onto the measure.
fn pick_field(host: &HtmlElement, item: &Element) {
    if let Some(calc) = item.get_attribute("data-calc-value") {
        let Some(alias) = item
            .closest(r#"[part="field-menu"]"#)
            .ok()
            .flatten()
            .and_then(|menu| menu.get_attribute("data-calc-of"))
        else {
            return;
        };
        close_field_menu(host, true);
        act(
            host,
            FieldAction::ShowAs(alias.clone(), opengrid_pivot::Calc::from_name(&calc)),
            vec![("data-calc".to_owned(), alias)],
        );
        return;
    }
    let Some(name) = item.get_attribute("data-field") else {
        return;
    };
    let Some(axis) = item
        .closest(r#"[part="field-menu"]"#)
        .ok()
        .flatten()
        .and_then(|menu| menu.get_attribute("data-axis"))
        .and_then(|token| Axis::from_token(&token))
    else {
        return;
    };
    close_field_menu(host, true);
    act(host, FieldAction::Add(axis, name), vec![add_button(axis)]);
}

/// The add menu's keys: arrows and Home/End move, Enter and Space pick,
/// Escape closes and returns to the button, Tab closes.
fn on_menu_key(event: Event) {
    let Ok(event) = event.dyn_into::<web_sys::KeyboardEvent>() else {
        return;
    };
    #[cfg(feature = "grid")]
    if let Some(input) = event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::HtmlInputElement>().ok())
        .filter(|input| input.has_attribute("data-filter-input"))
        && let Some(root) = event
            .current_target()
            .and_then(|target| target.dyn_into::<web_sys::ShadowRoot>().ok())
        && let Ok(host) = root.host().dyn_into::<HtmlElement>()
        && let Some(list) = root.get_element_by_id(pivot::FILTER_LIST)
    {
        use crate::suggest_field::Keyed;
        match crate::suggest_field::on_key(&event, &input, &list) {
            Keyed::Take(option) => take_suggestion(&host, &option),
            Keyed::Submit => submit_filter(&host, input.value()),
            Keyed::Handled => {}
            // Nothing the field does; the menu code below ignores it too.
            Keyed::Escape | Keyed::Ignored => {}
        }
        return;
    }
    let Some(item) = event
        .target()
        .and_then(|target| target.dyn_into::<Element>().ok())
        .filter(|target| {
            target
                .closest(r#"[part="field-menu"]"#)
                .ok()
                .flatten()
                .is_some()
        })
    else {
        return;
    };
    let Some(host) = event
        .current_target()
        .and_then(|target| target.dyn_into::<web_sys::ShadowRoot>().ok())
        .and_then(|root| root.host().dyn_into::<HtmlElement>().ok())
    else {
        return;
    };
    let Some(menu) = item.closest(r#"[part="field-menu"]"#).ok().flatten() else {
        return;
    };
    let items = menu_items(&menu, r#"[role^="menuitem"]"#);
    match menu_key(&event, &items, &item) {
        // The element with the focus itself, not the item at its place in the
        // list: a field inside the menu is no item, and a space typed into it
        // must not pick the first one.
        Some(MenuAct::Pick(_)) => pick_field(&host, &item),
        Some(MenuAct::Escape) => close_field_menu(&host, true),
        // The focus is left where `Tab` moves it.
        Some(MenuAct::Tab) => close_field_menu(&host, false),
        None => {}
    }
}

/// One attribute of `view`, as [`PivotView::attributes`] writes it.
fn view_attribute(view: &PivotView, name: &str) -> String {
    VIEW_ATTRIBUTES
        .iter()
        .zip(view.attributes())
        .find(|((attribute, _), _)| *attribute == name)
        .map(|(_, value)| value)
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// The filter (issue #114)
// ---------------------------------------------------------------------------

/// The expression field, as the focus goes back to it.
fn filter_input() -> (String, String) {
    ("data-filter-input".to_owned(), String::new())
}

/// A filter chip's remove button, or "Remove all": the filter without it.
fn on_filter_click(host: &HtmlElement, target: &Element) -> bool {
    let closest = |selector: &str| target.closest(selector).ok().flatten();
    let view = view_of(host);
    let parts = pivot::clauses(view.filter.as_ref());
    let (next, focus) = if let Some(button) = closest("button[data-filter-remove]") {
        let Some(index) = button
            .get_attribute("data-filter-remove")
            .and_then(|index| index.parse::<usize>().ok())
        else {
            return true;
        };
        let mut rest = parts;
        if index < rest.len() {
            rest.remove(index);
        }
        // The chip that takes its place, else the one before, else the field.
        let mut focus = Vec::new();
        for at in [Some(index), index.checked_sub(1)].into_iter().flatten() {
            if at < rest.len() {
                focus.push(("data-filter-remove".to_owned(), at.to_string()));
            }
        }
        focus.push(filter_input());
        (pivot::join_clauses(rest), focus)
    } else if closest("button[data-filter-clear]").is_some() {
        (None, vec![filter_input()])
    } else {
        return false;
    };
    set_filter(host, next, focus);
    true
}

/// Writes `filter` into the view — one query, one report — and says where
/// the focus goes back.
fn set_filter(
    host: &HtmlElement,
    filter: Option<opengrid_json::Json>,
    focus: Vec<(String, String)>,
) {
    let next = PivotView {
        filter,
        ..view_of(host)
    };
    press_and_apply(host, &next, focus);
}

/// Applies `next`, and remembers where the focus goes back with its answer. A
/// view that is there already is not asked for, so nothing waits for it.
fn press_and_apply(host: &HtmlElement, next: &PivotView, focus: Vec<(String, String)>) {
    if *next != view_of(host) {
        press(host, focus);
        apply_view(host, next);
    }
}

/// The fields the pivot knows, in the order the probe asks for them: the
/// offered ones, those in use, and the measures'.
#[cfg(feature = "grid")]
fn probe_fields(host: &HtmlElement) -> Vec<String> {
    let view = view_of(host);
    let offer = offer(host).unwrap_or_default();
    let mut fields: Vec<String> = Vec::new();
    let measured = view
        .values
        .iter()
        .chain(&offer.measures)
        .filter_map(|measure| measure["field"].as_str().map(str::to_owned));
    for field in offer
        .fields
        .iter()
        .chain(&view.rows)
        .chain(&view.columns)
        .cloned()
        .chain(measured)
    {
        if !fields.contains(&field) {
            fields.push(field);
        }
    }
    fields
}

#[cfg(feature = "grid")]
thread_local! {
    /// The schema the expression field reads, by host id, with the source and
    /// fields it was asked for.
    static SCHEMAS: RefCell<HashMap<u32, (String, Rc<opengrid_types::Schema>)>> =
        RefCell::new(HashMap::new());
    /// The probes in flight, so typing does not ask again.
    static ASKING: RefCell<std::collections::HashSet<(u32, String)>> =
        RefCell::new(std::collections::HashSet::new());
}

#[cfg(feature = "grid")]
fn forget_schema(id: u32) {
    SCHEMAS.with(|map| map.borrow_mut().remove(&id));
}

/// What a schema is asked of: the source and the fields.
#[cfg(feature = "grid")]
fn schema_key(host: &HtmlElement, fields: &[String]) -> Option<String> {
    let source = host.get_attribute(DATASOURCE_ATTRIBUTE)?;
    (!fields.is_empty()).then(|| format!("{source}\u{0}{}", fields.join("\u{0}")))
}

#[cfg(feature = "grid")]
fn cached_schema(host: &HtmlElement, key: &str) -> Option<Rc<opengrid_types::Schema>> {
    let id = existing_id(host)?;
    SCHEMAS.with(|map| {
        map.borrow()
            .get(&id)
            .filter(|(known, _)| known == key)
            .map(|(_, schema)| schema.clone())
    })
}

/// The types of `fields`, from the cache or asked of the provider.
///
/// The pivot has no schema of its own, and an expression needs the types of
/// the fields it names. They are asked of the provider the pivot has — every
/// one answers a pivot, not every one a query: a pivot over the fields the
/// pivot knows, as rows, under a filter nothing passes. Its answer is the
/// grand total alone, and its columns carry the types.
#[cfg(feature = "grid")]
async fn schema_for(
    host: &HtmlElement,
    fields: &[String],
) -> Result<Rc<opengrid_types::Schema>, String> {
    let (Some(provider), Some(source), Some(first), Some(key)) = (
        provider(host),
        host.get_attribute(DATASOURCE_ATTRIBUTE),
        fields.first(),
        schema_key(host, fields),
    ) else {
        return Err(String::from("no source to ask"));
    };
    if let Some(schema) = cached_schema(host, &key) {
        return Ok(schema);
    }
    let probe = opengrid_json::json!({
        "source": source,
        "rows": fields,
        "columns": [],
        "values": [{ "fn": "count", "as": "opengrid_probe" }],
        "filter": { "and": [
            { "field": first, "op": "is_null" },
            { "field": first, "op": "is_not_null" },
        ] },
    });
    let schema = match JsFuture::from(provider.pivot(&probe.to_string(), "")).await {
        Ok(value) => pivot_json(&value).and_then(|json| {
            let body: opengrid_json::Json =
                opengrid_json::from_str(&json).map_err(|error| error.to_string())?;
            crate::table::parse_result(&body["result"].to_string()).map(|result| result.schema)
        }),
        Err(value) => Err(describe(&value)),
    }?;
    let schema = Rc::new(schema);
    let id = host_id(host);
    on_release(forget_schema);
    SCHEMAS.with(|map| map.borrow_mut().insert(id, (key, schema.clone())));
    Ok(schema)
}

/// The expression field and the list of suggestions it controls.
#[cfg(feature = "grid")]
fn filter_parts(root: &web_sys::ShadowRoot) -> Option<(web_sys::HtmlInputElement, Element)> {
    let input = root
        .query_selector("[data-filter-input]")
        .ok()
        .flatten()?
        .dyn_into::<web_sys::HtmlInputElement>()
        .ok()?;
    Some((input, root.get_element_by_id(pivot::FILTER_LIST)?))
}

/// Typing in the expression field: the list offers what can come next.
#[cfg(feature = "grid")]
fn on_filter_input(event: Event) {
    let Some(root) = event
        .current_target()
        .and_then(|target| target.dyn_into::<web_sys::ShadowRoot>().ok())
    else {
        return;
    };
    let typed_in_filter = event
        .target()
        .and_then(|target| target.dyn_into::<Element>().ok())
        .is_some_and(|target| target.has_attribute("data-filter-input"));
    if let (true, Ok(host)) = (typed_in_filter, root.host().dyn_into::<HtmlElement>()) {
        update_suggestions(&host);
    }
}

/// Fills the list from the input and the schema. The schema comes from an
/// asynchronous probe, asked once the reader first types: until it is known
/// the list stays closed.
#[cfg(feature = "grid")]
fn update_suggestions(host: &HtmlElement) {
    let Some(root) = host.shadow_root() else {
        return;
    };
    let Some((input, list)) = filter_parts(&root) else {
        return;
    };
    // A list opens under the field the reader is in, not under one they left
    // while the schema was on its way.
    if root.active_element().as_ref() != Some(input.as_ref()) {
        return;
    }
    let texts = texts::texts(host);
    let fields = probe_fields(host);
    let key = schema_key(host, &fields);
    let Some(schema) = key.as_deref().and_then(|key| cached_schema(host, key)) else {
        crate::suggest_field::fill(&list, &input, &[], None, &texts, &|name| name.to_owned());
        if let Some(key) = key
            && provider(host).is_some()
            && ASKING.with(|asking| asking.borrow_mut().insert((host_id(host), key.clone())))
        {
            let host = host.clone();
            spawn_local(async move {
                let asked = schema_for(&host, &fields).await;
                ASKING.with(|asking| asking.borrow_mut().remove(&(host_id(&host), key)));
                // A failed probe is said where an expression is applied.
                if asked.is_ok() {
                    update_suggestions(&host);
                }
            });
        }
        return;
    };
    let shown: Vec<String> = fields
        .into_iter()
        .filter(|name| schema.field(name).is_some())
        .collect();
    // The pivot's expression has no `or`.
    let offered = crate::search::suggestions(
        &input.value(),
        &texts.query_and,
        None,
        &crate::search::Columns {
            schema: &schema,
            shown: &shown,
            lookups: &[],
            ignore_case: &[],
            values: &[],
        },
    );
    let look = HostLook::new(host).ok();
    crate::suggest_field::fill(&list, &input, &offered, Some(&schema), &texts, &|name| {
        look.as_ref()
            .map_or_else(|| name.to_owned(), |look| look.title(name))
    });
}

/// Puts the suggested column, operator or joining word into the field,
/// followed by a space, and keeps the focus there.
#[cfg(feature = "grid")]
fn take_suggestion(host: &HtmlElement, option: &Element) {
    let Some((input, _)) = host.shadow_root().and_then(|root| filter_parts(&root)) else {
        return;
    };
    if crate::suggest_field::take(&input, option, &texts::texts(host).query_and, None) {
        let _ = input.focus();
        update_suggestions(host);
    }
}

/// Enter in the expression field: the clauses join the filter.
///
/// The pivot has no schema of its own, and an expression needs the types of
/// the fields it names. They are asked of the provider the pivot has — every
/// one answers a pivot, not every one a query: a pivot over the fields the
/// pivot knows, as rows, under a filter nothing passes. Its answer is the
/// grand total alone, and its columns carry the types. What does not parse is
/// said, and nothing changes.
#[cfg(feature = "grid")]
fn submit_filter(host: &HtmlElement, text: String) {
    if text.trim().is_empty() {
        return;
    }
    if provider(host).is_none() || host.get_attribute(DATASOURCE_ATTRIBUTE).is_none() {
        return;
    }
    let fields = probe_fields(host);
    if fields.is_empty() {
        say(
            host,
            &texts::texts(host).query_problem(&crate::search::Problem::UnknownColumn(
                text.split_whitespace()
                    .next()
                    .unwrap_or_default()
                    .to_owned(),
            )),
        );
        return;
    }
    let host = host.clone();
    spawn_local(async move {
        let texts = texts::texts(&host);
        let schema = match schema_for(&host, &fields).await {
            Ok(schema) => schema,
            Err(message) => {
                say(&host, &texts.error(&message));
                return;
            }
        };
        // `and` alone: an `or` is the grid's (issue #324), not the pivot's.
        let added = match crate::search::parse(&text, &texts.query_and, None, &schema) {
            Ok(crate::search::Parsed::Row(entries)) => {
                match crate::grid::filter_expr(&entries, &schema) {
                    Ok(Some(expr)) => opengrid_json::ToJson::to_json(&expr),
                    Ok(None) => return,
                    Err(problems) => {
                        if let Some(problem) = problems.first() {
                            say(
                                &host,
                                &texts.filter_invalid(&problem.column, &problem.value),
                            );
                        }
                        return;
                    }
                }
            }
            // Two conditions on one field: both, and-ed, typed already.
            Ok(crate::search::Parsed::Tree(tree)) => opengrid_json::ToJson::to_json(&tree),
            Err(problem) => {
                say(&host, &texts.query_problem(&problem));
                return;
            }
        };
        // The expression went into the filter: the field empties, and the
        // redraw keeps it empty (#124 keeps what is still being typed).
        if let Some(input) = host
            .shadow_root()
            .and_then(|root| root.query_selector("[data-filter-input]").ok().flatten())
            .and_then(|input| input.dyn_into::<web_sys::HtmlInputElement>().ok())
        {
            input.set_value("");
        }
        let mut parts = pivot::clauses(view_of(&host).filter.as_ref());
        parts.extend(pivot::clauses(Some(&added)));
        set_filter(&host, pivot::join_clauses(parts), vec![filter_input()]);
    });
}

/// Whether the focus is on nothing: what had it was drawn anew. A reader who
/// went on to another control, here or elsewhere on the page, keeps it.
fn focus_is_nowhere(host: &HtmlElement) -> bool {
    let Some(document) = host.owner_document() else {
        return false;
    };
    document.active_element().is_none_or(|active| {
        document
            .body()
            .is_some_and(|body| active.is_same_node(Some(&body)))
    })
}

/// Gives the pressed control the focus back, once there is one again.
fn refocus(host: &HtmlElement) {
    let Some(id) = existing_id(host) else {
        return;
    };
    let Some(candidates) = PRESSED.with(|map| map.borrow_mut().remove(&id)) else {
        return;
    };
    let Some(root) = host.shadow_root().filter(|_| focus_is_nowhere(host)) else {
        return;
    };
    // The first that is there: a move button at an edge is gone, its
    // opposite is not.
    for (key, value) in candidates {
        if let Ok(Some(button)) = root.query_selector(&selector_of(&key, &value))
            && let Ok(button) = button.dyn_into::<HtmlElement>()
        {
            let _ = button.focus();
            return;
        }
    }
}

/// Puts `text` in the status line without touching what is shown.
fn say(host: &HtmlElement, text: &str) {
    if let Some(status) = host
        .shadow_root()
        .and_then(|root| root.query_selector(r#"[part="status"]"#).ok().flatten())
    {
        status.set_text_content(Some(text));
        let _ = status.set_attribute("data-state", "error");
    }
}

thread_local! {
    /// The answer each pivot shows, by host id: the pivot wire form, as the
    /// provider sent it.
    static SHOWN: RefCell<HashMap<u32, Shown>> = RefCell::new(HashMap::new());
}

/// What a pivot shows: the answer as it came, the model drawn from it, and
/// its status line — enough to draw it again without asking (issue #110).
#[derive(Clone)]
struct Shown {
    answer: Rc<str>,
    model: Rc<PivotModel>,
    status: String,
    state: String,
}

fn forget(id: u32) {
    SHOWN.with(|map| map.borrow_mut().remove(&id));
}

/// Keeps what `host` shows, or forgets what it showed.
fn remember(host: &HtmlElement, shown: Option<(&PivotModel, &str, &str, &str)>) {
    match shown {
        Some((model, answer, status, state)) => {
            on_release(forget);
            let id = host_id(host);
            let shown = Shown {
                answer: Rc::from(answer),
                model: Rc::new(model.clone()),
                status: status.to_owned(),
                state: state.to_owned(),
            };
            SHOWN.with(|map| map.borrow_mut().insert(id, shown));
        }
        None => {
            if let Some(id) = existing_id(host) {
                forget(id);
            }
        }
    }
}

/// [`crate::element::get_pivot`] — the shown pivot as CSV, or `null`.
///
/// The options are read first, so a wrong one is an error whether or not a
/// pivot is shown yet.
pub(crate) fn read_pivot(host: &HtmlElement, options: &JsValue) -> Result<JsValue, JsError> {
    let options = crate::export::pivot_options(options)?;
    let Some((answer, calcs)) = existing_id(host).and_then(|id| {
        SHOWN.with(|map| {
            map.borrow()
                .get(&id)
                .map(|shown| (shown.answer.clone(), shown.model.calcs.clone()))
        })
    }) else {
        return Ok(JsValue::NULL);
    };
    let csv = crate::export::pivot_csv(&answer, &texts::texts(host), &calcs, &options)?;
    Ok(JsValue::from_str(&csv))
}
