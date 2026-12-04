//! The search field: the field, its hint and its list of suggestions, and what typing in it does.

use super::*;

/// The field, its hint and its list, if the grid has them.
fn search_parts(root: &ShadowRoot) -> Option<(HtmlInputElement, Element, Element)> {
    let input = root
        .query_selector("[part=\"search-input\"]")
        .ok()
        .flatten()?
        .dyn_into::<HtmlInputElement>()
        .ok()?;
    let hint = root
        .query_selector("[part=\"search-hint\"]")
        .ok()
        .flatten()?;
    let list = root
        .query_selector("[part=\"search-list\"]")
        .ok()
        .flatten()?;
    Some((input, hint, list))
}

/// Typing: the hint says whether the input reads as a filter, the list offers
/// the columns the last word could be.
pub(super) fn on_search_input(event: Event) {
    let Some(root) = current_shadow_root(&event) else {
        return;
    };
    let Some(target) = event
        .target()
        .and_then(|node| node.dyn_into::<Element>().ok())
    else {
        return;
    };
    if target.get_attribute("part").as_deref() != Some("search-input") {
        return;
    }
    let Ok(host) = root.host().dyn_into::<HtmlElement>() else {
        return;
    };
    update_search(&host, &root);
}

fn update_search(host: &HtmlElement, root: &ShadowRoot) {
    let Some((input, hint, list)) = search_parts(root) else {
        return;
    };
    let value = input.value();
    let columns = columns_of(host);
    let texts = texts(host);
    let query = crate::search::looks_like_query(&value);
    let _ = if query {
        hint.remove_attribute("hidden")
            .and(input.set_attribute("data-query", ""))
    } else {
        hint.set_attribute("hidden", "")
            .and(input.remove_attribute("data-query"))
    };

    let schema = runtime(host).map(|runtime| runtime.borrow().state.schema().clone());
    let mut date_hint = false;
    let offered = schema.as_ref().map_or_else(Vec::new, |schema| {
        let (lookups, ignore_case) = typing_columns(host, schema);
        let values = facet_values(host);
        let columns = crate::search::Columns {
            schema,
            shown: &columns,
            lookups: &lookups,
            ignore_case: &ignore_case,
            values: &values,
        };
        date_hint = crate::search::hint(&value, &texts.query_and, Some(&texts.query_or), &columns)
            .is_some();
        crate::search::suggestions(&value, &texts.query_and, Some(&texts.query_or), &columns)
    });
    // Where a date is typed the hint says how it is written. It is no option
    // of the list — taking it would write nothing — so it is the field's
    // description, only while it applies. `aria-description`, not
    // `aria-describedby`: the field's label is a hidden element, and with a
    // reference to a description axe takes the field for one labelled by its
    // description alone.
    if date_hint {
        hint.set_text_content(Some(&texts.query_date_hint));
        let _ = hint.remove_attribute("hidden");
        let _ = input.set_attribute("aria-description", &texts.query_date_hint);
    } else {
        hint.set_text_content(Some(&texts.search_hint));
        let _ = input.remove_attribute("aria-description");
    }
    crate::suggest_field::fill(&list, &input, &offered, schema.as_ref(), &texts, &|name| {
        texts.column(name).to_owned()
    });
}

/// The values the facets have already loaded, by column, as an expression
/// writes them. Read from memory: a keystroke asks the source for nothing. A
/// scaled column is left out — its facet keys are the stored integers, and an
/// expression is written in the scale — and so is NULL, which the language has
/// no way to write.
fn facet_values(host: &HtmlElement) -> Vec<(String, Vec<String>)> {
    let Some(runtime) = runtime(host) else {
        return Vec::new();
    };
    let styles = presentation::styles(host);
    runtime
        .borrow()
        .facet
        .facet_domain
        .iter()
        .filter(|(column, _)| styles.scale(column).is_none())
        .map(|(column, groups)| {
            let values = groups
                .iter()
                .filter_map(|group| match &group.key {
                    opengrid_json::Json::String(text) => Some(text.clone()),
                    opengrid_json::Json::Number(number) => Some(number.to_string()),
                    _ => None,
                })
                .collect();
            (column.clone(), values)
        })
        .collect()
}

/// The combobox keys: `↓`/`↑` through the suggestions, `Enter` takes one or
/// applies the field, `Escape` closes the list — or, when it is closed, empties
/// the field and the search. The focus stays in the field throughout.
pub(super) fn on_search_key(host: &HtmlElement, event: &KeyboardEvent, target: &Element) {
    let Some(root) = host.shadow_root() else {
        return;
    };
    if target.get_attribute("part").as_deref() != Some("search-input") {
        return;
    }
    let Some((input, _, list)) = search_parts(&root) else {
        return;
    };
    use crate::suggest_field::Keyed;
    match crate::suggest_field::on_key(event, &input, &list) {
        Keyed::Take(option) => take_suggestion(host, &option),
        Keyed::Submit => apply_search(host),
        Keyed::Escape => {
            event.prevent_default();
            input.set_value("");
            update_search(host, &root);
            let had =
                runtime(host).is_some_and(|runtime| !runtime.borrow().query.search_text.is_empty());
            if had {
                if let Some(runtime) = runtime(host) {
                    runtime.borrow_mut().query.search_text.clear();
                }
                apply_facets(host);
            }
        }
        Keyed::Handled | Keyed::Ignored => {}
    }
}

/// The columns that are compared by their key, and those whose `~` and `^`
/// ignore case: what an expression's operators depend on besides the type.
fn typing_columns(
    host: &HtmlElement,
    schema: &opengrid_types::Schema,
) -> (Vec<String>, Vec<String>) {
    let styles = presentation::styles(host);
    let lookups = columns_of(host)
        .into_iter()
        .filter(|name| styles.lookup(name).is_some())
        .collect();
    // `~` and `^` ignore case wherever the text column's filters do
    // (issue #625).
    (lookups, text_columns(host, schema, false))
}

/// Puts the suggested column, operator or joining word into the field,
/// followed by a space, and keeps the focus there — the next thing to type is
/// what follows it.
pub(super) fn take_suggestion(host: &HtmlElement, option: &Element) {
    let Some(root) = host.shadow_root() else {
        return;
    };
    let Some((input, _, _)) = search_parts(&root) else {
        return;
    };
    let texts = texts(host);
    if !crate::suggest_field::take(&input, option, &texts.query_and, Some(&texts.query_or)) {
        return;
    }
    update_search(host, &root);
    let _ = input.focus();
}

/// Applies the field: an expression becomes filter-row entries — or, with an
/// `or`, the nested filter — anything else a free-text search.
///
/// An expression that does not parse is **said**, and the field keeps it so
/// it can be corrected — falling back to free text would look like it worked
/// and show the wrong rows.
fn apply_search(host: &HtmlElement) {
    let Some(root) = host.shadow_root() else {
        return;
    };
    let Some((input, _, list)) = search_parts(&root) else {
        return;
    };
    let Some(runtime) = runtime(host) else {
        return;
    };
    let value = input.value();
    let columns = columns_of(host);
    let texts = texts(host);
    let _ = list.set_attribute("hidden", "");
    let _ = input.set_attribute("aria-expanded", "false");

    if crate::search::looks_like_query(&value) {
        let schema = runtime.borrow().state.schema().clone();
        let styles = presentation::styles(host);
        let (lookups, ignore_case) = typing_columns(host, &schema);
        // A scaled column's value is written as the scaled number (issue #537).
        let scales: Vec<(String, u8)> = columns
            .iter()
            .filter_map(|name| Some((name.clone(), styles.scale(name)?)))
            .collect();
        let typing = crate::search::Typing {
            scales: &scales,
            notation: paste::notation_of(host),
            ignore_case: &ignore_case,
        };
        match crate::search::parse_typed(
            &value,
            &texts.query_and,
            Some(&texts.query_or),
            &schema,
            &lookups,
            &typing,
        ) {
            // With an `or` it is the nested filter (issue #324): the one
            // place such a filter lives, and it replaces the one there was.
            Ok(crate::search::Parsed::Tree(tree)) => {
                input.set_value("");
                update_search(host, &root);
                builder::set(host, Some(tree));
            }
            Ok(crate::search::Parsed::Row(entries)) => {
                // Written into the filter row's own fields and applied by its
                // own code: one place a filter lives (F5).
                for entry in &entries {
                    let Some(col) = columns.iter().position(|name| name == &entry.column) else {
                        continue;
                    };
                    if let Some(operator) = OperatorControl::of(&root, col) {
                        operator.set_value(entry.op.as_str());
                    }
                    if let Some(field) = ValueControl::of(&root, col) {
                        field.set_disabled(false);
                        field.set_value(&entry.value);
                    }
                }
                input.set_value("");
                update_search(host, &root);
                apply_filters(host);
            }
            Err(problem) => {
                runtime
                    .borrow_mut()
                    .state
                    .set_status(GridStatus::Error(texts.query_problem(&problem)));
                render(host, false);
            }
        }
        return;
    }

    runtime.borrow_mut().query.search_text = value.trim().to_owned();
    apply_facets(host);
}
