//! The plain part of `set_choices`: what a choice is, and what is asked of lists
//! of them — which value a list allows, what several rows' lists share.
//!
//! Reading a list from what the page gave (`set_choices` takes an array or a
//! function per column) is DOM glue in `grid_element::combo`; this stays free of
//! it, so it compiles and is tested on the host (issue #636).

use std::collections::HashSet;

/// One choice: what is stored, and what is shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Choice {
    pub value: String,
    pub label: String,
}

impl Choice {
    /// A choice shown as `label`; an empty or missing label is the value.
    pub(crate) fn new(value: String, label: Option<String>) -> Self {
        let label = label
            .filter(|label| !label.is_empty())
            .unwrap_or_else(|| value.clone());
        Self { value, label }
    }
}

/// The first of `values` the list does not hold, if there is one.
pub(crate) fn first_outside<'a>(
    choices: &[Choice],
    values: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    values
        .into_iter()
        .find(|value| !choices.iter().any(|choice| choice.value == *value))
}

/// The choices every one of `lists` holds, in the order and under the labels of
/// the first list — what a value set for several rows may be (issue #636).
pub(crate) fn intersection(lists: &[Vec<Choice>]) -> Vec<Choice> {
    let Some((first, rest)) = lists.split_first() else {
        return Vec::new();
    };
    // A set per list: "select all" over a "parent" column is rows × rows values.
    let rest: Vec<HashSet<&str>> = rest
        .iter()
        .map(|list| list.iter().map(|choice| choice.value.as_str()).collect())
        .collect();
    first
        .iter()
        .filter(|choice| rest.iter().all(|list| list.contains(choice.value.as_str())))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(values: &[&str]) -> Vec<Choice> {
        values
            .iter()
            .map(|value| Choice::new((*value).to_owned(), None))
            .collect()
    }

    #[test]
    fn an_empty_label_is_the_value() {
        assert_eq!(Choice::new("a".into(), Some(String::new())).label, "a");
        assert_eq!(Choice::new("a".into(), None).label, "a");
        assert_eq!(Choice::new("a".into(), Some("Alpha".into())).label, "Alpha");
    }

    #[test]
    fn outside_names_the_first_value_the_list_lacks() {
        let choices = list(&["5a", "5b"]);
        assert_eq!(first_outside(&choices, ["5a", "5b"]), None);
        assert_eq!(first_outside(&choices, ["5a", "6c", "7d"]), Some("6c"));
        assert_eq!(first_outside(&[], ["x"]), Some("x"));
        assert_eq!(first_outside(&choices, []), None);
    }

    #[test]
    fn intersection_keeps_the_first_lists_order_and_labels() {
        let mut first = list(&["c", "a", "b"]);
        first[1].label = "Alpha".into();
        let lists = [first, list(&["b", "a"]), list(&["a", "b", "z"])];
        let shared = intersection(&lists);
        assert_eq!(
            shared,
            vec![
                Choice::new("a".into(), Some("Alpha".into())),
                Choice::new("b".into(), None)
            ]
        );
    }

    #[test]
    fn intersection_of_disjoint_or_no_lists_is_empty() {
        assert!(intersection(&[list(&["a"]), list(&["b"])]).is_empty());
        assert!(intersection(&[]).is_empty());
        assert_eq!(intersection(&[list(&["a", "b"])]), list(&["a", "b"]));
    }
}
