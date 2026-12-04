//! The combobox of an expression field, as the grid's search field and the
//! pivot's filter field both have it: the options of the list, the keys that
//! move through it, and taking one.
//!
//! What is offered is [`crate::search::suggestions`]; this is only the DOM
//! side of it, so the two fields cannot drift apart. The element that owns the
//! field decides when the list is filled and what Enter applies.

use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlInputElement, KeyboardEvent};

use opengrid_types::{DataType, Schema};

use crate::search::{Kind, Suggestion};
use crate::texts::GridTexts;

/// What a key in the field came to.
pub(crate) enum Keyed {
    /// Not a key of the combobox.
    Ignored,
    /// Moved, closed or left: nothing more to do.
    Handled,
    /// `Enter` on an option that was arrowed to.
    Take(Element),
    /// `Enter` with none: the field is applied.
    Submit,
    /// `Escape` with the list closed: the owner decides what it empties.
    Escape,
}

/// Fills `list` with `offered`, opens or closes it, and tells the field
/// (`aria-expanded`, no active option). `title` is how a column is read.
pub(crate) fn fill(
    list: &Element,
    input: &HtmlInputElement,
    offered: &[Suggestion],
    schema: Option<&Schema>,
    texts: &GridTexts,
    title: &dyn Fn(&str) -> String,
) {
    list.set_inner_html("");
    let _ = input.remove_attribute("aria-activedescendant");
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };
    for (index, suggestion) in offered.iter().enumerate() {
        let Ok(option) = document.create_element("li") else {
            continue;
        };
        let _ = option.set_attribute("role", "option");
        let _ = option.set_attribute("id", &format!("og-search-option-{index}"));
        let _ = option.set_attribute("aria-selected", "false");
        let _ = option.set_attribute("data-suggestion", &suggestion.text);
        let column = &suggestion.text;
        let _ = option.set_attribute("data-kind", suggestion.kind.token());
        if suggestion.kind == Kind::Operator {
            // The sign and what it means: the sign is what is typed, the words
            // are ours, so they carry our language (F8).
            option.set_text_content(Some(&suggestion.text));
            if let Ok(meaning) = document.create_element("span") {
                if !texts.lang.trim().is_empty() {
                    let _ = meaning.set_attribute("lang", &texts.lang);
                }
                meaning.set_text_content(Some(&format!(
                    " {}",
                    texts.query_operator(&suggestion.text)
                )));
                let _ = option.append_child(&meaning);
            }
            let _ = list.append_child(&option);
            continue;
        }
        if matches!(suggestion.kind, Kind::Join | Kind::Value) {
            // The page's own word, or a value as the data has it.
            option.set_text_content(Some(&suggestion.text));
            let _ = list.append_child(&option);
            continue;
        }
        let _ = option.set_attribute("data-column", column);
        // The title reads; the field name is what the expression takes, so a
        // titled column shows both (issue #66).
        let title = title(column);
        if title == *column {
            option.set_text_content(Some(column));
        } else {
            option.set_text_content(Some(&format!("{title} \u{b7} {column}")));
        }
        // The type beside the name, as the prototype shows it. The option is
        // the page's column name and claims no language; the type is our word
        // (F8), so it carries ours.
        if let Some(field) =
            schema.and_then(|schema| schema.fields().iter().find(|f| f.name.as_str() == column))
            && let Ok(kind) = document.create_element("span")
        {
            let _ = kind.set_attribute("aria-hidden", "true");
            if !texts.lang.trim().is_empty() {
                let _ = kind.set_attribute("lang", &texts.lang);
            }
            let name = match field.data_type {
                DataType::Utf8 => &texts.type_text,
                DataType::Bool => &texts.type_bool,
                DataType::Int64 => &texts.type_integer,
                DataType::Float64 | DataType::Decimal { .. } => &texts.type_number,
                DataType::Date => &texts.type_date,
                DataType::Timestamp => &texts.type_time,
                DataType::ListUtf8 | DataType::ListInt64 => &texts.type_list,
            };
            kind.set_text_content(Some(name));
            let _ = option.append_child(&kind);
        }
        let _ = list.append_child(&option);
    }
    let open = !offered.is_empty();
    let _ = if open {
        list.remove_attribute("hidden")
    } else {
        list.set_attribute("hidden", "")
    };
    let _ = input.set_attribute("aria-expanded", &open.to_string());
}

/// The combobox keys: `↓`/`↑` through the options, `Enter` takes the one
/// arrowed to or says the field is to be applied, `Escape` closes the list,
/// `Tab` closes it and leaves. The focus stays in the field throughout.
pub(crate) fn on_key(event: &KeyboardEvent, input: &HtmlInputElement, list: &Element) -> Keyed {
    let options: Vec<Element> = list
        .query_selector_all("[role=\"option\"]")
        .ok()
        .map(|all| {
            (0..all.length())
                .filter_map(|index| all.item(index))
                .filter_map(|node| node.dyn_into::<Element>().ok())
                .collect()
        })
        .unwrap_or_default();
    let open = !list.has_attribute("hidden") && !options.is_empty();
    let active = input
        .get_attribute("aria-activedescendant")
        .and_then(|id| options.iter().position(|option| option.id() == id));
    let point = |at: usize| {
        for (index, option) in options.iter().enumerate() {
            let _ = option.set_attribute("aria-selected", &(index == at).to_string());
        }
        let _ = input.set_attribute("aria-activedescendant", &options[at].id());
    };
    match event.key().as_str() {
        "ArrowDown" if open => {
            event.prevent_default();
            point(active.map_or(0, |at| (at + 1) % options.len()));
            Keyed::Handled
        }
        "ArrowUp" if open => {
            event.prevent_default();
            point(active.map_or(options.len() - 1, |at| {
                (at + options.len() - 1) % options.len()
            }));
            Keyed::Handled
        }
        "Enter" => {
            event.prevent_default();
            match active.filter(|_| open) {
                Some(at) => Keyed::Take(options[at].clone()),
                None => Keyed::Submit,
            }
        }
        "Escape" if open => {
            event.prevent_default();
            let _ = list.set_attribute("hidden", "");
            let _ = input.set_attribute("aria-expanded", "false");
            let _ = input.remove_attribute("aria-activedescendant");
            Keyed::Handled
        }
        "Escape" => Keyed::Escape,
        "Tab" => {
            let _ = list.set_attribute("hidden", "");
            let _ = input.set_attribute("aria-expanded", "false");
            Keyed::Handled
        }
        _ => Keyed::Ignored,
    }
}

/// Puts the option's column, operator or joining word into the field,
/// followed by a space. The owner refills the list and keeps the focus there.
pub(crate) fn take(
    input: &HtmlInputElement,
    option: &Element,
    and_word: &str,
    or_word: Option<&str>,
) -> bool {
    let Some(text) = option.get_attribute("data-suggestion") else {
        return false;
    };
    let kind = Kind::from_token(option.get_attribute("data-kind").as_deref());
    input.set_value(&crate::search::complete(
        &input.value(),
        and_word,
        or_word,
        &Suggestion { kind, text },
    ));
    true
}
