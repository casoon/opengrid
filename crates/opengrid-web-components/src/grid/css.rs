//! The grid's stylesheet. The text is `grid.css`, embedded without its comments
//! (`build.rs`, #646); this file fills in the `${name}` placeholders (constants
//! and the three densities) and nothing else.

use super::{
    ACCENT_INK_PROPERTY, ACCENT_PROPERTY, ACCENT_SOFT_PROPERTY, BANDS_ATTRIBUTE, COARSE_ROW_HEIGHT,
    DEFAULT_FOCUS_WIDTH, DEFAULT_ROW_HEIGHT, DENSITIES, DENSITY_ATTRIBUTE, EDITABLE_PROPERTY,
    FILTER_HEIGHT, FILTER_HEIGHT_PROPERTY, FOCUS_WIDTH_PROPERTY, FONT_MONO_PROPERTY, FONT_PROPERTY,
    FONT_SIZE_PROPERTY, HEADER_HEIGHT_PROPERTY, HOVER_PROPERTY, INK_MUTED_PROPERTY, INK_PROPERTY,
    LINE_PROPERTY, LINE_STRONG_PROPERTY, MIN_TARGET_SIZE, NARROW_TOOLBAR, ON_ACCENT_PROPERTY,
    PAD_PROPERTY, RADIUS_PROPERTY, ROW_HEIGHT_PROPERTY, SELECTED_PROPERTY, STATUS_HEIGHT,
    STATUS_HEIGHT_PROPERTY, SURFACE_2_PROPERTY, SURFACE_PROPERTY, TABLE_LEAST_PROPERTY,
};

/// The grid's stylesheet: the `--og-*` defaults, the look, and the
/// positioning rules the virtualized rows need. The same for every grid — it
/// depends on constants only — so the element builds it once and adopts it
/// into each shadow root (`grid_element.rs`) instead of writing a
/// `<style>` element: a page whose `style-src` has no 'unsafe-inline' refuses
/// that element, and an adopted sheet is not governed by `style-src`.
pub fn grid_css() -> String {
    // The three densities, unpacked so the placeholders read as names.
    let (compact_name, compact_row, compact_pad, compact_font) = DENSITIES[0];
    let (_, _, normal_pad, normal_font) = DENSITIES[1];
    let (comfy_name, comfy_row, comfy_pad, comfy_font) = DENSITIES[2];
    let themes = crate::theme::host_rules();
    let value = |name: &str| -> String {
        match name {
            "themes" => themes.to_string(),
            "compact_name" => compact_name.to_string(),
            "compact_row" => compact_row.to_string(),
            "compact_pad" => compact_pad.to_string(),
            "compact_font" => compact_font.to_string(),
            "normal_pad" => normal_pad.to_string(),
            "normal_font" => normal_font.to_string(),
            "comfy_name" => comfy_name.to_string(),
            "comfy_row" => comfy_row.to_string(),
            "comfy_pad" => comfy_pad.to_string(),
            "comfy_font" => comfy_font.to_string(),
            "ACCENT_INK_PROPERTY" => ACCENT_INK_PROPERTY.to_string(),
            "ACCENT_PROPERTY" => ACCENT_PROPERTY.to_string(),
            "ACCENT_SOFT_PROPERTY" => ACCENT_SOFT_PROPERTY.to_string(),
            "BANDS_ATTRIBUTE" => BANDS_ATTRIBUTE.to_string(),
            "COARSE_ROW_HEIGHT" => COARSE_ROW_HEIGHT.to_string(),
            "DEFAULT_FOCUS_WIDTH" => DEFAULT_FOCUS_WIDTH.to_string(),
            "DEFAULT_ROW_HEIGHT" => DEFAULT_ROW_HEIGHT.to_string(),
            "DENSITY_ATTRIBUTE" => DENSITY_ATTRIBUTE.to_string(),
            "EDITABLE_PROPERTY" => EDITABLE_PROPERTY.to_string(),
            "FILTER_HEIGHT" => FILTER_HEIGHT.to_string(),
            "FILTER_HEIGHT_PROPERTY" => FILTER_HEIGHT_PROPERTY.to_string(),
            "FOCUS_WIDTH_PROPERTY" => FOCUS_WIDTH_PROPERTY.to_string(),
            "FONT_MONO_PROPERTY" => FONT_MONO_PROPERTY.to_string(),
            "FONT_PROPERTY" => FONT_PROPERTY.to_string(),
            "FONT_SIZE_PROPERTY" => FONT_SIZE_PROPERTY.to_string(),
            "HEADER_HEIGHT_PROPERTY" => HEADER_HEIGHT_PROPERTY.to_string(),
            "HOVER_PROPERTY" => HOVER_PROPERTY.to_string(),
            "INK_MUTED_PROPERTY" => INK_MUTED_PROPERTY.to_string(),
            "INK_PROPERTY" => INK_PROPERTY.to_string(),
            "LINE_PROPERTY" => LINE_PROPERTY.to_string(),
            "LINE_STRONG_PROPERTY" => LINE_STRONG_PROPERTY.to_string(),
            "MIN_TARGET_SIZE" => MIN_TARGET_SIZE.to_string(),
            "NARROW_TOOLBAR" => NARROW_TOOLBAR.to_string(),
            "ON_ACCENT_PROPERTY" => ON_ACCENT_PROPERTY.to_string(),
            "PAD_PROPERTY" => PAD_PROPERTY.to_string(),
            "RADIUS_PROPERTY" => RADIUS_PROPERTY.to_string(),
            "ROW_HEIGHT_PROPERTY" => ROW_HEIGHT_PROPERTY.to_string(),
            "SELECTED_PROPERTY" => SELECTED_PROPERTY.to_string(),
            "STATUS_HEIGHT" => STATUS_HEIGHT.to_string(),
            "STATUS_HEIGHT_PROPERTY" => STATUS_HEIGHT_PROPERTY.to_string(),
            "SURFACE_2_PROPERTY" => SURFACE_2_PROPERTY.to_string(),
            "SURFACE_PROPERTY" => SURFACE_PROPERTY.to_string(),
            "TABLE_LEAST_PROPERTY" => TABLE_LEAST_PROPERTY.to_string(),
            other => unreachable!("grid.css names an unknown placeholder `${{{other}}}`"),
        }
    };
    let template = include_str!(concat!(env!("OUT_DIR"), "/grid.css")).trim_end_matches('\n');
    let mut styles = String::with_capacity(template.len() * 2);
    let mut rest = template;
    while let Some(start) = rest.find("${") {
        let (text, after) = rest.split_at(start);
        styles.push_str(text);
        let end = after.find('}').expect("grid.css: a `${` without its `}`");
        styles.push_str(&value(&after[2..end]));
        rest = &after[end + 1..];
    }
    styles.push_str(rest);
    styles
}
