//! Tests: The stylesheet: custom properties, themes, focus and wrapping rules.

use super::super::*;
use super::support::*;

/// A control that takes its text colour from the theme takes its background
/// from it too. Otherwise the background is the system's `ButtonFace` or
/// `Field`, which follows the page's `color-scheme` and not the theme: the
/// light ink of a dark theme on a mid-grey button read at 4.34:1 (point 69).
#[test]
fn a_themed_control_colour_comes_with_its_background() {
    let styles = grid_css();

    let mut checked = 0;
    for rule in styles.split('}') {
        let Some((selector, body)) = rule.split_once('{') else {
            continue;
        };
        let control = ["button", "input", "select"]
            .iter()
            .any(|tag| selector.split([' ', ',', '>']).any(|part| part == *tag));
        if control && body.contains("color:") && !body.contains("accent-color") {
            checked += 1;
            assert!(
                body.contains("background"),
                "{} sets a colour but leaves the background to the system",
                selector.trim()
            );
        }
    }
    assert!(checked >= 4, "the check found the control rules");
}

/// Every themeable property is declared on `:host` with a default, so a page
/// can override one without knowing the others.
#[test]
fn the_stylesheet_declares_every_custom_property() {
    let styles = grid_css();

    for property in SET_TOKENS.iter().chain(COMPUTED_TOKENS) {
        assert!(
            styles.contains(&format!("{property}:")),
            "{property} has no default"
        );
        assert!(
            styles.contains(&format!("var({property})")),
            "{property} is declared but never used"
        );
    }

    // Every computed colour is reset under a forced palette. A `color-mix`
    // of two system colours resolves unpredictably, and the user's palette
    // is the one that has to win.
    let forced = styles
        .split("forced-colors: active")
        .nth(1)
        .expect("the stylesheet has a forced-colors block");
    let forced = &forced[..forced
        .find("prefers-reduced-motion")
        .unwrap_or(forced.len())];
    for property in COMPUTED_TOKENS {
        assert!(
            forced.contains(&format!("{property}:")),
            "{property} survives a forced palette"
        );
    }
    assert!(
        !forced.contains("color-mix"),
        "a forced palette must resolve to system colours, not to a mix"
    );
    // A forced palette drops `box-shadow`: a selected row keeps a border.
    assert!(
        forced.contains("tr[data-selected=\"true\"] > :first-child")
            && forced.contains("border-inline-start"),
        "a selected row must stay visible under a forced palette"
    );

    // The focus ring does not hang off the accent: a pale accent would make
    // it invisible, and the ring is not decoration.
    let ring = styles
        .split("th:focus, td:focus")
        .nth(1)
        .expect("the stylesheet draws a focus ring");
    let ring = &ring[..ring.find('}').unwrap_or(ring.len())];
    assert!(
        ring.contains("Highlight") && !ring.contains(ACCENT_PROPERTY),
        "the focus ring must not be themable away"
    );

    // The two guarantees a theme must not be able to switch off.
    assert!(styles.contains("forced-colors: active"));
    assert!(styles.contains("prefers-reduced-motion: reduce"));
}

/// The unfolding of a truncated value (point 47) is three rules that only
/// work together: wrapping, breaking a word without spaces, and a raised,
/// opaque row to grow over the ones below.
#[test]
fn the_stylesheet_unfolds_the_focused_cell() {
    let styles = grid_css();

    for rule in [
        "tbody td:focus",
        "white-space: normal",
        "overflow-wrap: anywhere",
        "tbody tr:has(:focus)",
        "z-index: 1",
        "scroll-margin-top",
    ] {
        assert!(styles.contains(rule), "the unfold rules lost {rule:?}");
    }
}

/// A group's label is wider than its cell on purpose; unfolding it on
/// focus would wrap it inside the narrow first column.
#[test]
fn a_focused_group_label_stays_on_one_line() {
    let styles = grid_css();
    let rule = styles
        .split("tr[data-kind=\"group\"] td[data-col=\"0\"] {")
        .nth(1)
        .and_then(|rest| rest.split('}').next())
        .expect("the group label rule");
    assert!(rule.contains("white-space: nowrap"), "{rule}");
}

/// The comments of `grid.css` are not embedded (#646): they are a fifth of the
/// file and would be carried in the module. Every rule is still there.
#[test]
fn the_embedded_stylesheet_has_no_comments_but_every_rule() {
    let source = include_str!("../grid.css");
    let styles = grid_css();

    assert!(!styles.contains("/*"), "a comment is embedded");
    assert!(
        styles.len() * 4 < source.len() * 3,
        "the comments and indentation are stripped"
    );

    let mut checked = 0;
    for line in source.lines().map(str::trim) {
        let is_selector = line.ends_with('{')
            && !line.contains("${")
            && !line.contains("/*")
            && !line.contains("*/");
        if is_selector {
            checked += 1;
            assert!(styles.contains(line), "the rule `{line}` is not embedded");
        }
    }
    assert!(checked >= 40, "the check found the rules ({checked})");
}
