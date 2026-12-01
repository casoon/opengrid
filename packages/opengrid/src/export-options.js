/** The names and media types an export is told with; the providers and `exportRows` read the same ones. Internal. */

/** The media type of each export's `Blob`. */
export const EXPORT_TYPES = {
  csv: "text/csv;charset=utf-8",
  json: "application/json",
  xlsx: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
};

/** The options of `exportPivot`, the function and the providers' method. */
export const PIVOT_EXPORT_OPTIONS = ["format", "texts", "signal"];

/** The options of `exportRows` that are its own. */
export const EXPORT_OPTIONS = ["format", "chunkSize", "maxRows", "onProgress", "signal", "headers"];

/**
 * The options handed to `export_csv` — only these, whatever else is passed.
 * The same list as `CSV_OPTION_KEYS` in
 * crates/opengrid-web-components/src/export.rs, which reads them; the two
 * must stay in step (a test in that crate's api.rs compares them).
 */
export const CSV_OPTIONS = ["delimiter", "bom", "protectFormulas", "null"];

/** A result without rows or columns: enough for `export_csv` to read its options. */
export const NO_ROWS = '{"total_count":0,"columns":[]}';
