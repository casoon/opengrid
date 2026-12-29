# Changelog

Notable changes to `@casoon/opengrid` and the `opengrid-*` crates. The npm
package and the crates carry the same version and are released together, so one
entry covers both. The crates are published on [crates.io](https://crates.io);
the npm package on npm.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and
the versions follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html)
with the `0.x` reading written down in [docs/releasing.md](https://github.com/casoon/opengrid/blob/main/docs/releasing.md): a
minor bump may break the API, a patch bump may not.

Two things belong in every release entry and are easy to leave out:

- **What breaks**, named, whenever the minor version moves. "Renamed X to Y" is
  an entry; "various improvements" is not.
- **Which screen-reader pairings were tested**, and which were not. An untested
  pairing is a documented gap until 1.0, so it has to be documented.

## [Unreleased]

### Changed

- **Pages:** the project site shows the changelog at
  [/changelog/](https://casoon.github.io/opengrid/changelog/); its links lead to the site's docs
  instead of files in the repository.
- **Pages:** the project site uses the current shared theme (0.30.4).
- **Pages:** the footer links the matching CASOON service page.
- **Contributors:** `scripts/vo-log.mjs` reads VoiceOver again: its AppleScript named a variable
  `front`, an AppleScript keyword, and failed on its first poll; nothing spoken yet is no longer
  logged as `missing value` ([#668](https://github.com/casoon/opengrid/issues/668)).
- **Contributors:** `just package` knows again which binaryen CI pins and warns only about another
  one.
- **Contributors:** Dependabot also updates the packages of `site/` and `bench/`.

### Fixed

- **Planner:** a query split between a source and the tab no longer computes on an answer the
  source cut at its row limit; it fails and says how many rows are missing. An aggregate that is
  not in `select` and a `count(*)` on its own survive the split
  ([#697](https://github.com/casoon/opengrid/issues/697)).
- **Engine:** a sort by several columns, which every export in the browser is, no longer reserves the
  length of the first row's text for every row. One long text could take gigabytes and stop the
  engine ([#700](https://github.com/casoon/opengrid/issues/700)).
- **Engine:** a `NaN` whose sign bit is set sorts after the numbers, as every other
  ([#700](https://github.com/casoon/opengrid/issues/700)).
- **Engine:** an `avg` over decimals adds them exactly and divides once, as PostgreSQL does; values
  that cancel give 0 ([#707](https://github.com/casoon/opengrid/issues/707)).
- **Server:** a source that only hands out rows (`Rows`) averages integers of any size, and answers a
  cycle in a tree as an error of the data instead of an outage
  ([#707](https://github.com/casoon/opengrid/issues/707)).
- **Pivot:** a measure whose alias has more than 60 characters no longer stops the engine or the
  server ([#704](https://github.com/casoon/opengrid/issues/704)).
- **Pivot:** the answer to a pivot without row dimensions and without a matching row can be read
  ([#704](https://github.com/casoon/opengrid/issues/704)).
- **Loader:** several `loadStream` calls on one provider at the same time wait for each other. They
  mixed their files into one source ([#698](https://github.com/casoon/opengrid/issues/698)).
- **Export:** `exportRows` exports views with list columns; it was refused, because the lists were
  added to the sort ([#701](https://github.com/casoon/opengrid/issues/701)).
- **MCP:** integers beyond 2^53 stay exact in filters and in the rows `opengrid_selection` answers,
  where such an integer is a string of its digits
  ([#706](https://github.com/casoon/opengrid/issues/706)).
- **MCP:** a view the model sets while a change of the reader is being counted is no longer
  overwritten, and a selection is read under the query it was made on
  ([#706](https://github.com/casoon/opengrid/issues/706)).
- **Server:** the remembered row count of a query lives `count_cache_ttl` from when it was
  counted, however often it is read, and a query that runs while the source changes no longer puts
  the old count back ([#705](https://github.com/casoon/opengrid/issues/705)).
- **Formats:** a column of dates with `kind: "date"` shows its day in every time zone; west of UTC
  it showed the day before ([#699](https://github.com/casoon/opengrid/issues/699)).
- **MySQL:** a sum that does not fit its type is an error instead of the largest number that does,
  a failed statement no longer interrupts the next one on its connection, and `icontains` keeps
  the rest of the filter in the database ([#703](https://github.com/casoon/opengrid/issues/703)).
- **Grid:** a grouping or a facet with more values than the source sends in one answer says so
  (`tooManyValues`) instead of showing some of them as all
  ([#708](https://github.com/casoon/opengrid/issues/708)).
- **Grid:** with `page-size`, a changed filter, search, facet, sort or view starts at the first
  page instead of showing an empty one, and the arrow keys stop at the end of the page
  ([#720](https://github.com/casoon/opengrid/issues/720)).
- **Grid:** moving, hiding or showing a column keeps the sort, the filters, the facets and the
  selection by key; only a hidden column's own filter goes with it
  ([#721](https://github.com/casoon/opengrid/issues/721)).
- **Grid:** a page language that is no language tag (`lang="de_DE"`) no longer stops the module
  when a number is edited or pasted, and numbers can be typed on pages in Persian or Arabic
  ([#723](https://github.com/casoon/opengrid/issues/723)).
- **Worker:** a worker that cannot start (a missing file, a CSP that blocks it) is an error in the
  grid instead of "Loading …" without end, and the next call tries again
  ([#724](https://github.com/casoon/opengrid/issues/724)).
- **Table:** `set_texts`, `set_formats`, `set_columns`, `set_provider` and moving the element in
  the page keep the sort the reader chose ([#725](https://github.com/casoon/opengrid/issues/725)).
- **Pivot:** without a row dimension the status line no longer says "No matches" over the values
  ([#726](https://github.com/casoon/opengrid/issues/726)).
- **Editing:** closing an editor or saving the record form without typing changes nothing and
  fires no event, also over `NULL`, line breaks and spaces at the ends; typed text keeps its
  spaces ([#727](https://github.com/casoon/opengrid/issues/727)).
- **Grid:** a click on a group header or a total leaves the selection as it is; it was cleared
  without an `opengrid-selection-change` ([#728](https://github.com/casoon/opengrid/issues/728)).
- **Grid:** the arrow and page keys in the selection column scroll on past the loaded rows instead
  of losing the focus ([#729](https://github.com/casoon/opengrid/issues/729)).
- **Connectors:** `min` and `max` of a text, groups of a text and, on SQLite, comparisons follow
  the binary order whatever collation the column was declared with; sorting by a text `min` or
  `max` no longer fails on PostgreSQL ([#702](https://github.com/casoon/opengrid/issues/702)).
- **PostgreSQL:** `min` and `max` of a boolean, and `has_all` on `int[]`, `smallint[]` and
  `varchar[]` columns, are answered instead of failing
  ([#702](https://github.com/casoon/opengrid/issues/702)).
- **Grid:** `refresh` no longer shows an added row twice once it is saved, and says when it drops
  a selection; `set_provider` on a grid in the page asks for the groups, the tree and the facet
  values of the new source ([#722](https://github.com/casoon/opengrid/issues/722)).
- **Server:** `GET /watch/{source}` sends its keep-alive however often other sources change, and lets
  go of a client that left or stopped reading ([#745](https://github.com/casoon/opengrid/issues/745)).
- **Server:** `allow_origin("*")` is an error of `build()`; it panicked in `router()`. So is an origin
  with a path or a trailing slash, which matched nothing ([#746](https://github.com/casoon/opengrid/issues/746)).
- **Server:** an Excel export whose client left ends at once and gives its place among
  `max_concurrent_exports` back ([#747](https://github.com/casoon/opengrid/issues/747)).
- **`opengrid-server`:** the cause of a failure is on stderr under the reference the caller got; it was
  written nowhere ([#743](https://github.com/casoon/opengrid/issues/743)).
- **`opengrid-server`:** Ctrl-C and SIGTERM end it while a page watches a source; running answers
  finish, and a second signal ends it at once ([#744](https://github.com/casoon/opengrid/issues/744)).
- **Grid:** a header drag the browser cancels leaves the column where it was
  ([#749](https://github.com/casoon/opengrid/issues/749)).
- **Grid:** after a change of `row-key`, edits and selections name records by the new field; they kept
  the old one's values. The rows are asked for again, and undo starts anew
  ([#750](https://github.com/casoon/opengrid/issues/750)).
- **Grid:** new rows can be pasted into a grid whose required column is read-only
  ([#751](https://github.com/casoon/opengrid/issues/751)).
- **Grid:** `set_columns(host, {})`, and `presentation: undefined` of `connect`, take the presentation
  away; everything but pins stayed ([#756](https://github.com/casoon/opengrid/issues/756)).
- **Pivot:** the keyboard focus stays on a control whose name holds a backslash and comes back after a
  reload, and it is no longer taken from a reader who went on to another field
  ([#752](https://github.com/casoon/opengrid/issues/752)).
- **Pivot:** an answer of a page's own provider that cannot be drawn is an error in the status line; it
  stopped every element on the page ([#753](https://github.com/casoon/opengrid/issues/753)).
- **Pivot:** every `set_columns` option but `title` is reported, as documented; eight were ignored
  without a word ([#754](https://github.com/casoon/opengrid/issues/754)).
- **Vue:** a new `provider` that comes with a new `view` is asked once, for that view; it was asked for
  the old one first ([#755](https://github.com/casoon/opengrid/issues/755)).
- **Server:** the names of columns outside `allowed_fields` can no longer be found out: an alias may
  have such a name, and a flat tree no longer fails over a hidden `level` or `path`. With a row
  filter, a filter may be nested as deep as without one
  ([#748](https://github.com/casoon/opengrid/issues/748)).
- **Grid:** in a CSS grid, a flex row or anything else that sizes to its content, the grid no longer
  gets wider without end; as a grid or flex item it stays inside its container and scrolls wide
  columns ([#764](https://github.com/casoon/opengrid/issues/764)).
- **Pages:** the grids on [/first-look/](https://casoon.github.io/opengrid/first-look/) load again;
  they stayed empty since 0.24.0. The one under *Views are values* no longer runs out of its frame.

## [1.0.0-rc.1] - 2026-12-10

The first release candidate for 1.0. The public API is frozen: no breaking change is planned
before `1.0.0`, and what still changes is a fix. On npm it is published under the dist-tag
`next` (`npm install @casoon/opengrid@next`), so a plain install keeps 0.25; the crates are
prereleases, which cargo takes only when asked for by name (`opengrid-engine = "1.0.0-rc.1"`).

Not yet verified by a screen reader: no pass with assistive technology has been recorded for this
release ([#5](https://github.com/casoon/opengrid/issues/5)). The keyboard and `axe-core` checks run on
every change. The manual Safari and Firefox pass and the pass on touch devices are still open
([#666](https://github.com/casoon/opengrid/issues/666), [#667](https://github.com/casoon/opengrid/issues/667)).

**What breaks:** nothing for a page — no element, attribute, event, part, text key or module
function is renamed or removed. An event now spells an infinite float `Infinity`/`-Infinity`
instead of `inf`. In Rust: the PostgreSQL crate and type are renamed, and five unused or
duplicated public items and the compiler re-exports of the PostgreSQL crate are gone (below).

### Added

- **Rust:** `opengrid_export::EnglishPivotLabels`, the element's English pivot words as a `PivotLabels` with their constants; the element's and the server's defaults are pinned to them ([#677](https://github.com/casoon/opengrid/issues/677)).
- **Rust:** `opengrid_connector::rows_query` and `engine_answer`, the engine's answer over rows a
  source sends when it cannot answer a query by itself. `Connector::tree`'s default and the MySQL
  connector use them instead of a copy each ([#677](https://github.com/casoon/opengrid/issues/677)).
- **Rust:** `Value::to_wire_string`, a value as text in the wire notation (`None` for NULL). The
  export, the PostgreSQL parameters and MySQL's text parameters use it instead of a copy each
  ([#677](https://github.com/casoon/opengrid/issues/677)).
- **Rust:** `opengrid-sql` reads an answer back as text for the connectors that need it:
  `wrap_for_reading`, `value_from_text`, `columns_of`, `output_of` and `count_of_rows`. The
  PostgreSQL and MySQL connectors share them instead of a copy each
  ([#677](https://github.com/casoon/opengrid/issues/677)).

### Changed

- **Rust:** the PostgreSQL crate is `opengrid-connector-postgres` now, and its type
  `PostgresConnector`, named like the SQLite and MySQL connectors. 0.25 is the last version of
  `opengrid-datasource-postgres` and `PostgresDataSource`; only the names change
  ([#677](https://github.com/casoon/opengrid/issues/677)).
- **Contributors:** a prerelease such as `1.0.0-rc.1` is published to npm under the dist-tag
  `next` and marked as a prerelease on GitHub; npm 11 refused it without a tag.
- **Contributors:** `just set-version` writes a prerelease's whole version into the README's
  `[dependencies]` example, since cargo does not match `1.0.0-rc.1` with `"1.0"`.

### Removed

- **Rust:** `opengrid_sql::mysql_read_as_text` is gone; `Dialect::read_column` on `MySql` gives the
  same expression ([#677](https://github.com/casoon/opengrid/issues/677)).
- **Rust:** the PostgreSQL crate no longer re-exports `CompileError`, `CompiledQuery` and
  `QueryCompiler`; import them from `opengrid-sql`, where they are defined. `PostgresCompiler` stays
  ([#677](https://github.com/casoon/opengrid/issues/677)).
- **Rust:** four public items that nothing used are gone: `DataType::is_decimal` and `DataType::is_exact` in `opengrid-types`, `Bitmap::all_set` in `opengrid-columns` and `Number::is_float` in `opengrid-json` ([#677](https://github.com/casoon/opengrid/issues/677)).

### Fixed

- **Grid:** an event names an infinite float as `Infinity` or `-Infinity`, as the wire does, instead
  of `inf`, which a page's `Number()` reads as NaN; a cell without a format shows the same word
  ([#677](https://github.com/casoon/opengrid/issues/677)).
- **Rust:** the API docs no longer point to numbered steps of an unpublished plan or to its
  files; each comment says what the code does
  ([#677](https://github.com/casoon/opengrid/issues/677)).

## [0.25.0] - 2026-12-05

Not yet verified by a screen reader: no pass with assistive technology has been recorded for this
release ([#5](https://github.com/casoon/opengrid/issues/5)). The keyboard and `axe-core` checks run on
every change. The new row's start values, the title row of a pasted block and the taller paste preview
were tried in Chromium only: not with a finger, not in WebKit or Firefox by hand, and not with
assistive technology.

**What breaks:** nothing is renamed or removed. New: the column option `newValue`, the part
`paste-titles` and the texts `pasteTitles` and `pasteTitlesAsData`. A pasted block whose first row
matches the column titles no longer pastes that row; the preview offers to paste it as data after all.
After a paste into the new row, the focus moves on to the fresh new row below the pasted rows.

### Added

- **Grid:** a column can give the new row of `add-row` a start value, `newValue` in `set_columns`: the new row shows it, its editor starts from it, and the added record carries it unless the reader changed it; a paste overrides it only for the cells it covers ([#654](https://github.com/casoon/opengrid/issues/654)).
- **Grid:** a pasted block whose first row matches the titles or field names of its columns (the header a spreadsheet copies along) is no longer refused as a whole: that row is left out, and the preview offers to paste it as data after all (part `paste-titles`) ([#651](https://github.com/casoon/opengrid/issues/651)).

### Changed

- **Grid:** the element module is about 3 kB larger (brotli) for the new row's start values and the title row of a pasted block; the xlsx module about 10 kB with `rust_xlsxwriter` 0.105. The budgets in `peakmark.toml` name both.
- **Pages:** the project site uses the current shared theme (0.23.2).
- **Contributors:** the end-to-end tests run on Playwright 1.65; the screenshot references are redrawn for its Chromium ([#655](https://github.com/casoon/opengrid/issues/655)).

### Fixed

- **Grid:** `Enter` in the last editable column of the new row adds the record when a read-only, derived or locked column follows; earlier columns move on to the next editable one ([#648](https://github.com/casoon/opengrid/issues/648)).
- **Grid:** the new row is never part of the selection: a click, `Shift`/`Ctrl` click or `Space` there only moves the active cell, so `opengrid-selection-change` no longer carries a `null` key ([#649](https://github.com/casoon/opengrid/issues/649)).
- **Grid:** a grid with `collation` and an integer key column no longer refuses its first query (`"id" is not text`): the locale goes on text sort keys only, and the grid asks the source for the column types first ([#650](https://github.com/casoon/opengrid/issues/650)).
- **Grid:** a page that refuses several rows pasted into the new row sees every one of them marked, not only the last: the first pasted row was still drawn as the empty new row ([#652](https://github.com/casoon/opengrid/issues/652)).
- **Grid:** in a grid of fixed height the paste preview no longer takes its room from the data rows and covers the last one with the status line; the grid grows by the preview while it is open ([#653](https://github.com/casoon/opengrid/issues/653)).
- **Grid:** a long-press on a touch screen opens the cell menu again where the browser follows the press with a `click`, which closed the menu at once ([#655](https://github.com/casoon/opengrid/issues/655)).

## [0.24.1] - 2026-12-04

Not yet verified by a screen reader: no pass with assistive technology has been recorded for this
release ([#5](https://github.com/casoon/opengrid/issues/5)). The keyboard and `axe-core` checks run on
every change. The suggestions of the search and filter fields were tried with a keyboard in Chromium
only: not with a finger, not in WebKit or Firefox by hand, and not with assistive technology.

**What breaks:** nothing is renamed or removed. New texts are added (`queryOperator…`, `queryDateHint`);
the default of `searchSuggestions` reads `Suggestions` instead of `Columns`, so a page that relies on
the default sees the new label.

### Added

- **Grid:** the search field offers the next step of an expression, not only column names: after a column the operators its type takes, each with its meaning, and after a condition `and` / `or` in the page's words. New texts `queryOperatorEq`, `…Ne`, `…Gt`, `…Gte`, `…Lt`, `…Lte`, `…Contains` and `…StartsWith`; the default of `searchSuggestions` is now `Suggestions` (German `Vorschläge`), as the list holds more than columns ([#632](https://github.com/casoon/opengrid/issues/632)).

- **Grid:** the search field offers the values of a column after its operator: those its list or pills facet has already loaded (up to 50, matched by prefix in any case, written in quotes where the parser needs them), `true` and `false` for a boolean, and for a date the hint `Date as YYYY-MM-DD` (new text `queryDateHint`, German `Datum als JJJJ-MM-TT`) beside the field instead of an option. Nothing is requested per keystroke, so a remote source offers values once its facets are loaded and none before ([#632](https://github.com/casoon/opengrid/issues/632)).

- **Pivot:** the filter field offers the same next steps as the grid's search field — the fields, the operators their type takes, then `and` after a condition — in the same combobox with the same keys; the list stays closed until the schema is known ([#632](https://github.com/casoon/opengrid/issues/632)).

### Changed

- **Grid:** the element module is about 5 kB smaller (brotli, 415.5 to 410.3 kB) because the comments of the grid's stylesheet are no longer embedded in it; the look does not change ([#646](https://github.com/casoon/opengrid/issues/646)).
- **Pages:** the project site uses the current shared theme (0.23.1).

### Fixed

- **Types:** `FilterOperator` includes `icontains` and `istarts_with`, so `texts.operators` can label the operators a new text filter starts with, and a filter or view condition can carry them as `op`, and the MCP server's `set_view` accepts them ([#640](https://github.com/casoon/opengrid/issues/640)).

## [0.24.0] - 2026-12-04

Not yet verified by a screen reader: no pass with assistive technology has been recorded for this
release ([#5](https://github.com/casoon/opengrid/issues/5)). The keyboard and `axe-core` checks run on
every change. Text filters that ignore case, choices that depend on the row and the status line after a
saved cell were tried in Chromium only: not with a finger, not in WebKit or Firefox by hand, and not with
assistive technology.

**What breaks:** text filters ignore case by default (`icontains`/`istarts_with` for a new filter, and
`~`/`^` in the search expression), and the labels of the four text operators change;
`filter-case-sensitive` or a column's `caseSensitive` brings the exact behaviour back. A paste into a
column with choices now refuses a value outside them, where it applied it. New: `set_choices` takes a
function of the row per column, the attribute `filter-case-sensitive` (adapters `filterCaseSensitive`)
and the column option `caseSensitive`.

### Breaking

- **Grid:** text filters ignore case by default: a new filter starts with `icontains`/`istarts_with`, and `~` and `^` in the search expression do too (`customer ~ al` finds `Alpha`; they were exact). The labels of the four text operators change: "contains" is the form that ignores case, "contains (match case)" the exact one. Filters already written keep their operator. `filter-case-sensitive` or a column's `caseSensitive` brings the exact behaviour back. See [Case in filters](https://casoon.github.io/opengrid/docs/api/#case-in-filters)

### Added

- **Grid:** `set_choices` takes a function `(row, key) => choices` per column for choices that depend on the row; the editor, a paste and *Set for selected rows* use the row's own list. See [Choices that depend on the row](https://casoon.github.io/opengrid/docs/api/#choices-that-depend-on-the-row) ([#636](https://github.com/casoon/opengrid/issues/636)).
- **Grid:** the attribute `filter-case-sensitive` (adapters `filterCaseSensitive`) and the column option `caseSensitive` in `set_columns`, which leads over it in either direction, for `utf8` columns; a lookup column and a table refuse it

### Changed

- **Grid:** a paste into a column the page gave choices marks a value outside them invalid, as typing it is refused; it was applied ([#636](https://github.com/casoon/opengrid/issues/636)).
- **Pages:** the project site uses the current shared theme (0.22.1).
- **Pages:** the *Demos* header entry links the demo site directly instead of a `/demo/` page that redirected there.

### Fixed

- **Grid:** `set_cell_state` takes the message of a cell's `error` or `invalid` out of the status line when that cell goes to `saving`, `saved` or any other state; a message another cell or the grid itself said since stays ([#635](https://github.com/casoon/opengrid/issues/635)).

## [0.23.0] - 2026-12-01

Not yet verified by a screen reader: no pass with assistive technology has been recorded for this
release ([#5](https://github.com/casoon/opengrid/issues/5)). The keyboard and `axe-core` checks run on
every change. The filter row that filters while typing, *Clear sort* and the click on a row were tried
with a mouse and a keyboard in Chromium only: not with a finger, not on a Mac, not in WebKit or Firefox
by hand, and not with assistive technology.

**What breaks:** nothing is renamed or removed; two behaviours differ. With `selection`, a click on a
cell now selects its row (it used to select nothing), replacing what was selected; a page that read the
selection as only what the checkboxes chose sees it change on a click. And a filter-row field now
filters while the reader types, after a pause and from three characters for text, where it used to wait
for `Enter`; on a remote source that is more queries, which `filter-delay` and `filter-min-chars` tune.
New: the attributes `filter-delay` and `filter-min-chars` (adapters `filterDelay`, `filterMinChars`) and
the text key `sortClear`.

### Added

- **Grid:** with `selection`, a click on a cell selects its row alone, `Ctrl`/`Cmd`+click toggles it (on a Mac `Cmd` alone, as `Ctrl`+click is the context menu) and `Shift`+click selects the rows from the last one toggled while it marks the block of cells as before. A finger scrolls and a drag marks cells; neither selects ([#566](https://github.com/casoon/opengrid/issues/566)).
- **Grid:** *Clear sort* in the column menu, offered while the grid is sorted by anything but its default order; it brings that order back. Text key `sortClear` ([#572](https://github.com/casoon/opengrid/issues/572)).
- **Grid:** the filter row filters while the reader types: after the typing has rested `filter-delay` ms (default 250) and, for a text field, from `filter-min-chars` characters on (default 3); a field emptied below that lets go of its filter. `Enter` still applies at once. A page setting, also as `filterDelay` / `filterMinChars` in the adapters ([#571](https://github.com/casoon/opengrid/issues/571)).

### Changed

- **Pages:** the *Demos* link in the header and footer goes to the demo site, og-vanilla.casoon.dev; the few elements that ran on the Pages site are *A first look* at `/first-look/` and point to the demo site first ([#583](https://github.com/casoon/opengrid/issues/583)).

## [0.22.0] - 2026-11-28

Not yet verified by a screen reader: no pass with assistive technology has been recorded for this
release ([#5](https://github.com/casoon/opengrid/issues/5)). The keyboard and `axe-core` checks run on
every change. The new header drags (width, order), the double-click autosize and the `Ctrl`/`Cmd`+click
on a row were tried with a mouse in Chromium only: not with a finger, not on a Mac, not in WebKit or
Firefox by hand, and not with assistive technology.

**What breaks:** nothing. The names, attributes, events, parts and custom properties are those of
0.21.1; one text key is new (`autosizeColumn`). What is different is behaviour: a grid header now
sorts on a click, and a double-click on its edge fits the column.

### Added

- **Grid:** a column moves by dragging its header onto another (mouse or pen), with a mark where it lands; it stops at the end of its pinned or unpinned run, as the keys do, which stay ([#565](https://github.com/casoon/opengrid/issues/565)).
- **Grid:** a double-click on a header's edge, or *Autosize column* in the column menu, fits the column to its header and the values loaded ([#564](https://github.com/casoon/opengrid/issues/564)). Text key `autosizeColumn`.
- **Grid:** a column's width changes by dragging the edge of its header (mouse, pen or finger), with the same limits as the keys; the keys stay ([#563](https://github.com/casoon/opengrid/issues/563)).

### Fixed

- **Grid:** with `selection`, `Ctrl`/`Cmd`+click on a cell toggles its row (on a Mac `Cmd` alone, as `Ctrl`+click is the context menu); a plain click and `Shift`+click are unchanged ([#566](https://github.com/casoon/opengrid/issues/566)).
- **Grid:** a header that sorts shows the pointer cursor, the `⋯` menu button has a title ("Column menu"), and a header label that is cut off gets its full text as a title on hover ([#570](https://github.com/casoon/opengrid/issues/570)).
- **Grid:** with `column-menu`, a right click on a header opens the column menu; until now only `Alt`+`↓` and the `⋯` button did ([#569](https://github.com/casoon/opengrid/issues/569)).
- **Grid:** `Ctrl`/`Cmd`+`C` on a single focused cell copies it, with the same text the cell menu's `Copy` puts on the clipboard; until now only a marked block was copied by the key ([#568](https://github.com/casoon/opengrid/issues/568)).
- **Grid:** `Shift`+click on a row's checkbox selects the rows from the last one toggled, as `Shift`+`Space` does ([#567](https://github.com/casoon/opengrid/issues/567)).
- **Grid:** a click, a tap or a pen on a column header sorts by it, as `Enter` does; `Shift`+click adds a key. Until now only the keys, the column menu and the page could sort ([#561](https://github.com/casoon/opengrid/issues/561)).

## [0.21.1] - 2026-11-28

Not yet verified by a screen reader: no pass with assistive technology has been recorded for this
release ([#5](https://github.com/casoon/opengrid/issues/5)). The keyboard and `axe-core` checks run on
every change.

**What breaks:** nothing. The modules, the adapters and the Rust crates are unchanged since 0.21.0;
this release carries the shorter start page and documentation introduction, and the `README` that
npm and crates.io show.

### Changed

- **Pages:** the start page is short again: what opengrid is for, three promises (simple to use, work taken off you, free), the six live demo sites including Solid, a quick start and the price. The technical sections stay in the documentation, and the guides are ordered easiest first ([#558](https://github.com/casoon/opengrid/issues/558)).

## [0.21.0] - 2026-11-27

Not yet verified by a screen reader: no pass with assistive technology has been recorded for this
release ([#5](https://github.com/casoon/opengrid/issues/5)). The keyboard and `axe-core` checks run on
every change. The new toolbar items, presets and the number editor's decimal keypad were not tried by
hand on a touch device, and no MCP host was tried against this version's view.

**What breaks:** the `row-key` column is read-only now, so a page that maintains its keys in the grid
sets `readonly: false` on that column in `set_columns`; see the first entry below. Nothing else in
the npm package changes an existing call. The Rust crates change no public API.

### Breaking

- **Grid:** the `row-key` column is read-only — no editor, no paste, no bulk value, no input in the
  record form, in the new row neither. A page that maintains keys opens
  the key column with `readonly: false` in `set_columns`. A read-only column is no longer required
  in the new row ([#523](https://github.com/casoon/opengrid/issues/523);
  [What can be edited](https://casoon.github.io/opengrid/docs/api/#what-can-be-edited)).

### Added

- **Grid:** `row-muted="<field>"` draws the rows whose boolean field is `true` in the muted ink — for
  inactive, archived or context rows. The row also carries the part `row-muted` and `data-muted`, is
  described with the page's word (`rowMuted` in `set_texts`), and stays selectable and editable; its
  selection, hover and focus still show. The field may be left out of `columns`. Exports and print are
  unchanged ([#534](https://github.com/casoon/opengrid/issues/534);
  [Muted rows](https://casoon.github.io/opengrid/docs/api/#muted-rows)).
- **Grid:** a column that cannot be edited shows a lock in its header and its values in the muted
  ink; a column the page gives `editable: true` is tinted (`--og-editable`), with a pencil in its
  header on a touch screen. The footer says how the focused cell opens (`editHint`) and that
  editing is locked (`editLockedHint`), outside the live region
  ([#523](https://github.com/casoon/opengrid/issues/523)).
- **Grid:** `row-key` may name a field left out of `columns`, so a page hides the ID by not listing
  it: the key is fetched with every query that names records but shown nowhere, and events,
  saving, the selection, undo and the detail panel name records by it as before
  ([#529](https://github.com/casoon/opengrid/issues/529)). Details:
  [Saving edits](https://casoon.github.io/opengrid/docs/api/#saving-edits).
- **Grid:** the pointer reaches what the keys reach: a double-click, a double-tap or a tap on the
  focused cell opens the editor, with the phone's keyboard; a long-press, a right click,
  `Shift`+`F10` or the context-menu key opens a cell menu (edit, copy, select the row, open the
  record, the column menu); a long-press and a drag mark a range, a swipe scrolls. Under a finger
  rows and buttons are 44 px tall ([#524](https://github.com/casoon/opengrid/issues/524)). Details:
  [Pointer and touch](https://casoon.github.io/opengrid/docs/api/#pointer-and-touch).
- **Grid:** the page's own items in the cell menu, `set_cell_actions` (`cellActions` in `connect`),
  fire `opengrid-cell-action` (`onCellAction`) with the cell's column and record key
  ([#524](https://github.com/casoon/opengrid/issues/524)). Details:
  [The cell menu](https://casoon.github.io/opengrid/docs/api/#the-cell-menu).
- **Grid:** the page's own items in the toolbar: `set_toolbar` (`toolbarItems` in `connect`) draws
  buttons, menu buttons with the column menu's keys, and disabled items that say why, after the
  grid's own controls, and `opengrid-toolbar-action` (`onToolbarAction`) fires with the item's
  `id` and the selection — by key where the grid selects by key. A call is checked like
  `set_columns` and applies none of it on a problem. The `toolbar-end` slot takes the page's own
  controls, outside `role="grid"`, so a date field keeps its keys. Both show with `toolbar`; new
  parts `toolbar-item` and `toolbar-menu` and the text `toolbarRefused`
  ([#531](https://github.com/casoon/opengrid/issues/531)). Details:
  [The page's own items](https://casoon.github.io/opengrid/docs/api/#the-pages-own-items).
- **Grid:** where the focus is shows: its row and its column's header take a light tint, the
  footer says `Row 1,234 of 5,000 · customer` (`positionCell`) or a range's size with its count,
  sum and average — summed by the source when the range reaches past the loaded rows — a fling
  shows the rows in sight beside the scroll bar, and an edge with columns past it shows a shadow
  ([#525](https://github.com/casoon/opengrid/issues/525)). Details:
  [Where am I](https://casoon.github.io/opengrid/docs/api/#where-am-i).
- **Grid:** under 560 px of its own width the grid pins the `row-key` column at the start, so a row
  keeps its name while the others scroll. `pinNarrow` in `set_columns` sets a column's pin for
  narrow grids (`none` keeps the key column loose), the column menu offers *Only on narrow
  screens*, and the view holds the reader's choice as `columns.pinnedNarrow`
  ([#525](https://github.com/casoon/opengrid/issues/525)). Details:
  [Pinned columns](https://casoon.github.io/opengrid/docs/api/#pinned-columns).
- **Grid:** a swipe sideways past the grid's left edge no longer triggers the browser's back gesture
  (`overscroll-behavior-x: contain`); the page still scrolls on at the grid's end. New docs section
  for pages on a phone ([#526](https://github.com/casoon/opengrid/issues/526)). Details:
  [On a phone](https://casoon.github.io/opengrid/docs/api/#on-a-phone).
- **Grid:** who may edit is decided in three layers, each narrowing the one before: `edit-locked`
  for the whole grid, with the new `edit-toggle` (an *Edit* switch in the toolbar, adapters:
  `editToggle`); the columns the page marked `editable: true` — once one is marked, only those edit —
  and the reader's *Lock column* / *Unlock column* in the column menu, kept in the view as `locked`
  ([#527](https://github.com/casoon/opengrid/issues/527)). Details:
  [Locking edits](https://casoon.github.io/opengrid/docs/api/#locking-edits).
- **Grid:** a derived field — the year or month of a date — is read-only, with no opt-in: no editor,
  no paste, no bulk value, no record-form input, and `editable: true` on it is reported. The grid
  learns which fields are derived from its provider's `describe(source)`, once per `datasource`
  ([#528](https://github.com/casoon/opengrid/issues/528)). Details:
  [What can be edited](https://casoon.github.io/opengrid/docs/api/#what-can-be-edited).
- **Grid:** presets, `set_presets(host, [{ id, label, filter? }], { counts? })` (`presets` and
  `presetOptions` in `connect` and the components): the page's named views as a segmented control
  in the toolbar — a `radiogroup`, one tab stop, the arrows choose — the first the default, one
  without a filter an *All*. The chosen preset is and-ed into every query the grid sends, is the
  view's `preset`, is not a chip ("Remove all" leaves it), and is named by the empty state and the
  print caption. `counts: true` puts each preset's rows in its label, one query per preset
  ([#532](https://github.com/casoon/opengrid/issues/532)). Details:
  [Presets](https://casoon.github.io/opengrid/docs/api/#presets).
- **Loader:** the local and the worker provider have `describe(name)`, answering `{ name, schema }`
  with the schema a source was loaded with, derivations included; the hybrid provider passes its
  remote half's through. A provider of your own without `describe` keeps every field as the result
  says ([#528](https://github.com/casoon/opengrid/issues/528)).
- **Loader:** `suggestColumns(schema, { rowKey, distinct })` turns a schema into `{ columns, formats }`,
  the two objects `set_columns` and `set_formats` take: the key read-only, mono, muted and narrow;
  numbers aligned at the end and summed; dates formatted; a list facet where the caller says a field
  has few values ([#527](https://github.com/casoon/opengrid/issues/527)). Details:
  [Presentation from the schema](https://casoon.github.io/opengrid/docs/guides/data-you-have/#presentation-from-the-schema).
- **Grid:** `enter-moves="down"` types a column of values without the arrow key: an `Enter` that
  commits an editor moves the focus to the same column of the next data row — past group headers and
  the total — and opens nothing; a second `Enter` opens it. `Shift`+`Enter` moves up. At the last row
  the focus stays, and a validator that blocks the commit means no move. A page setting, not part of
  the view; adapters: `enterMoves`
  ([#536](https://github.com/casoon/opengrid/issues/536)). Details:
  [Typing a column of values](https://casoon.github.io/opengrid/docs/api/#typing-a-column-of-values).
- **Grid:** `scale` in `set_columns` makes an `int64` column a scaled integer — money as cents:
  `{ scale: 2 }` stores `612` and shows, edits, filters, pastes and sums `6,12`, in the page's
  notation, with `set_formats` applied to the scaled number. More decimals than the scale are
  refused with the reason, never rounded. The query, the events, the view's filters and the exports
  keep the stored integer; a validator gets it too. Any other type and a lookup column report it
  like every mistake in the call ([#537](https://github.com/casoon/opengrid/issues/537)). Details:
  [Scaled integer columns](https://casoon.github.io/opengrid/docs/api/#scaled-integer-columns).
- **Grid:** `<opengrid-table>` takes `scale` too and shows the scaled number in its cells, in the
  page's notation and through the column's format; its query and an export keep the stored integer
  ([#537](https://github.com/casoon/opengrid/issues/537)).
- **Solid:** `@casoon/opengrid/solid` — `OpengridGrid`, `OpengridTable` and `OpengridPivot` for
  Solid 2, built on `connect` like the other adapters: the view is `view` with `onViewChange`, or
  `defaultView`, and the components render on the server and hydrate. `solid-js` and `@solidjs/web`,
  from 2.0.0, are optional peers ([#510](https://github.com/casoon/opengrid/issues/510)). Details:
  [Solid](https://casoon.github.io/opengrid/docs/guides/frameworks/#solid).

### Changed

- **Pages:** the project site uses the current shared theme (0.19.0).
- **Contributors:** the bench tool reports the jumps over 33 ms apart from the wheel steps, and the
  long animation frames of both: time in forced style and layout and in rendering
  ([#518](https://github.com/casoon/opengrid/issues/518)).
- **Grid:** the editor of a number column is a text field with `inputmode="decimal"` (`"numeric"`
  for integers) instead of `type="number"`. It reads the page's notation — `1,10` and `1.234,50`
  on a German page, the wire notation too — with the reader paste uses, and opens with the value
  written that way. What cannot be read is refused under the editor with the reason, in the cell,
  the record form and the bulk panel, and is no longer committed as NULL; more decimals than the
  scale are refused, never rounded. New texts: `numberInvalid`, `integerInvalid`,
  `numberDecimals`, `numberTooLarge` ([#535](https://github.com/casoon/opengrid/issues/535);
  [Numbers](https://casoon.github.io/opengrid/docs/api/#numbers)).

### Fixed

- **Grid:** cell templates draw in a grouped grid: the data rows get their node as in a flat grid,
  the group headers and the total stay untemplated, and `Enter` goes into a control there too. The code dropped every column's template while
  grouped, though the docs said only a grouped column is not templated
  ([#533](https://github.com/casoon/opengrid/issues/533),
  [Cell templates](https://casoon.github.io/opengrid/docs/api/#cell-templates)).
- **Grid:** a column menu with room neither below nor above its header scrolls inside the window instead of running past its edge.
- **Grid:** a jump over a result taller than the browser lets an element be (dragging the scroll
  bar over a million rows) placed the old window's rows under the new shift before the new
  window's, two passes over the window in one frame; it now places them once
  ([#518](https://github.com/casoon/opengrid/issues/518)).
- **Grid:** a `page-size` set or changed after the grid was built kept the old number of row
  slots: the page showed empty rows a screen reader counted, or was cut short; the grid now
  draws exactly the page ([#539](https://github.com/casoon/opengrid/issues/539)).


## [0.20.2] - 2026-11-23

Not yet verified by a screen reader: no pass with assistive technology has been recorded for this
release ([#5](https://github.com/casoon/opengrid/issues/5)). The keyboard and `axe-core` checks run on
every change.

**What breaks:** nothing; the package's code is unchanged.

### Changed

- **Pages:** the project site uses the current shared theme (0.17.0).
- **Contributors:** the Linux bench job takes a CPU quota (`-f cpu=25`) that runs the whole tool in
  a cgroup, so a slower machine slows opengrid's Worker too, which Chrome's throttle does not; the
  result records the quota and compares only with a run under the same one
  ([#421](https://github.com/casoon/opengrid/issues/421)).
- **Contributors:** the Linux bench job takes the grids to run (`-f grids=…`), so the MIT grids
  are measured on Linux as well ([#421](https://github.com/casoon/opengrid/issues/421)).
- **Contributors:** a pull request labelled `bench` measures its base and itself on the same
  Linux runner and fails where it is slower
  ([#421](https://github.com/casoon/opengrid/issues/421)).

### Fixed

- **Docs:** the performance guide called its throttled figures a mid-range laptop, but Chromium's
  CPU throttle does not reach a Worker, so the engine ran at full speed in them; the guide, the
  bench tool and its output now say so ([#421](https://github.com/casoon/opengrid/issues/421)).


## [0.20.1] - 2026-11-23

Not yet verified by a screen reader: no pass with assistive technology has been recorded for this
release ([#5](https://github.com/casoon/opengrid/issues/5)). The keyboard and `axe-core` checks run on
every change.

**What breaks:** nothing; two functions are added to `loader.js`.

### Added

- **Loader:** `fromRows(host, rows)` puts rows the page holds into a grid in one call, without a
  schema; `inferSchema(rows)` reads the types from the rows and hands back the schema JSON
  `loadRows` takes. Details:
  [Data you already have](https://casoon.github.io/opengrid/docs/guides/data-you-have/)
  ([#460](https://github.com/casoon/opengrid/issues/460)).

### Changed

- **Pages:** the project site uses the current shared theme (0.16.4).
- **Contributors:** two WebKit specs wait for the focus scroll to land before they scroll on, and no
  longer fail now and then ([#420](https://github.com/casoon/opengrid/issues/420)).

### Security

- **Server:** the lockfile takes `url` 2.5.9 (from 2.5.8, through `mysql_async`), which fixes a
  stack overflow in `Url::origin()` on nested `blob:` URLs
  ([RUSTSEC-2026-0592](https://rustsec.org/advisories/RUSTSEC-2026-0592)). opengrid does not call
  `origin()`; `cargo install opengrid-serve --locked` gets the fixed version.

## [0.20.0] - 2026-11-19

Not yet verified by a screen reader: no pass with assistive technology has been recorded for this
release ([#5](https://github.com/casoon/opengrid/issues/5)). The keyboard and `axe-core` checks run on
every change.

**What breaks:** nothing in the npm package; the WebAssembly modules are unchanged since 0.19.0. In
the Rust crates: `opengrid_serve::Database` has a third variant, `MySql`, so a `match` on it needs
the new arm; `opengrid-connector-mysql` is published for the first time.

### Added

- **Server:** MySQL 8.0 and later as a third SQL database: the connector `opengrid-connector-mysql`
  (driver `mysql_async`) and the `MySql` dialect in `opengrid-sql`; `opengrid-server propose` and
  `--config` take a `mysql://` connection string. What MySQL cannot answer as the engine would
  (case-insensitive matching, a locale without a MySQL collation, trees) is answered by the
  engine over MySQL's rows. Details:
  [Connectors](https://casoon.github.io/opengrid/docs/guides/connectors/#reference-connectors)
  ([#501](https://github.com/casoon/opengrid/issues/501)).

### Changed

- **Contributors:** CI runs the conformance suite against MySQL 8.4 as well.
- **Contributors:** a failed Firefox/WebKit run keeps the Playwright traces as the artifact
  `e2e-browsers-traces` ([#420](https://github.com/casoon/opengrid/issues/420)).

## [0.19.0] - 2026-11-18

Not yet verified by a screen reader: no pass with assistive technology has been recorded for this
release ([#5](https://github.com/casoon/opengrid/issues/5)). The keyboard and `axe-core` checks run on
every change.

**What breaks:** nothing in the npm package's API. New in the Rust crates: `opengrid-sql` and
`opengrid-serve` (the `opengrid-server` command) are published for the first time; `PostgresCompiler`
is now an alias of the shared compiler.

### Added

- **Editing:** the attribute `edit-locked` locks editing for the whole grid, switchable at run time
  (`editLocked` in the React, Vue and Svelte adapters): no editor, paste, bulk set, record form, new
  row or undo while it is set. Details: [Locking edits](https://casoon.github.io/opengrid/docs/api/#locking-edits)
  ([#494](https://github.com/casoon/opengrid/issues/494)).
- **Pages:** the start page links the live demo of each framework — JavaScript, React, Vue, Svelte and
  Angular — with its logo, straight to that demo's overview.
- **Pages:** the demo page points to the framework demos too, as a small row of links above its own
  examples.
- **Rust:** `opengrid-sql`, one SQL compiler over a validated query with a `Dialect` per database
  (PostgreSQL and SQLite today); a further SQL database is a dialect and a driver.
- **Server:** `opengrid-server propose` reads the schema behind a connection string (PostgreSQL or
  SQLite) and writes a configuration proposal; `opengrid-server --config <file>` serves what the
  edited file names. Tokens and the connection string come from the environment, columns the file
  does not name are not served, and a type without a mapping is named and left out. Guide:
  [From a connection string to a grid](https://casoon.github.io/opengrid/docs/guides/from-a-connection-string/).
- **Rust:** `read_tables` in `opengrid-connector-sqlite` and `opengrid-datasource-postgres` read the
  tables and columns of a database; the command is the new crate `opengrid-serve`.

### Changed

- **Rust:** `opengrid-datasource-postgres` and `opengrid-connector-sqlite` build their SQL with
  `opengrid-sql` instead of a compiler each. Answers, capabilities and errors are unchanged;
  `PostgresCompiler` is now an alias of the shared compiler in its PostgreSQL dialect.

### Fixed

- **Saving:** a `row-key` column that is hidden — by the page's `set_view` or by the reader in
  "Columns" — is still queried. `opengrid-cell-change` and `opengrid-row-action` carried
  `key: null` and `set_cell_state` / `set_values` found no record as soon as the key was not
  shown. The key is selected after the shown columns and never drawn, counted, exported or
  pasted into ([#495](https://github.com/casoon/opengrid/issues/495)).

## [0.18.1] - 2026-11-18

Not yet verified by a screen reader: no pass with assistive technology has been recorded for this
release ([#5](https://github.com/casoon/opengrid/issues/5)). The keyboard and `axe-core` checks run on
every change.

### Fixed

- **Grouping:** the focus ring of a group row goes round the row, not round the narrow first cell the
  label runs out of. A label clipped to a pinned column keeps the ring on its cell.

## [0.18.0] - 2026-11-17

Not yet verified by a screen reader: no pass with assistive technology has been recorded for this
release ([#5](https://github.com/casoon/opengrid/issues/5)). The keyboard and `axe-core` checks run on
every change.

**What breaks:** the Rust API of `opengrid-columns` (`SortKeys`, `Values::Decimal`, `Values::Utf8`
and `Values::Int64` changed their shape, see *Changed*). The npm package's API is unchanged.

### Fixed

- **Grouping:** a group row's label stays on one line when its cell has the focus. It was
  unfolded like any focused cell and wrapped over three lines inside the narrow first column.
- **Package:** a page that serves the package's files itself and leaves out `collation.js` no
  longer breaks. Since 0.17.0 `loader.js` and `worker.js` imported it statically, so the loader
  failed to load or the worker died without a word and the grid never showed a row. Both import
  it on the first query that names a locale now; without the file only that sort is refused,
  with an error that names it. `installation.mdx` lists what a page that copies the files must
  copy ([#415](https://github.com/casoon/opengrid/issues/415)).
- **Pages:** the demo on the project page did not start since 0.17.0 (`loader.js` imports
  `collation.js`, which the site did not copy).
- **Docs:** the API reference linked the protocol page as `protocol.md`, which is a 404 on the site.

### Added

- **Docs:** the performance guide compares opengrid with AG Grid Community, RevoGrid, SlickGrid, Tabulator and w2ui (all MIT) on 100,000 and 1,000,000 rows, says why it is faster where it is and where it is behind, and says how far to trust the adapters ([#421](https://github.com/casoon/opengrid/issues/421)).
- **Docs, tools:** the performance guide has a section "In the browser, as a visitor sees it" with
  opengrid's own page-level figures (first rows, sort, filter, group, scrolling, bytes fetched, page
  memory; in the tab and in server mode), and `bench/baselines/` keeps them in the tool's format, also with the CPU four and six times slower;
  `just bench-local` measures this checkout against them, `--baseline` marks what got worse
  ([#421](https://github.com/casoon/opengrid/issues/421)).
- **Package, engine:** `provider.unload(name)` on the local and the worker provider, and `unload` on the engine module, free one source; a load after it takes the room the table had, so a page that reloads stays at one table instead of two ([Loading again](https://casoon.github.io/opengrid/docs/guides/performance/#loading-again), [#459](https://github.com/casoon/opengrid/issues/459)).
- **Docs:** the performance guide measures loading again: what the engine and the browser hold after ten loads of a million rows under one name and under ten, and what `terminate()` hands back, with `scripts/measure-reload.mjs` to repeat it ([Loading again](https://casoon.github.io/opengrid/docs/guides/performance/#loading-again), [#459](https://github.com/casoon/opengrid/issues/459)).
- **Docs:** the performance guide measures server mode: a window of 40 rows, a filter, a text search and a grouping from PostgreSQL and SQLite at one and ten million rows, with the server's memory and `cargo run --example server_bench` to repeat it ([In server mode](https://casoon.github.io/opengrid/docs/guides/performance/#in-server-mode), [#452](https://github.com/casoon/opengrid/issues/452)).
- **Pages:** the start page explains where the data lives — in the tab, on the server, or split — side by side, with when to start where, the query the browser sends instead of SQL, a diagram of one window fetched from the server, the sources a server reads and measured figures ([#453](https://github.com/casoon/opengrid/issues/453)).
- **Engine:** the WebAssembly engine reads rows as packs of typed columns: `begin_columns`,
  `push_columns`, `end_columns` and `abort_columns`, as it reads CSV in pieces. An engine module
  without them still loads rows, as JSON text
  ([#445](https://github.com/casoon/opengrid/issues/445)).
- **Package, engine:** a CSV file can be read piece by piece: `provider.loadStream(name, source, schema, { chunkSize? })` on the worker and the local provider takes a `File`/`Blob`, a `ReadableStream` of bytes or an async iterable, and the engine module has `begin_csv`, `push_csv`, `end_csv` and `abort_csv` (Rust: `ingest::CsvLoader`). Only a piece and the columns are in memory, not the whole file as well: a 43 MB file loaded from a `fetch` stream takes about 30 MiB less in the browser than `load` of its bytes (the engine's module 118 MiB instead of 78–90 MiB). The pieces may end anywhere; the table, the errors and their line numbers are those of the whole file (#427). [Data you already have](https://casoon.github.io/opengrid/docs/guides/data-you-have/) has a section on it.
- **Columns:** `ColumnBuilder` has typed pushes, `push_bool`, `push_i64`, `push_f64`,
  `push_decimal`, `push_date` and `push_timestamp`, for a cell that has just been read as that type.
  A column of another type, or a decimal of another scale, is refused with an error
  ([#442](https://github.com/casoon/opengrid/issues/442)).
- **Columns:** `ColumnBuilder::push_str` appends text to a text column without a `Value` in between. The CSV reader uses it, so a text cell is copied into its column once instead of being made a `String`, copied and freed (#429).
- **Docs:** *What the engine costs* — the engine on 100,000 and 1,000,000 rows (load, filter, sort,
  group, pivot, memory), measured on an Apple M4 Pro, what a page pays for the WebAssembly modules,
  what the figures are not, and `scripts/measure-queries.mjs` to repeat them.

### Changed

- **Package:** `loadRows` of an array of objects starts the worker while the rows are made into columns, and makes the next pack while the engine takes the one before: the first rows of a million-row table show after 190 ms instead of 300 ms (100,000 rows: 86 instead of 112 ms). A pack the engine refuses stops the rest, as before.
- **Server:** the count of a query is remembered for 5 seconds, so the next window of it (only
  `offset` changes) does not count again: on ten million rows in PostgreSQL the first window takes
  0.5 ms instead of 146 ms, a filtered one 246 instead of 461 ms. The key is the filter (the token's
  row filter included), grouping and aggregates; `notify_changed` drops it, `count_cache_ttl` sets
  the time, zero switches it off. A count can be stale for that time when a database changes without
  the server being told. `Connector::execute_counted` is new and defaults to `execute`; PostgreSQL
  and SQLite skip their count statement with it
  ([#457](https://github.com/casoon/opengrid/issues/457)).
- **Engine, columns:** a sort by a locale makes one sort key per distinct text of a column with few
  of them, and the rows share the keys, instead of one per row: a million rows by `customer` take 17 ms
  for the first 100 rows with `de` instead of 501 ms, by `country` 16 ms instead of 208. The order is
  the same. **What breaks:** `opengrid_columns::sort::SortKeys` has a second form (`by_codes`); `len`
  and `get` read the same
  ([#467](https://github.com/casoon/opengrid/issues/467)).
- **Engine:** grouping by text columns with few distinct texts finds a row's group by the codes of
  its texts instead of building and hashing a key from each text: a million rows grouped by country
  take 55 ms instead of 101, by customer (500 groups) 41 instead of 107, and the pivot of country
  and customer 190 instead of 316. Groups come in the same order as before and nothing else
  changes; columns of other types, flat texts and more than 262,144 combinations of codes group
  as before
  ([#465](https://github.com/casoon/opengrid/issues/465)).
- **Engine, columns:** an exact decimal of up to 18 digits of precision — an amount, a rate, a
  price: `decimal(12, 2)` — keeps its coefficient in eight bytes instead of sixteen; the type
  decides, wider decimals stay as they were. The ten columns of the benchmark table take 43 bytes a
  row instead of 51, and the module's memory after loading a million of them 121 MiB instead of
  128. No answer changes (an exact sum stays exact), and no query gets slower. A coefficient that
  does not fit the storage is refused when it is pushed, not cut. **What breaks:**
  `opengrid_columns::Values::Decimal` holds a `Decimals` and not a `Vec<i128>`; read it with
  `Decimals::get` or `iter`
  ([#450](https://github.com/casoon/opengrid/issues/450)).
- **Engine, columns:** a text column with few distinct texts — a country, a status, a customer of a few
  hundred — keeps each text once and a code of one or two bytes a row; a column of distinct texts
  is stored as before. The ten columns of the benchmark table take 51 bytes a row instead of 73,
  and the module's memory after loading a million of them 128 MiB instead of 173, and 68 instead
  of 112 when the file is read in pieces. A search or a filter on such a column tests each distinct
  text once: a text search over a million rows takes 21 ms instead of 47. Loading takes about a
  tenth longer. No answer changes. **What breaks:** `opengrid_columns::Values::Utf8` holds a
  `Strs`, a dictionary or a flat column, and not `offsets` and `text`; read it with `Column::str`
  or `Strs::get`
  ([#451](https://github.com/casoon/opengrid/issues/451)).
- **Engine, columns:** an `int64` column stores its values in as few bytes as they need — one for a
  count, four for an id, eight at most — instead of eight each, and so do the columns derived
  from a date. The ten columns of the benchmark table take 73 bytes a row instead of 103, the
  module's memory after loading a million of them 173 MiB instead of 199, and 112 instead of 140
  when the file is read in pieces. No answer changes, and no query gets slower. **What breaks:**
  `opengrid_columns::Values::Int64` holds an `Ints` and not a `Vec<i64>`; read it with
  `Ints::get`, `iter` or `to_vec`
  ([#447](https://github.com/casoon/opengrid/issues/447)).
- **Package, engine:** `loadRows` of an array of objects hands them over as typed columns, in packs of
  65,536 rows, instead of as one JSON text. A million rows reach the first rows in 0.27 s instead
  of 1.2 s, and the page holds 386 MiB instead of 847; 100,000 rows in 0.1 s instead of 0.17 s and
  128 MiB instead of 158. The table and every refusal are the same, and anything that is not
  plain still goes as JSON text. See [Data you already have](https://casoon.github.io/opengrid/docs/guides/data-you-have/)
  ([#445](https://github.com/casoon/opengrid/issues/445)).
- **Engine:** a CSV file loads in less than half the time: a million rows of ten columns in
  0.44 s instead of 1.0 s, 100,000 in 59 ms instead of 118, and a file read piece by piece
  (`loadStream`) in 0.5 s instead of 1.1 s. The tables and the errors are the same
  ([#440](https://github.com/casoon/opengrid/issues/440),
  [#442](https://github.com/casoon/opengrid/issues/442)).
- **Docs:** *What the engine costs* says what using the grid adds to the page's memory: about
  55 MiB once, the browser's painting, and none of it in the engine
  ([#428](https://github.com/casoon/opengrid/issues/428)).
- **Pages:** the start page and *What the engine costs* carry the loading times since the CSV reader's faster passes (a million rows in 0.44 s, 100,000 in 59 ms) and the module sizes as they are now (the engine about 172 KiB, the collation about 325 KiB).
- **Pages:** the figures of *What the engine costs* and of the start page are measured again after the optimisations (#426–#429, #428): a million rows load in 1.1 s instead of 1.3 s, a sort of the first 100 takes 26 ms instead of 52, the module holds 199 MiB instead of 213, and the whole page, with a fetched CSV and no rows of its own, about 175 MiB (145 read in pieces) instead of the 658 MiB the earlier test page showed, which included a million JavaScript objects it kept itself.
- **Engine:** a sort that asks for a page of a big table (the first 100 of a million rows) keeps the best rows as it reads them instead of building and sorting a pair for every row: sorting a million rows by one key takes 25 ms instead of 51 ms, and the module no longer grows by 51 MiB for it (the memory after the usual queries on a streamed load: 191 MiB before, 149 MiB after). The order is the same, ties by position (#428).
- **Engine:** loading a CSV file or a JSON array sizes the columns by the number of lines or objects in the text, so each is allocated once instead of grown by doubling. The module's memory, which never shrinks, holds 199 MiB instead of 215 MiB after a million CSV rows (the columns themselves take 98 MiB, the copy of the file 71 MiB) (#427).
- **Engine:** loading a CSV file is about 18 % faster (1,000,000 rows of the benchmark's ten columns: 1.41 s to 1.16 s in WebAssembly; native 0.86 s to 0.68 s before the text change). A timestamp in the usual spelling and a decimal of up to 18 digits are read by position and in 64 bits, a row no longer allocates two vectors, and text cells go straight into their column. Anything else is read as before; results and error messages are unchanged (#429).
- **Engine:** loading a JSON array of objects reads the text in one pass into the column builders instead of building a tree and a vector per row first: 1.7 times faster at 100,000 rows and 3 times at 1,000,000 (191 ms to 110 ms, 3.3 s to 1.1 s, WebAssembly in Node). Anything the fast path does not read the same way — escapes in keys, unknown or repeated keys, nested values, malformed text — goes to the general reader, so results and error messages are unchanged (#426).
- **Pages:** the start page no longer says *Light on memory*. It says *Compact, not free*: the columns
  take 98 MiB for a million rows, and the whole page holds about 660 MiB with the engine beside the
  page's data (loaded from CSV; 1.1 GiB when the page hands over JavaScript objects). *What the engine
  costs* has the table, measured with `bench/`.
- **Pages:** the start page has two more cards, *Text in your language* (the collation of a
  locale) and *Next to an AI assistant* (MCP), and *What sets it apart* says what the collation
  is and promises.
- **Pages:** the project site uses the current shared theme (0.12.14): a wider header, a smaller
  CASOON badge, and a block right after the hero no longer sits flush against it.
- **Pages:** the start page leads with *Why WebAssembly* — what the engine buys and what it costs,
  with figures measured on an Apple M4 Pro — and then four points on what sets opengrid apart,
  in blocks of four so no card stands alone. Its other figures (conformance cases, axe specs,
  module sizes) are counted and measured when the site is built.

## [0.17.0] - 2026-11-13

Not yet verified by a screen reader: no pass with assistive technology has been recorded for this
release ([#5](https://github.com/casoon/opengrid/issues/5)). The keyboard and `axe-core` checks run on
every change.

### Added

- **Query:** a sort key may order text by a locale: `"collation": "de"` (rule S4a). The engine,
  SQLite and PostgreSQL give the same order for Latin, Greek and Cyrillic text. See
  [Query semantics](https://casoon.github.io/opengrid/docs/guides/query-semantics/)
  ([#391](https://github.com/casoon/opengrid/issues/391)).
- **Query:** the capability `collation`; the planner leaves a sort by a locale to the client where
  a source does not declare it.
- **Grid:** `collation="de"` sorts the grid's text columns by a locale (`collation` in the
  framework components). See [Sorting text by a locale](https://casoon.github.io/opengrid/docs/api/#sorting-text-by-a-locale).
- **Package:** the collation module, `collation/`, about 330 KiB brotli. The providers load it
  when a query first sorts by a locale in the browser, and not otherwise; `Engine.set_collator`
  and `Planner.set_collator` take it.
- **Crates:** `opengrid-engine` has the feature `icu` (ICU4X's collator, `collation::Icu`);
  `opengrid-connector` and `opengrid-connector-sqlite` turn it on.

### Changed

- **Crates:** `opengrid_query::Collation` has the variant `Locale` and is no longer `Copy`.
  **What breaks:** a copied collation is cloned now and a `match` on it needs the new arm;
  `QueryError::CollationNotText`, `ExecuteError::Collation`, `DataSourceCapabilities::collation`
  and `SortKey::collated` are new and matter to code that writes these types out in full.
- **Build:** the engine module is 4.2 KiB larger and the element module 1.4 KiB; their budgets
  are raised to match.
- **Pages:** the live demo's first grid sets its header, filter row and facets apart from the
  page behind it, its checkboxes and fields have a darker outline and follow the site's dark
  theme; the card under the hero on the start page has space above it.

## [0.16.0] - 2026-11-12

Not yet verified by a screen reader: no pass with assistive technology has been recorded for this
release ([#5](https://github.com/casoon/opengrid/issues/5)). The keyboard and `axe-core` checks run on
every change.

### Added

- **Grid:** detail panels under a row. `set_detail_renderer(grid, (record, key) => Node)` (`detailRenderer`
  in the framework components) gives the node of a record's panel; a button in the row's first cell and
  `Alt`+`↓` / `Alt`+`↑` open and close it. The panel is one more `row` with one `gridcell` across the
  columns, `aria-rowcount` and the `aria-rowindex` of the rows below count it, its height is measured and
  the scroll area follows. `opengrid-detail-toggle` fires; the view carries the open rows' keys
  (`detail`). Needs a `row-key`; not offered grouped, as a tree or past the sizer's limit. Texts
  `detailShow`, `detailHide`, `detailPanel`, `detailShown` and `detailHidden`
  ([#318](https://github.com/casoon/opengrid/issues/318)).
- **Export, print:** band names in the header row. The print table writes `Address · City` over a banded
  column; `exportRows(…, { headers })` does the same for CSV and XLSX with the texts
  `get_export_headers(grid)` answers, and a server takes them as `header.<column>` parameters on
  `POST /export/{source}`. A column without a band keeps its field name; JSON has no header row and
  refuses the option ([#353](https://github.com/casoon/opengrid/issues/353),
  [export guide](https://casoon.github.io/opengrid/docs/guides/export/#naming-the-band), [Column bands](https://casoon.github.io/opengrid/docs/api/#column-bands)).
- **Grid:** hide a whole band from its cell. `Delete` on a band's cell, or *Hide band* in its menu
  (`Alt`+`↓`, `Shift`+`F10` or the context-menu key with `column-menu`), hides every column the band
  spans in one step and names the band in the status line; the column list brings it back, and a band
  that is all there is stays ([#352](https://github.com/casoon/opengrid/issues/352),
  [Column bands](https://casoon.github.io/opengrid/docs/api/#column-bands)).
- **Export:** XLSX without a server ([#332](https://github.com/casoon/opengrid/issues/332)).
  `exportRows(provider, query, { format: "xlsx" })` now writes the workbook in the tab for the
  engine in the tab, a worker and the hybrid provider — the same writer and the same type rules as
  the server's. It is a module of its own, `@casoon/opengrid/xlsx/` (about 245 KB brotli), that
  `exportRows` loads the first time and a page that never exports to Excel does not fetch. The
  workbook is held in memory, so a workbook in the tab is bounded by `maxRows` (250 000 by
  default; about 120 MB at 100 000 rows) and by Excel's 1 048 575 rows
  ([export guide](https://casoon.github.io/opengrid/docs/guides/export/#xlsx)).
- **Grid:** a whole record as a form. `Shift`+`F2` on a data cell opens the record in a native modal
  dialog built from the schema — one labelled field per column, the editor its cell would open, a
  column the page fills shown and not editable. Saving checks every field first (the schema, a required
  column, a blocking validator) and keeps the form open with the reason under the field and the focus on
  the first one; otherwise it fires one `opengrid-cell-change` per changed field and the record is **one**
  undo step. A cancelable `opengrid-record-open` lets a page open its own form instead. Needs `row-key`;
  off while grouped and in a tree ([#325](https://github.com/casoon/opengrid/issues/325),
  [Editing a whole record](https://casoon.github.io/opengrid/docs/api/#editing-a-whole-record)).
- **Grid:** a block of cells, marked and copied. `Shift`+arrows, `Shift`+click and dragging mark the
  rectangle between where it began and the focus, announced as a size („3 by 4 cells“) and drawn with
  `data-range`; `Ctrl`/`Cmd`+`C` copies it as values, tab-separated, which a spreadsheet reads and the
  grid's paste reads back unchanged. A text cell a spreadsheet would run as a formula gets the export's
  guard (a leading `'`), which pasting into a text column takes off again. A copy covers the loaded
  rows and says so otherwise; the row selection stays its own thing
  ([#327](https://github.com/casoon/opengrid/issues/327),
  [Copying a range of cells](https://casoon.github.io/opengrid/docs/api/#copying-a-range-of-cells)).
- **Grid:** cell templates. `set_cell_templates(host, { column: ({ value, text, row, key }) => Node })`
  (and `cellTemplates` in `connect` and the React, Vue and Svelte adapters) shows a node the page builds —
  a link, a badge, a small bar — instead of a cell's text. Never an HTML string; the source's value stays
  what search, filters, export, copy and events read. The cell stays one stop of the grid pattern:
  `Enter` goes into its controls, `Escape` comes back. Cells are drawn again when their row changes under
  them ([#317](https://github.com/casoon/opengrid/issues/317), [Cell templates](https://casoon.github.io/opengrid/docs/api/#cell-templates)).
- **Query:** `icontains` and `istarts_with` — `contains` and `starts_with` ignoring case, both sides
  folded with Unicode's lowercase mapping and no locale (`Müller` is found by `müller`; `ß` stays, a
  final `Σ` becomes `ς`, a Turkish `İ` becomes `i` and a combining dot). The engine, SQLite (a function
  the connector registers) and PostgreSQL (`lower` under ICU's `und-x-icu`, so the database needs ICU)
  agree on the new `fold-cases` of the conformance suite. The filter row offers them
  ([#323](https://github.com/casoon/opengrid/issues/323),
  [query semantics](https://casoon.github.io/opengrid/docs/guides/query-semantics/)). Locale collation of sorting is
  [#391](https://github.com/casoon/opengrid/issues/391).
- **Server, provider, grid:** a source that changes. `GET /watch/{source}` is an optional,
  notification-only stream (Server-Sent Events, same token, no rows); the application says when data
  changed with `Server::notify_changed`. `createRestProvider({ …, watch: true })` follows it and
  tells the grid with a cancelable `opengrid-source-changed`. The grid moves **nothing**: the
  status line says once that the data changed and a **Refresh** button (or `refresh(grid)`) runs the
  query again, keeping the view, the focus by record, the selection by key and the history
  ([#328](https://github.com/casoon/opengrid/issues/328),
  [protocol](https://casoon.github.io/opengrid/docs/protocol/#watching-a-source), [A source that changes](https://casoon.github.io/opengrid/docs/api/#a-source-that-changes)).
- **Grid:** filters joined by `or`. The search expression takes `or` and parentheses —
  `country = DE or (qty ≥ 900 and customer = Alpha)`, `and` binding tighter — and a value in double
  quotes. An expression the filter row cannot hold — one with an `or`, or with two conditions on
  one column — becomes the grid's one **nested filter**: one chip in words, and-ed onto the filter
  row, the facets, the search and the page's `filter`, in every query the grid sends; every other
  expression still writes the filter row ([#324](https://github.com/casoon/opengrid/issues/324), [Search](https://casoon.github.io/opengrid/docs/api/#search),
  [Nested filter](https://casoon.github.io/opengrid/docs/api/#nested-filter)).
- **Grid:** a builder for the nested filter — a native modal `<dialog>` with conditions in groups
  that match *all* or *any*. The filter's chip opens it; the new attribute `filter-builder` puts
  *Advanced filter* into the toolbar to start one (`filterBuilder` in the framework components).
  New parts `filter-builder`, `filter-builder-dialog` and `chip-edit` ([#324](https://github.com/casoon/opengrid/issues/324)).
- **Grid:** the view carries the nested filter as `where`, in the wire form of a query's filter
  (type `ViewFilter`); `set_view` restores it and refuses one that names an unknown column, `not`
  or `in` ([#324](https://github.com/casoon/opengrid/issues/324), [The view](https://casoon.github.io/opengrid/docs/api/#the-view)).
- **Texts:** `queryOr`, `queryUnclosed`, `queryUnopened`, `queryMissingCondition`,
  `queryMissingJoin`, `filterApplied`, `filterBuilder`, `filterBuilderJoin`, `filterBuilderAll`,
  `filterBuilderAny`, `filterBuilderCondition`, `filterBuilderGroup`, `filterBuilderAddCondition`,
  `filterBuilderAddGroup` and `filterBuilderEdit`, with their German ([#324](https://github.com/casoon/opengrid/issues/324)).
- **Pivot:** XLSX export, written by the server ([#331](https://github.com/casoon/opengrid/issues/331)).
  `exportPivot(provider, pivot, { format: "xlsx" })` answers the shown pivot as one flat sheet: the
  header row and the rows of its CSV, numbers and dates as typed cells. Over `createPivotProvider`
  and `createRestProvider`, from `POST /pivot/{source}?format=xlsx`
  ([export guide](https://casoon.github.io/opengrid/docs/guides/export/#a-pivot-as-a-workbook)).
- **Elements:** right-to-left layout for `<opengrid-grid>`, `<opengrid-table>` and
  `<opengrid-pivot>`, taken from `dir` on the element or an ancestor: the columns run from the
  right, and in the grid `←` and `→` follow what is on the screen
  ([#320](https://github.com/casoon/opengrid/issues/320), [Right to left](https://casoon.github.io/opengrid/docs/api/#right-to-left)).
- **Export:** a print path for paper and PDF. `prepare_print(grid)` builds a plain table of every
  match of the view, shown only in `@media print` in place of the grid, and `window.print()` prints
  it; a table, a pivot and a grid print black on white whatever the look
  ([#334](https://github.com/casoon/opengrid/issues/334), [Printing the view](https://casoon.github.io/opengrid/docs/api/#printing-the-view)).
- **Grid:** pinned columns. `pin: "start"` or `pin: "end"` in `set_columns` keeps a column in
  place while the others scroll sideways; the reader changes it on the header cell with
  `Alt`+`Shift`+`←`/`→` or from the column menu's *Pin* group, and the view holds that choice as
  `columns.pinned`. A focused cell is scrolled clear of the pinned columns, and when they would take
  more than half of the grid's width they scroll with the others until there is room again. New
  texts `pinGroup`, `pinNone`, `pinStart`, `pinEnd`, `columnPinnedStart`, `columnPinnedEnd`,
  `columnUnpinned` and `pinsReleased`
  ([#316](https://github.com/casoon/opengrid/issues/316), [Pinned columns](https://casoon.github.io/opengrid/docs/api/#pinned-columns)).
- **Grid:** column bands, a header above several columns. A column names its band in
  `set_columns` (`band: "Address"`), and the columns that name the same one share a header cell in
  a row above their own; one level. A band is always in one piece: a column moves inside its band,
  `Ctrl`/`Cmd`+`←`/`→` on the band's cell moves the band with its columns, hiding its last shown
  column hides it, and pinning one of its columns pins the band. The arrow keys cross the two
  header rows, and a data cell names its band and its column as its headers. New part `band`
  ([#319](https://github.com/casoon/opengrid/issues/319), [Column bands](https://casoon.github.io/opengrid/docs/api/#column-bands)).
- **Grid:** lookup columns. `lookup: { key: label }` in `set_columns` gives a `utf8` or `int64`
  column that stores keys the labels a reader reads: the cell and a group's header show the label,
  the editor is the combobox over the labels, the filter row and the "+ Filter" dialog offer a
  choice among them, and `list` and `pills` facets list them. The value stays the key — in the
  query, the view, the events and every export — and the column **sorts and groups by the key, not
  by the label**; its only aggregate is `count`
  ([#326](https://github.com/casoon/opengrid/issues/326), [Lookup columns](https://casoon.github.io/opengrid/docs/api/#lookup-columns)).
- **Grid:** `filter`, the page's filter — a wire filter as JSON, and-ed onto every query the grid
  sends. It is not the reader's: no chip, not in the view, and "remove all" leaves it
  ([#330](https://github.com/casoon/opengrid/issues/330), [The page's filter](https://casoon.github.io/opengrid/docs/api/#the-pages-filter)).
- **Pivot:** the rows behind a cell. With `drill-down`, every value is a button that fires
  `opengrid-drill-down` with the cell's filter — NULL and empty-string groups apart, totals by the
  dimensions they lie in, the pivot's own filter included — and the page shows the rows, in a grid
  through its `filter`; `onDrillDown` in `connect` and the framework components
  ([#330](https://github.com/casoon/opengrid/issues/330), [Drilling down](https://casoon.github.io/opengrid/docs/api/#drilling-down)).
- **Grid:** a grouped grid with `row-key` selects rows: opening and closing a group never changes
  what is selected, a group header is not selected, and select-all takes every row of the filter,
  open or not ([#322](https://github.com/casoon/opengrid/issues/322)).
- **Grid:** the view carries a selection by key as `selected`, and `set_view` restores it after
  asking the source which of the keys still name a record; those that do not are dropped and said
  (new text `selectionMissing`). Selecting fires `opengrid-selection-change` only
  ([#322](https://github.com/casoon/opengrid/issues/322)).
- **Pivot:** calculated measures. A measure with `calc` is shown as its share of the row, the
  column or the grand total (`sum`, `count`), or as a running total along the columns (also `avg`,
  `min`, `max`) — computed by the source,
  chosen from a measure's chip in the toolbar, named in the headers and the exports
  ([#329](https://github.com/casoon/opengrid/issues/329),
  [Calculated measures](https://casoon.github.io/opengrid/docs/api/#calculated-measures)).
- **Texts:** a German translation ships with the npm package as `@casoon/opengrid/texts/de` — every
  text of the grid, the table and the pivot, with `lang: "de"`, to hand to `set_texts` or to the
  `texts` of `connect`; a page that does not import it does not load it
  ([#333](https://github.com/casoon/opengrid/issues/333), [Texts](https://casoon.github.io/opengrid/docs/api/#texts)).

### Changed

- **Build:** the shipped modules are optimised with `wasm-opt -Oz --low-memory-unused`, which makes the
  element module 1.4 KiB, the engine 0.8 KiB and the XLSX module 0.9 KiB smaller (brotli); the budget
  bounds are lowered to match ([#366](https://github.com/casoon/opengrid/issues/366)).
- **Pages:** the project site uses the current shared theme (0.12.12).
- **Pages:** the project site uses the current shared theme (0.12.11).
- **Grid:** the free-text search ignores case. **What breaks:** it sent `contains` and now sends
  `icontains`, so `de` finds `DE`; a source that does not know the new operator refuses the query.
  The operator list of the filter row has two more entries after `starts_with`; `set_texts` keys by
  token, so a page's translations are unaffected, but anything that picked an operator by its
  position in the list has moved.
- **Pages:** the project site uses the current shared theme (0.12.10).
- **Grid:** the search expression reads `or` and parentheses. **What breaks:** ` or ` (and the
  `queryOr` word) inside a value now ends it, a `)` without its `(` inside a value is refused,
  and a value that starts with `"` and has a closing `"` is the text between them — write such
  values in double quotes: `customer = "this or that"`. Input that starts with `(` and a condition
  is a filter, no longer a text search. The pivot's filter field joins with `and` alone, as before
  ([#324](https://github.com/casoon/opengrid/issues/324)).
- **Grid:** two conditions on one column are both kept. `amount > 1 and amount < 5` in the search
  field left only the last one in the filter row; now the whole expression becomes the nested
  filter. The same in the pivot's filter field, where both are and-ed. Expressions with one
  condition per column go to the filter row as before ([#324](https://github.com/casoon/opengrid/issues/324)).
- **Grid:** every grid with `row-key` selects **by key**, grouped or not: the selection stays
  through a sort, a filter, grouping and ungrouping, and select-all asks the source for the keys.
  **What breaks:** with `row-key`, and in a tree, `opengrid-selection-change` is `{ count, keys }`
  and has no `rows` and no `ranges` any more (`SelectionChangeDetail` is a union of
  `SelectionByPosition` and `SelectionByKey`); a sort or a filter no longer drops such a selection;
  `get_view` holds `selected` while something is selected, and `set_view` with a view that has no
  `selected` clears it. Without `row-key` nothing changes
  ([#322](https://github.com/casoon/opengrid/issues/322), `docs/api.md`: *Selecting by key*).
- **Grid:** the view's `columns` has a fourth field, `pinned`, and every column menu has the three
  entries of the *Pin* group. **What breaks:** a TypeScript `View` written out in full needs
  `columns.pinned` (`{}` for none; `ViewInput`, which `set_view` takes, does not); in the
  `opengrid-grid` crate `ColumnLayout::effective` and `ColumnLayout::move_column` take the pins of
  the page as a further argument ([#316](https://github.com/casoon/opengrid/issues/316)).
- **Grid:** in the `opengrid-grid` crate the page's part of the column arrangement is one value,
  `layout::PageColumns` (its pins and its bands). **What breaks:** `ColumnLayout::effective`,
  `pin`, `set_pin` and `move_column` take `&PageColumns` where they took the page's pins as a
  slice. The elements and the npm package are not affected
  ([#319](https://github.com/casoon/opengrid/issues/319)).
- **Grid:** setting `group-by` on a grid that selects by position now says `Selection cleared` and
  fires `opengrid-selection-change` when it drops a selection; it was dropped silently
  ([#322](https://github.com/casoon/opengrid/issues/322)).
- **Pivot (Rust):** a pivot's measure is `opengrid_pivot::Measure` — an `Aggregate` and its
  optional `Calc`. **What breaks:** `PivotQuery::values` and `ValidatedPivotQuery::values` are
  `Vec<Measure>` (they were `Vec<Aggregate>`; the aggregate is `measure.aggregate`), and
  `PivotError` gained `Calc`, so an exhaustive `match` must handle it. The wire form is unchanged
  for a pivot without `calc` ([#329](https://github.com/casoon/opengrid/issues/329)).
- **Grid:** `group-by`, the view's `group` and the toolbar's *+ Group* take three grouping levels; a
  fourth is refused as the third was. The default wording of `groupingFull` is now
  `Grouped by three columns already` ([#321](https://github.com/casoon/opengrid/issues/321)).

- **Rust:** three public items that nothing was meant to use are closed
  ([#357](https://github.com/casoon/opengrid/issues/357)). **What breaks:**
  `opengrid_datasource::ExecutionMode` is gone — the engine takes
  `opengrid_planner::ExecutionMode`; the fields of `opengrid_server::AppState` are private, read
  `registry()` and `max_concurrent_exports()` instead, so a new setting no longer breaks a caller
  that builds one; the modules `opengrid_server::api` and `opengrid_server::registry` are private,
  with what they offered still at the crate root (`AppState`, `ErrorReport`, `router`, `Registry`,
  `RegistryError`, `RowFilter`, `SourcePolicy`); `opengrid_datasource_postgres::pg_type` is
  not public any more.
- **Rust:** `opengrid-export`'s feature `xlsx` writes a workbook **in memory**, and the new feature
  `xlsx-streaming` is what `xlsx` was — finished rows go to a temporary file, which the server has
  and a browser has not ([#332](https://github.com/casoon/opengrid/issues/332)).
  **What breaks:** a crate that enabled `opengrid-export/xlsx` for its constant memory enables
  `xlsx-streaming` now (`opengrid-server` does). New: `opengrid_datasource::wire::result_from_bytes`,
  the binary form of an answer read into a result — it moved there from the element module, and
  `opengrid-datasource` depends on `opengrid-columns` for it.

### Fixed

- **Grid:** copying a block of cells with `Ctrl`/`Cmd`+`C` works in Firefox and Safari, whose `copy` event does not pass through the shadow root ([#327](https://github.com/casoon/opengrid/issues/327)).
- **Grid:** pinned columns hold in Safari (WebKit)
  ([#379](https://github.com/casoon/opengrid/issues/379)): the filter field of a pinned column right
  to left, and the one of a pinned band, stay above their column; a filter field that takes the focus
  stands clear of the pinned fields, and a pinned one no longer moves the grid; a pinned cell that
  takes the focus no longer jumps the grid sideways; and the rows of a grid narrower than its table
  are as wide as the table, so a pinned cell has room to stand in.
- **Grid:** in a tree with rows whose parent is missing, the sentence about them replaced a notice
  that was waiting for the result — a page's `{ notice }` on `set_view` was never said. Both are
  said now, the page's first ([#344](https://github.com/casoon/opengrid/issues/344)).
- **Grid:** after `group-by` changed, the focus stayed on the old cell while the grid acted on the
  first header, so `Enter` and the arrow keys did nothing useful until the focus moved. A cell that
  had the focus now hands focus and active cell to its column's header; a header keeps both, and
  a column menu or the *+ Group* button gets the focus back where it was
  ([#345](https://github.com/casoon/opengrid/issues/345)).
- **Grid:** a grouped grid, and a tree, put their window six rows short of where a key or the
  scrolling asked for it: `Ctrl`+`End` stopped before the last position and `ArrowDown` at the
  window's edge needed two presses ([#342](https://github.com/casoon/opengrid/issues/342)).
- **Docs:** the API reference's link to the protocol, where `where` is described, led to a
  missing page on the project site.

## [0.15.0] - 2026-11-09

**Screen-reader pairings tested: none yet** ([issue #5](https://github.com/casoon/opengrid/issues/5)).
**Browsers:** Chromium (the whole e2e suite: 1405 passed). Firefox and WebKit on Linux
(`gh workflow run ci.yml -f browsers=true`): 1386 passed, 24 skipped by design — no failures, none
on a retry.

The first release with the Rust crates on crates.io: the engine, the connectors and
`opengrid-server`, fourteen crates at the npm package's version. The rest is hardening after a
review of the whole project: the server bounds its work before doing it, tells a caller nothing
about the database and refuses a wrong configuration at startup; PostgreSQL connects over TLS and
both SQL connectors end a statement nobody waits for; the grid keeps its focus, its selection and
its editor through new answers, scrolls a result of any length and does less work per frame.

**Module sizes** (brotli, `just measure-modules`): the elements 279.4 → 288.5 KiB, the engine
145.4 → 149.1 KiB, measured against v0.14.0 — both within their bounds
(`scripts/module-budget.txt`); the elements are 83 bytes under theirs.

**What breaks:**
- Rust: `DataSourceError` gained `Data`, `ErrorCode` gained `Data`, `QueryError` gained
  `OffsetTooLarge` and `ListTooLong`, `SchemaError` one variant, so an exhaustive `match` must
  handle them; `Limits` has the new field `max_list_values` and `AppState` a new field, so a struct
  literal needs them; `Schema::check` refuses a column named `__og_…` or `__grouping_…`.
- Server: `ServerBuilder::build` fails for a token that does not fit a row filter, a token handed
  in twice and an invalid `allow_origin`. A backend failure reaches the client as one sentence and a
  reference, not as the database's text. A tree with a key twice or a cycle answers `data` / `422`
  (it was `backend` / `502`). A `POST /query` without `limit` gets `max_limit`. A tree over five
  million rows, an Excel export over a million rows and a list of more than 1 000 values are
  refused unless the bound is raised. PostgreSQL's `connect` refuses `sslmode=require`; use
  `connect_with_tls`.
- Elements: `set_texts(host, {})` no longer resets the texts (`null` does). The default wording of
  `subtreeCell` and `subtreeOnly` and the name of a disabled add button changed. `page-size="0"`
  means no paging. Results above 312 500 rows scroll through a scaled scroll bar.
- npm: `engines.node` is `>=22.12.0`; the peer ranges are `vue >=3.4.20` and
  `@types/react >=18.3.0`.
- MCP: `opengrid_query` answers 500 rows at most per call, and a server source over `http://` is
  refused unless it is on the machine itself.

### Added

- **PostgreSQL:** `PostgresDataSource::connect_with` and `PoolOptions` set the pool size and the wait,
  create and recycle timeouts, so `max_concurrent_exports` can be sized against a known pool.
- **Rust crates on crates.io:** the portable crates, the connectors and `opengrid-server` (fourteen
  in all) are published with every release at the npm package's version, through crates.io Trusted
  Publishing; `opengrid-wasm` and the `opengrid-web-*` crates stay unpublished
  ([#241](https://github.com/casoon/opengrid/issues/241), [releasing](https://github.com/casoon/opengrid/blob/main/docs/releasing.md#rust-crates)).
- **PostgreSQL over TLS** ([#220](https://github.com/casoon/opengrid/issues/220)).
  `PostgresDataSource::connect_with_tls` takes any `tokio-postgres` TLS connector and **requires**
  TLS (`sslmode=prefer` would fall back to clear text, so it is lifted to `require`; `disable` is
  refused). The cancel request of a dropped statement goes over the same connector. The cargo
  feature `tls` (off by default) adds `rustls_connector`: `rustls` with the `ring` provider, the
  Mozilla roots and optionally a private authority's. `connect` refuses a string with
  `sslmode=require` at once. New dependencies, only with the feature: `rustls`,
  `tokio-postgres-rustls`, `webpki-roots`, `rustls-pki-types`.
- **Editing through `connect` and the framework components** ([#206](https://github.com/casoon/opengrid/issues/206)).
  New options `actions` and `validators` (functions compare by identity, as in `formats`) and the
  callbacks `onRowAdd`, `onPaste`, `onBulkChange`, `onRowAction`, `onSourceReplaced`. `onRowAdd`
  answers with the new row's state, or a promise of it — that is `set_row_state`. The connection
  carries `setCellState` and `setValues`, and so does each component's ref (React: the element;
  Vue: the template ref; Svelte: `bind:this`). React, Vue and Svelte take `rowKey` and `addRow`
  as props; the Angular recipe has them as inputs, `[rowAdd]` and `exportAs: "opengrid"`.
  See the framework guide's "Editing".

### Changed

- **Engine:** the hot paths no longer allocate per row. `in` looks each cell up in a set of the
  literals instead of comparing the whole column once per literal (500 values over 1M rows: 2229 ms
  to 19 ms), `min`/`max` reuse one buffer per group (1M rows by country: 154 ms to 102 ms), and a
  tree keys its nodes on the typed value and builds the paths of the returned page only (100 000
  nodes: roots 24 ms to 8 ms, flat tree 49 ms to 30 ms; native release build). The answers are the
  same ([#214](https://github.com/casoon/opengrid/issues/214)).
- **Engine:** `load_csv` reads the file record by record into the column builders instead of
  scanning every record first. The peak memory of loading the 1M-row demo file (85 MB) drops from
  431 MiB to 159 MiB (native, release build, maximum resident set size); the result is the same
  ([#215](https://github.com/casoon/opengrid/issues/215)).
- **Packaging:** the Cargo feature `pivot` pulls `opengrid-grid` and `opengrid-query`, so
  `set_columns` and `set_formats` exist in a pivot-only build of `opengrid-web-components` too
  (they were gated on `grid`, and a pivot-only build had no way to title its columns or format its
  values). The pivot-only module grows from 125803 to 127991 B brotli (343738 to 351574 B raw);
  `grid+pivot`, the module the packages ship, is the same to the byte raw (876486 B)
  ([#234](https://github.com/casoon/opengrid/issues/234)).
- **Server:** `ServerBuilder::build` now fails at startup for what used to fail on every request or
  silently: a token whose context does not fit a source's row filter (a `tenant_id bigint` filter
  never worked, the context was always sent as text; it is now read as the column's type), a token
  value handed in twice (the last context replaced the first's, so the first tenant got the second's
  rows), and an `allow_origin` that is not a valid header value (it was dropped). **What breaks:** a
  server that was configured with any of these now refuses to start
  ([#221](https://github.com/casoon/opengrid/issues/221)).
- **Server:** data that breaks a rule of the query, a tree with a key twice or a cycle, now answers
  with the new error code `data` and status `422` instead of `backend` and `502`; the message is
  still told in full. The code is added to the end of `ErrorCode` (`opengrid-datasource`), of the
  frozen server codes and of the `ErrorCode` type in `loader.d.ts`. `createRestProvider`, `exportRows`
  and the elements pass a code they do not know on unchanged and treat it as a failure like any
  other. **What breaks:** a `switch` over `ErrorCode` in Rust must handle the new variant, and a client
  that retried `backend` for a tree cycle now sees `data` and retrying does not help
  ([#219](https://github.com/casoon/opengrid/issues/219)).
- **Docs:** the project site uses the current shared theme (0.12.6) and ends with a link to the
  quickstart.
- **Grid:** a further sort key says its place to a screen reader. `aria-sort` stays on the primary
  key only (ARIA 1.2); the header of the second and later keys is described by "Sort key 2", "Sort key
  3" … through `aria-describedby` and a hidden node. **Public API:** the new text key `sortKey`
  (`Sort key {position}`, 1-based) for `set_texts`, documented in `docs/api.md`
  ([#229](https://github.com/casoon/opengrid/issues/229)).
- **Packaging:** a bundler's production build finds the WebAssembly modules and the worker by
  itself ([#238](https://github.com/casoon/opengrid/issues/238)). `loader.js` and `worker.js`
  import the packaged glue statically and the worker is started with the
  `new Worker(new URL(...))` form, so `loadOpengrid()` and `createWorkerProvider()` work in a Vite
  build without `moduleUrl` or `workerUrl`; the options still replace the defaults. Before, such a
  build fell back to the plain table and could not start the engine's worker.
- **Grid:** scrolling, filtering and selecting everything cost less
  ([#235](https://github.com/casoon/opengrid/issues/235), measured with `just measure-grid` over
  100 000 rows and 10 columns in Chromium). A frame now crosses into the DOM once instead of once
  per patch, writes only what differs (a text, an attribute or a removal that is already as it
  should be is left alone), and the operator choices and column markers are written per result
  instead of per frame. A scroll step of three rows: 6 656 DOM writes become 64, the script time
  9.6 ms becomes 2.7 ms and the main-thread time 14.2 ms becomes 4.2 ms. The handler of Ctrl+A
  runs 3.6 ms instead of 11.7 ms, `<opengrid-table>` draws 5 000 rows 20 % faster, and extending a range
  over a large selection no longer takes quadratic time. The DOM, the events and the texts are
  the same.
- **API:** `opengrid-source-replaced` is frozen, typed in `OpengridEventMap` and in the events table
  of the API reference, which says that `loader.js` dispatches it on the grid without bubbling
  ([#234](https://github.com/casoon/opengrid/issues/234)). A test now reads the module's
  `#[wasm_bindgen]` exports from the source and holds them against the frozen functions and an
  explicit internal list, so a new export cannot slip past the freeze. The docs and types no longer
  count events or functions.
- **Grid:** `opengrid-selection-change` carries `ranges` beside `rows`: the selected rows as runs of
  adjacent rows, `{ from, to }`, ascending, both ends inclusive, so a page can take "select all" over
  100 000 rows as one range instead of walking the list. `rows` and `count` are unchanged; in a
  tree `ranges` follow `rows`. **Public API:** the detail gains the field `ranges`
  (`SelectionChangeDetail` in `loader.d.ts`, the events table in `docs/api.md`), additive
  ([#235](https://github.com/casoon/opengrid/issues/235)).
- **Packages:** the peer range of `vue` is `>=3.4.20` and that of `@types/react` is `>=18.3.0`
  ([#237](https://github.com/casoon/opengrid/issues/237)). The shipped Vue types import
  `DefineSetupFnComponent`, which Vue only has from 3.4.20; a project on 3.3 or early 3.4 got a
  type error from our own `.d.ts`. `just types` now also checks the packed adapters against the
  lowest Vue, React and Svelte the ranges allow.
- **npm:** `engines.node` of `@casoon/opengrid` is `>=22.12.0` (it was `>=18`, which is past its end of life), the same as `@casoon/opengrid-mcp`.
- **MCP:** `opengrid_query` answers a window of 500 rows at most, the server keeps 100 sessions
  (the least recently used goes first), the `view` of the tools is a typed schema instead of any
  object, and a server source over `http://` is refused unless it is on the machine itself
  ([#242](https://github.com/casoon/opengrid/issues/242)).
- **Contributors:** the changelog's release headings use the Keep a Changelog form `## [x.y.z] - date`, and the version links at the end of the file work.

### Fixed

- **Grid:** loading the source again leaves nothing of the old one behind
  ([#226](https://github.com/casoon/opengrid/issues/226)). The selection is cleared (and the
  `opengrid-selection-change` event and the status line say so), a tree asks for its levels again
  instead of keeping the old ones, and a facet lists the new source's values. A result with fewer
  rows no longer leaves selected rows that are not there. The rows the reader added and the undo
  history now survive what rebuilds the grid (moving or hiding a column, `tree`, applying a view),
  following their columns by name; a changed `datasource` still starts clean. `<opengrid-table>` and
  `<opengrid-pivot>` re-run their query when `loadRows` or `load` replaces their source, which only
  the grid did.
- **Grid: a selected row is visible under forced colours** ([#230](https://github.com/casoon/opengrid/issues/230)).
  The tint is `Canvas` there and browsers drop `box-shadow`, so a selected row looked like any
  other unless the `selection` column was on. It now keeps a 4px `Highlight` border on its first
  cell.
- **Server and connectors, hardening** ([#222](https://github.com/casoon/opengrid/issues/222)).
  `max_payload_bytes` above axum's 2 MiB is honoured (the router carries the limit; an oversize body
  is still the `limit_exceeded` wire error), every answer has `Cache-Control: no-store` and
  `X-Content-Type-Options: nosniff`, and the `Bearer` scheme matches without regard to case. An
  `offset` past `i64::MAX` is a validation error (`OffsetTooLarge`) instead of a negative one in the
  database, and `Limits::max_list_values` (default 1 000) bounds an `in`, `has_all`, `and` or `or`
  (`ListTooLong`). A decimal that does not fit SQLite's 64-bit integer is a backend error instead of
  a wrapped number. `PostgresDataSource::connect_in_schema` takes a table in a PostgreSQL schema.
  The example server warns when it falls back to a public demo token. **What breaks:** `Limits` has
  a new public field (a struct literal without `..Limits::default()` no longer compiles),
  `QueryError` has two new variants, `SchemaError` one, and `Schema::check` refuses a column named
  `__og_…` or `__grouping_…`, which the connectors use for helper columns.
- **Grid and pivot a11y: a disabled add button answers to what it shows** ([#306](https://github.com/casoon/opengrid/issues/306)).
  axe-core 4.14 reports `label-content-name-mismatch` (WCAG 2.5.3, Label in Name) on `+ Group`
  (`part="add-grouping"`) when it is `aria-disabled`, and on the pivot's `+ Row`, `+ Column` and
  `+ Measure` (`part="add-field"`): the `aria-label` was the reason alone ("Nothing left to add"),
  so a speaker saying "click + Row" did not match the name. The accessible name is now the visible
  text, then the reason: `+ Row. Nothing left to add`. The reasons are the texts `groupingFull`,
  `treeGroupIgnored`, `columnFull` and `nothingToAdd`, unchanged and still translatable; no key is
  new or gone, but the name is now `{addGrouping|addRow|addColumn|addMeasure}. {reason}`, so a page
  or test that read the whole name as the bare reason sees the longer one.
- **Connectors:** a query the server gave up on (its timeout, a client that left) kept running in the
  database. PostgreSQL now gets a cancel request for the connection when the request is dropped
  halfway (`/query`, `/pivot`, a pushed-down tree) and the connection is closed instead of reused.
  SQLite ran on the async thread, to the end, so the timeout could not fire and one slow query held
  every other request; it now runs on a thread of its own and a dropped request interrupts the
  statement. `opengrid_conformance::block_on` waits for a future that is woken from another
  thread (up to two minutes) instead of panicking. `opengrid-datasource-postgres` depends on `tokio` (already in the build) to send the cancel
  request, and SQLite queries of one connector still run one after the other
  ([#217](https://github.com/casoon/opengrid/issues/217)).
- **Grid a11y: a tree node's cell with a subtree summary names what it shows** ([#306](https://github.com/casoon/opengrid/issues/306)).
  The cell shows `10 · Σ 15` but said "10. Sum of the subtree: 15", which axe-core 4.14 reports as
  `label-content-name-mismatch` (WCAG 2.5.3, Label in Name). The texts `subtreeCell` and
  `subtreeOnly` get a new placeholder `{shown}` for the cell's visible text, and the English
  defaults use it: the name is now "10 · Σ 15, Sum of the subtree" (was
  `{value}. {aggregate} of the subtree: {total}` and `{aggregate} of the subtree: {total}`; now both
  `{shown}, {aggregate} of the subtree`). **The default wording changes**, so a test or a page that
  matches the old sentence sees the new one, and the summary is now said once. For a summary that
  is NULL, `{shown}` is the cell text plus the word for none ("10 · Σ (no value)"). The new
  placeholder is additive: a text a page has set without `{shown}` stays valid and is used exactly
  as written; its name then does not contain the visible text, which is the page's decision.
  `{value}`, `{aggregate}` and `{total}` work as before.
- **Grid:** with a far row focused, the last row of the result is drawn again
  ([#309](https://github.com/casoon/opengrid/issues/309)). The focused row keeps its own slot while
  the rows scroll; when that left the window one slot short, the window lost its last row, so a click
  in row 3 followed by a scroll to the end showed no last row. The row dropped is now never the
  first or last row of the result (and so the first row stays too, with a focus far below).
- **Server:** a backend failure reaches the browser as one fixed sentence and a reference
  (`the data source failed (reference og-…)`), no longer as the database's text, which can name a
  table, a hidden column or a tenant's value. New `ServerBuilder::on_error(hook)` receives the full
  cause under the same reference, and every refused token with its reason (never the token); there
  is no logging without it. `DataSourceError::Data` is new: a tree with a key twice or a cycle
  (T1, T3) is told to the caller in full instead of hidden as an outage, and the local engine's
  `TooLarge` is `LimitExceeded` now. **What breaks:** `DataSourceError` has a new variant (an
  exhaustive `match` no longer compiles), `AppState` a new field, and a client that parsed the
  database text out of a `backend` message no longer can. A tree error has the code `data`, see
  *Changed* ([#219](https://github.com/casoon/opengrid/issues/219)).
- **Grid:** a grid that was removed from the page is collected after its popups were opened
  ([#227](https://github.com/casoon/opengrid/issues/227)). The listeners of the column list, the
  filter dialog, the grouping menu and the operator menu held the grid, so one open of any of them
  kept it, its shadow tree and its runtime for the life of the page. They now find the grid from the
  event they receive.
- **Grid: the pager keeps the keyboard focus** ([#285](https://github.com/casoon/opengrid/issues/285)).
  Pressing "Next" onto the last page (or "Previous" onto the first) disabled the button the focus
  stood on and the browser dropped it to the document. It now moves to the nearest pager button that
  still works.
- **Columns:** the binary wire reader no longer panics on forged counts and lengths: a row count of
  `u64::MAX` overflowed `rows + 1` in a text or list column, and path lengths of a flat tree that wrap
  around `u64` passed the sum check and then indexed out of range. Both are now a decode error, so a
  hostile or broken server cannot trap the page ([#212](https://github.com/casoon/opengrid/issues/212)).
- **Server:** pivots, trees and Excel exports are bounded before the work is done, not after it.
  A pivot's grouping sets carry a limit one past `max_cells` (PostgreSQL's single statement one past
  the sets' sum), so a pivot over a high-cardinality dimension no longer reads every group; the
  overflow is `limit_exceeded` (it was a hidden `backend` error in the default pivot path). A tree the
  engine builds has its scope counted against the new `ServerBuilder::max_tree_rows` (default
  5 000 000) before its rows are read, for a level and for an export. The new
  `ServerBuilder::max_xlsx_rows` (default 1 000 000) bounds an Excel export below the sheet's 1 048 576
  rows, since the whole workbook is built in memory: a million rows of ten columns take about
  65 MiB while it is made, and about 25 s, which is past the default timeout of 10 s, so raise
  `timeout` for such exports. **What breaks:** a tree over five million rows, and an Excel export
  over a million rows, are refused unless the bound is raised
  ([#218](https://github.com/casoon/opengrid/issues/218)).
- **Grid: a result of any length can be scrolled to its last row** ([#284](https://github.com/casoon/opengrid/issues/284)).
  The sizer is `rows * row-height` and a browser caps the height of an element (Firefox at about
  17.9 million pixels, Chromium and WebKit at 33.5 million), so past about a million rows the end
  was out of reach. The sizer now stops at 10 million pixels (312 500 rows at 32 px) and above that
  the scroll position is mapped onto the rows: dragging the scroll bar lands proportionally in the
  result (its ends are the first and the last row, to the pixel), while the wheel, touch, the
  arrow and page keys still move a few rows at a time. Ctrl+End and every other far jump of the
  focus place the scroll position first. A result that fits the sizer is drawn exactly as before.
  **What changes:** results between 312 500 rows and the old limit are now scaled too, so the thumb
  of the scroll bar is not exactly proportional while the wheel is used in the middle of such a
  result; a drag of it moves by many rows per pixel.
- **Grid: `--og-row-height` is followed at runtime and a fractional value counts** ([#283](https://github.com/casoon/opengrid/issues/283)).
  A change while the grid stays in the page (a theme switch, a class on a parent) used to leave the
  window math on the old height, so rows overlapped; the grid now notices it through the size of its
  rows. A value like `40.5px` fell back to the default silently; it is now rounded up to 41 px.
- **Query:** an integer literal on a `decimal` column (`{"field": "amount", "op": "gt", "value": 10}`) was
  refused as `ValueTypeMismatch`, although rule S8 allows comparing an integer with a decimal. It is
  now read at the column's scale (an overflow of the precision is still a validation error); a float
  literal on a decimal column stays an error ([#210](https://github.com/casoon/opengrid/issues/210)).
- **Grid:** a filter control that has the focus stays in sight when the filter row is laid out again
  (a window resized, a column shown). The widths and the indent changed under the control and the
  row's own scroll position did not follow, so the control could end up beside the edge and stay
  there (WCAG 2.4.11). Found by a spec that passed only on its retry
  (`at 480px every filter control is in sight`, about 1 run in 20).
- **Pivot and grid: live region, language, names and descriptions** ([#231](https://github.com/casoon/opengrid/issues/231)).
  `<opengrid-pivot>` keeps its status line across answers and changes only its text, where it built
  a fresh `role="status"` with the text already inside on every answer (WCAG 4.1.3); the toolbar and
  the table are drawn around it. The grand total carries our `lang`, and the filter field is named
  by a hidden node with our `lang` instead of `aria-label`. A validation sentence and a tree's
  "context" are hidden nodes the cell is described by (`aria-describedby`) instead of
  `aria-description` (ARIA 1.3 draft); a finding no longer overwrites the context on a tree's first
  cell. The *Add filter* dialog is `aria-modal="true"`, and what it says about a refused value goes
  through the status line instead of a second `role="alert"`.
- **Planner:** a tree the client builds (the source has no trees, or leaves the sort or the paging
  to the client) lost the query's sort when it was not paged, and a tree the source answered but
  could not sort or page came back as plain rows without `children`, `match` and `orphans`. The
  client now builds the whole level in those cases and asks the source for the columns of the tree's
  scope and sums too, which it did not, so a scoped or summing tree failed with an unknown column.
  The hybrid conformance run now covers the tree and list cases
  ([#211](https://github.com/casoon/opengrid/issues/211)).
- **Grid: the ARIA of grouping, selection and sorting** ([#229](https://github.com/casoon/opengrid/issues/229)).
  Group rows and grouped data rows carry `aria-posinset` / `aria-setsize` (the total row none), the
  `<table>` carries `aria-multiselectable="true"` while selection is on, rows carry no
  `aria-selected` while grouped (selection is off there), and only the primary sort key sets
  `aria-sort`: further keys show their order and direction in the header's marks, which stay
  `aria-hidden` — the text key `sortKey` says them, see *Changed*.
- **Engine:** a decimal `sum` of 39 digits was returned as a `decimal(38, s)` that neither wire form
  could read back; it is now an overflow error, like an `int64` sum past its limit. A decimal pushed
  into a column of another scale was stored with a different meaning (100 at scale 0 became `1.00`);
  it is now refused ([#213](https://github.com/casoon/opengrid/issues/213)).
- **Grid:** after a filter, facet or search the row the focus stood on kept showing the old record,
  or stayed on as an empty row past the end; a new answer now clears the pinned row and keeps the
  active cell inside the result. A focus request that a newer query superseded is carried by the
  answer that lands, and an answer no longer pulls the focus back from a filter field or a toolbar
  button the reader moved to. The grouped grand total is asked again when a newer query cut the
  first one short ([#223](https://github.com/casoon/opengrid/issues/223)).
- **Grid:** attributes mean their value, not their presence
  ([#233](https://github.com/casoon/opengrid/issues/233)). `page-size="0"` (or a word) is no paging
  and no longer refuses `group-by`, `tree`, `add-row` or the grouping in the column menu; a
  `row-key` that names no field no longer offers bulk editing or puts `key: null` into events.
  `set_texts` now does what the API reference says: it adds to the texts an earlier call set
  instead of starting from the defaults again (**behaviour change:** `set_texts(host, {})` no longer
  resets the texts; `set_texts(host, null)` does, and `connect` uses it so that its `texts` option
  still means all of them). The pivot mirrors a changed `label` instead of asking its provider again, as
  the grid and the table do.
- **Grid:** with a `row-key`, undo and redo of a record that was not among the loaded rows (a filter
  or a scroll had moved it out) wrote the old value into whichever record sat in its former position.
  The grid is not written to then; the event reaches the page with the record's `key`. A value the
  page sets with `set_values` now ends the undo and redo steps it overrides
  ([#225](https://github.com/casoon/opengrid/issues/225)).
- **Formats follow the page's `lang`** ([#232](https://github.com/casoon/opengrid/issues/232)).
  An `Intl` format without a `locale` read the browser's locale, so a `lang="de"` page in an English
  browser showed `1,234.5` while the screen reader spoke German. The locale is now the explicit
  `locale`, then the nearest `lang` of the page (through shadow roots), then the browser's — and a
  change of `lang` on the page re-resolves the formats and redraws the grid, table and pivot.
- **Grid:** scrolling while a cell was being edited closed the editor in the grid's state but left
  the `<input>` on screen, where `Enter` and `Escape` no longer reached it and the typed value was
  lost. A scroll now leaves the editor open ([#224](https://github.com/casoon/opengrid/issues/224)).
- **Grid:** pasting no longer writes into a column the page fills (`readonly`)
  ([#228](https://github.com/casoon/opengrid/issues/228)). The preview shows those cells with the
  reason and leaves them out, the live region names the column, and a block of nothing else closes
  without an `opengrid-paste`. A preview is discarded when a new result for the whole query lands
  (another sort or filter, a replaced source, a rebuild), and an answer that arrives after one does
  not open one; before, `Enter` applied the block to rows that were no longer there. The preview's
  query is no longer counted in the footer.
- **Engine:** a date or timestamp text with a multi-byte character (a filter literal, a CSV cell, a
  wire value) panicked the parser — a wasm trap in the browser, a 500 on the server; it is now a
  validation error ([#209](https://github.com/casoon/opengrid/issues/209)).
- **Server:** a `POST /query` that named no `limit` read the whole filtered table into memory;
  it now gets `max_limit`, as `docs/protocol.md` always said ([#216](https://github.com/casoon/opengrid/issues/216)).
  An export is unchanged and still reads up to its row bound.
- **Docs:** rustdoc builds without warnings again: broken and private intra-doc links in the
  crate docs now point at public paths or are plain code spans.

## [0.14.0] - 2026-10-26

**Screen-reader pairings tested: none yet** ([issue #5](https://github.com/casoon/opengrid/issues/5)).
**Browsers:** Chromium (the whole e2e suite: 1231 passed). Firefox and WebKit on Linux
(`gh workflow run ci.yml -f browsers=true`): 1216 passed, 19 skipped by design, one WebKit test of
the narrow filter row passed on its retry. The first run found the new paste tests failing in
Firefox — the test's synthetic `ClipboardEvent`, whose `clipboardData` Firefox does not take, not
the grid.

The grid edits like a working tool: new rows from the keyboard, a pasted block with a preview,
lists in a cell, undo, one value for many rows, validation while typing, row actions and editing
while grouped — and the page can hand it rows it already holds. Releases now come from a tag
workflow with npm Trusted Publishing.

**Module sizes** (brotli, `just measure-modules`): the elements 249.7 → 279.4 KiB, the engine
139.9 → 145.4 KiB, measured against v0.13.0 — within their bounds, which the feature PRs raised as they grew them
(`scripts/module-budget.txt`).

**What breaks:**
- Rust: public enums gained variants for lists, so an exhaustive `match` must handle them —
  `Value::List`, `DataType::ListUtf8` and `ListInt64`, `FilterExpr` and `ValidatedFilter`
  `Has`, `HasAll` and `IsEmpty`, `CmpOp::Has` and `HasAll`, `QueryError::ListNotOrdered`,
  `ValueError::NullInList`, and the grid's `FilterOp::IsEmpty`.
- Wire format: unchanged for existing columns; a reader older than 0.14.0 refuses a result that
  carries a list column ("unknown type code").

### Added

- **List values in a cell, with a type-ahead editor** ([#185](https://github.com/casoon/opengrid/issues/185)).
  Schema types `list<utf8>` and `list<int64>`: shown as chips, edited in an ARIA combobox over
  `set_choices` (which may now give `{ value, label }` pairs), several picks, `Backspace` takes
  the last back, `Enter` commits, a text that is no choice is refused with the reason. Filter
  operators **contains**, **contains all** and **is empty** (`has`, `has_all`, `is_empty` on the wire).
  A plain column with choices gets the same combobox instead of a `<select>`. Engine, wire format
  (type codes 8 and 9, additive), CSV (a JSON array in the cell), SQLite (JSON text, `json_each`)
  and PostgreSQL (arrays) agree on 20 conformance cases. **A list has no order:** sorting,
  grouping or `min`/`max` on a list column is refused (`ListNotOrdered`).
  **What breaks:** a page that read `Value` or `DataType` exhaustively in Rust must handle the new
  variants; the wire format is unchanged for existing columns; a reader older than this version
  refuses a result that carries a list column ("unknown type code").
- **Undo and redo of edits** ([#186](https://github.com/casoon/opengrid/issues/186)).
  `Ctrl`/`Cmd`+`Z` and `Shift`+`Ctrl`/`Cmd`+`Z` (or `Ctrl`+`Y`) walk the grid's own history of
  cell edits, added rows and pastes (a paste is one step). Each step fires the original event
  with `undo: true` (`redo: true` forward), so the page saves it like any edit; the status line
  says what was undone. The history ends when the source is replaced.
- **Validation while typing, without blocking** ([#188](https://github.com/casoon/opengrid/issues/188)).
  `set_validators(host, { column: (value, row) => null | { level, message } })` runs on every
  keystroke in the editor and on commit; the message shows under the editor, stays on the cell
  (`data-validation`) and is said once in the status line. An error does not block the commit
  unless the column is `{ validate, block: true }`; type errors from the schema always block.
  `set_cell_state(..., "invalid", message)` reports a finding the page computes elsewhere.
- **One value for every selected row** ([#187](https://github.com/casoon/opengrid/issues/187)).
  With rows selected, `F2` or the column menu's "Set for selected rows" opens the column's editor
  once; committing fires one `opengrid-bulk-change` `{ keys, column, value }` and marks the cells
  unsaved. Needs `row-key`; a read-only column refuses it.
- **Pasting a block from a spreadsheet, with a preview** ([#184](https://github.com/casoon/opengrid/issues/184)).
  `Ctrl`/`Cmd`+`V` on a cell anchors the clipboard's tab-separated (or CSV) text there and
  shows what would happen first — each value read against its column in the grid's number
  notation, unreadable ones marked with the reason, a sentence in the live region. `Enter`
  applies, `Escape` discards; applying fires one `opengrid-paste` with every change and the
  rows past the end (added rows with `add-row`, otherwise cut off). Formula-looking text is
  never evaluated.
- **Adding a record from the keyboard** ([#183](https://github.com/casoon/opengrid/issues/183)).
  `add-row` shows an empty new row after the last one; `Enter` goes on through the columns,
  `Enter` in the last one (or `Ctrl`/`Cmd`+`Enter`) fires `opengrid-row-add`
  `{ values, provisionalKey }` and shows the row at once, unsaved, with a fresh new row focused
  under it. `set_row_state(host, provisionalKey, "saved" | "error" | "saving", detail)` answers.
  Required fields (not nullable) are marked, and adding without one is refused with the cell
  named. Off while grouped, in a tree and with `page-size`.
- **Row actions** ([#189](https://github.com/casoon/opengrid/issues/189)).
  `set_actions(host, [{ id, label }])` adds a trailing column per action with a button on
  every row, reachable as cells of the grid; activating one fires `opengrid-row-action`
  `{ id, row, key }`. The labels are the accessible names; group headers and the total have
  no button.
- **Editing while grouped** ([#190](https://github.com/casoon/opengrid/issues/190)). With a
  `row-key`, the data rows of a grouped grid edit; the change names the record by its key.
  Group headers and the total stay read-only, selection stays off, and a replaced source
  refreshes the group aggregates.
- **Rows the page already holds** ([#182](https://github.com/casoon/opengrid/issues/182)).
  `loadRows(name, rows, schema)` on the local and the worker provider (`load_rows` on the
  engine) takes an array of objects keyed by field name; the schema stays required and the
  result is the same as the same data through CSV. Loading under a name that is already loaded
  replaces the source all at once; a grid on it re-runs its query and keeps its sort, filter
  and focus (by `row-key`). A value that does not fit is refused with the row and field named,
  and the old rows stay. Providers gain `loadRows` and `watch` (`docs/guides/data-you-have.md`).
- **A tree's level in SQL, on request** ([#132](https://github.com/casoon/opengrid/issues/132)).
  `SqliteConnector::with_tree_pushdown(true)` and `PostgresDataSource::with_tree_pushdown(true)`
  answer a level and its subtree aggregates (T1–T7) with `WITH RECURSIVE` and report the
  capability `tree`; the flat tree stays the engine's. **Off by default**: measured on 100 000
  nodes it is slower than the engine's way where the database is close (SQLite about 75 ms
  against 900 ms, a local PostgreSQL about 170 ms against 365–540 ms) — worth it only for a
  large tree over a slow link (`docs/guides/connectors.md`). Every tree case passes against
  both databases either way, and a differential test compares the pushdown with the engine on
  a generated tree of 100 000 nodes.

### Changed

- **Project page** ([#197](https://github.com/casoon/opengrid/issues/197)). The start page
  title is short enough for two lines; the three components it named moved into the lead. The
  hero shows a tighter capture of the grid from the live demo, with a narrower one on phones.
- **Releases:** the npm packages are published by a Release workflow on the tag, with npm Trusted Publishing (provenance, no token), after approval in the `npm` environment; `pnpm release` now checks the commit and sets the tag.

## [0.13.0-mcp] - 2026-10-14

**Not yet tried in a host.** No chat client has rendered the view yet — Claude Desktop
included; the e2e suite runs it in a test host of its own, and the release installs the
packed tarball and asks it over stdio. **Screen-reader pairings tested: none.**

The first release of the MCP server ([#140](https://github.com/casoon/opengrid/issues/140)):
opengrid's grid as an MCP App, on `@casoon/opengrid` 0.13.0. The model and the reader work
on one view; the rows stay with the server. Sources are a CSV with schema or a source of an
`opengrid-server` (URL and token); six tools (`opengrid_open`, `opengrid_set_view`,
`opengrid_describe`, `opengrid_selection`, and for the grid only `opengrid_query`,
`opengrid_sync`). The view ships the elements translated with wasm2js, because the hosts'
CSP allows no WebAssembly. Published alone, under the tag `opengrid-mcp-v0.13.0`; from the
next release on it comes out with `@casoon/opengrid`, with the same version.

## [0.13.0] - 2026-10-10

**Screen-reader pairings tested: none yet** ([issue #5](https://github.com/casoon/opengrid/issues/5)).
**Browsers:** Chromium (the whole e2e suite: 1155 passed). Firefox and WebKit on Linux (`gh workflow run ci.yml -f browsers=true`): 1141 passed, 19 skipped by design — no failures; the two of [#157](https://github.com/casoon/opengrid/issues/157) are gone.

A tree that sums its subtrees and exports whole: a column's aggregate shows on every node with
children beside its own value, and `get_query()` on a tree asks for every node, flat, with its
level and path. Beside it, two Firefox fixes the new browser run found.

**Module sizes** (brotli, `just measure-modules`): the elements 244.1 → 249.7 KiB, the engine
133.8 → 139.9 KiB, measured against v0.12.0 — both past their bounds, which this release raises
(`scripts/module-budget.txt`).

**What breaks:**
- Rust: `TreeSpec` has a new public field, `aggregate` (`aggregate: Vec::new()` in a struct
  literal); `ValidatedTree` has `aggregate` and `aggregate_schema`; `TreeLevel` has
  `aggregate_schema`, `aggregates` and `flat` and is no longer `Eq`;
  `opengrid_columns::wire::TreeSection` has `aggregates` and `flat` and is no longer `Eq`;
  `TreeSpec` and `ValidatedTree` also have `flat`.

### Added

- **The whole tree, flat** ([#166](https://github.com/casoon/opengrid/issues/166), rule T8).
  `tree.flat: true` answers every visible node of a tree depth-first, siblings in the query's
  order, paged like any query; each row's level, its path of keys and — with a filter — whether
  it matches come back as `tree.flat`, in JSON and in the binary form. A source field named
  `level` or `path` (or `match`, with a filter) is refused. Four conformance cases (T8) pass on
  every path.
- **A tree exports whole and flat** ([#166](https://github.com/casoon/opengrid/issues/166)).
  `get_query()` on a grid with `tree` asks for every node of the reader's view, not only the
  open ones; `exportRows` and the server's export write it with `level`, `path` and, with a
  filter, `match` after the query's columns — the path joined (`1 / 2 / 4`) in CSV and XLSX,
  an array in JSON. The server answers a tree's export the way it answers its query, tenant
  rule included, and hands it out in pieces. A worker's answers — the binary form — export a
  tree the same way.
- **Subtree aggregates, in the engine and on the server** ([#165](https://github.com/casoon/opengrid/issues/165), rule T7).
  A tree query takes `tree.aggregate: [{ field?, fn, as }]` and answers, per node of the level,
  the aggregate over the node and all its descendants — from the raw rows, the functions and
  types of grouping (S12); with a filter over the subtree's matches only, context does not
  count. The values come back beside the rows as `tree.aggregates`, in JSON and as one more
  table in the binary form, which a reader from before them refuses. Every source answers it:
  the engine in the tab and the worker, and the server over a file, the rows tier, SQLite and
  PostgreSQL. Four conformance cases (T7) pass on every path.
- **Subtree summaries in the grid's tree** ([#165](https://github.com/casoon/opengrid/issues/165)).
  A column's aggregate — from `set_columns`, the column menu or the view, as in groups — shows on
  every node with children beside its own value, `120 · Σ 1,450`, and is said with the new text
  `subtreeCell` ("120. Sum of the subtree: 1,450"); a node without a value of its own says only
  the summary, with `subtreeOnly` ("Sum of the subtree: 1,450"). A leaf shows its own value; a
  summary the column's type cannot take is said once, as in groups.
- **A guide to the tree** ([#167](https://github.com/casoon/opengrid/issues/167)): *A tree in the
  grid* — from a parent field to the flat export.

### Fixed

- **Firefox: no unnamed tab stop in the narrow toolbar** ([#157](https://github.com/casoon/opengrid/issues/157)).
  The toolbar's row scrolls sideways on a narrow grid, and Firefox made the scroll container a
  stop of its own before the first button. It is out of the tab order now; every button is still
  reached by `Tab` and scrolls into view.

## [0.12.0] - 2026-10-09

**Screen-reader pairings tested: none yet** ([issue #5](https://github.com/casoon/opengrid/issues/5)).
**Browsers:** Chromium (the whole e2e suite: 1138 passed; a GC test of the Angular example passed on
its retry). Firefox and WebKit on Linux (`gh workflow run ci.yml -f browsers=true`): 561 passed in
each; Firefox still has the two failures of [#157](https://github.com/casoon/opengrid/issues/157),
WebKit failed the new CSP test on a reading of the tbody's position WebKit computes as `static`
for any grid — the test, not the grid ([#162](https://github.com/casoon/opengrid/pull/162)).

Typing into a cell edits it, as in a spreadsheet, and `<opengrid-grid>` draws under a
`style-src` without `'unsafe-inline'`.

**What breaks:** nothing in the API. The grid's shadow root has no `<style>` element any more;
its look needs `adoptedStyleSheets` (see *Fixed*).

**Module sizes** (brotli, `just measure-modules`): the elements 243.5 → 244.1 KiB, inside their
bound; the engine is unchanged.

### Added

- **Typing opens the editor.** On a data cell a typed character opens the editor with that
  character in it — replacing the value in a text or number field, as in a spreadsheet — and in a
  select it picks the one choice that is the character or starts with it; `Enter` still commits,
  `Escape` still discards. `F2` opens the editor as `Enter` does. Both are the WAI-ARIA grid
  pattern's; a marks sheet is filled by focusing a cell and typing the mark. `Space` keeps
  selecting the row, a `Ctrl`/`Cmd` shortcut is not typing, and read-only columns, a grouped grid
  and a tree open no editor this way either.

### Fixed

- **`<opengrid-grid>` under a `style-src` without `'unsafe-inline'`.** A page whose policy allows
  styles only from files and hashes — no `'unsafe-inline'`, no nonce — refused the `<style>`
  element in the grid's shadow root and every `style` attribute it set: the grid drew without its
  look, its column widths and its row positions, and the console filled with refusals. The look
  is now a constructed stylesheet adopted into the shadow root (as table and pivot already did),
  the column widths a second adopted sheet of each grid's own, and every inline style is written
  through the CSSOM (`element.style`), which `style-src` does not govern. The shadow root has no
  `<style>` element any more. Needs `adoptedStyleSheets` — every browser of the baseline (Chrome
  and Edge 73+, Firefox 101+, Safari 16.4+); there is no fallback. Tested under
  `script-src 'self' 'wasm-unsafe-eval'; style-src 'self'` with editing, choices, read-only
  columns, widths and scrolling.

## [0.11.0] - 2026-10-08

**Screen-reader pairings tested: none yet** ([issue #5](https://github.com/casoon/opengrid/issues/5)).
**Browsers:** Chromium (the whole e2e suite: 1127 passed), WebKit (`just e2e-browsers` on macOS:
556 passed, 10 skipped by design). Firefox, on Linux (`gh workflow run ci.yml -f browsers=true`,
since Playwright's Firefox does not start on the release machine): **two failures** — an unnamed
tab stop in the narrow toolbar and a scroll area 1 px short after unfolding a cell
([#157](https://github.com/casoon/opengrid/issues/157)); everything else passed.

The grid as an editing surface a page saves cell by cell: the edit names its record, the page says
what became of it, and fills columns of its own. Asked for by a grade entry grid.

**What breaks:** nothing. Every change is an addition.

**Module sizes** (brotli, `just measure-modules`): the elements 239.8 → 243.5 KiB, past their bound,
which this release raises (`scripts/module-budget.txt`); the engine is unchanged to the byte.

### Added

- **Saving edits from the page** ([#153](https://github.com/casoon/opengrid/issues/153)).
  - `row-key="<field>"` names the record: `opengrid-cell-change` carries `key`, the edited row's
    value of that field, next to `row` — which holds only until something sorts or reloads.
  - `set_cell_state(host, key, column, state, message?)` with `saving`, `saved` or `error`.
    `saved` takes the unsaved mark off without a reload; `error` keeps the value and the mark,
    sets `aria-invalid` and says `message` in the grid's one polite live region. The focus never
    moves.
  - Each state is a part of its own next to `cell` — `cell-saving`, `cell-saved`, `cell-error` —
    so a page styles it with `::part(cell-error)`.
  - `set_values(host, [{ key, column, value }])` shows values the page computes. Not edits: no
    unsaved mark, no event.
  - `readonly: true` in `set_columns`: the column never opens an editor and its cells say
    `aria-readonly`. `<opengrid-table>` refuses the option.
  - States and values name records, so they outlive sorting, filtering and reloading; another
    `row-key` or `datasource` forgets them. A guide: *Saving edits from the page*.

## [0.10.0] - 2026-10-02

**Screen-reader pairings tested: none yet** ([issue #5](https://github.com/casoon/opengrid/issues/5)).
**Browsers:** Chromium (the whole e2e suite: 1116 passed; the 480 px filter test, a known flake, passed on its own rerun). WebKit and Firefox: **not run** for this release.

The grid shows a tree: rows that name their parent, loaded a level at a time, with the treegrid's
keys and a selection by key. Beside it, the query of a view without an element, a sentence of the
page said with a new view, and Intl formats under a strict Content Security Policy.

**What breaks:**
- Rust: `Query` and `QueryResult` have a new public field, `tree`; struct literals need it
  (`tree: None`). `DataSourceCapabilities` has a new field, `tree`.

**Module sizes** (brotli, `just measure-modules`): the elements 224.8 → 239.8 KiB, the engine
118.8 → 133.8 KiB — both past their bounds, which this release raises (`scripts/module-budget.txt`):
the tree in the grid and in the engine is most of it; `view_query`'s share is 5.3 KiB raw.

### Added

- **A tree in `<opengrid-grid>`** ([#135](https://github.com/casoon/opengrid/issues/135), E38).
  `tree="parent_id"` (and `tree-key`, `id` when absent) shows the rows as a `treegrid`, loaded a
  level at a time with each node's child count, so a leaf offers nothing to open. Rows carry
  `aria-level`, `aria-posinset`/`aria-setsize`, `aria-expanded` where something opens and
  `aria-busy` while it loads; the first column is indented by depth. On a node's first cell `→`
  opens it or goes to its first child, `←` closes it or goes to its parent; a click on the first
  cell opens or closes it. A filter keeps the path to a match as muted context; the status line
  counts matches and names orphans once. Open nodes travel in the view's `expanded`, each `[key]`.
  `page-size` refuses a tree; `group-by` is not used in one and + Group says why. React, Vue and
  Svelte take `tree` and `treeKey`.
- **A tree's selection names nodes by key** ([#135](https://github.com/casoon/opengrid/issues/135)).
  It stays when nodes close over it and when the grid is sorted or filtered;
  `opengrid-selection-change` carries `keys`, and `count` counts every selected node. Select-all
  takes the nodes shown. Editing is off in a tree.
- **The query of a view without an element** ([#144](https://github.com/casoon/opengrid/issues/144)).
  `engine.view_query(source, columns, view)` answers what `get_query()` answers on a grid with
  these columns once the view is applied — so a server can count or export a saved view without a
  browser. A view naming an unknown column, or a value its column cannot hold, is refused with every
  problem named.
- **`set_view(host, view, { notice })`** ([#146](https://github.com/casoon/opengrid/issues/146)).
  The page's sentence — "Saved view Q3 applied" — is said once, with the result:
  `52 matches · Saved view Q3 applied`. A view the element already has says nothing, notice or not.
  The pivot takes it too.
- **One level of a tree, in the engine** ([#129](https://github.com/casoon/opengrid/issues/129), E38).
  A query takes `tree: { key?, parent, under? }` and answers the children of `under` (or the
  roots) with `tree: { children, match, matches, orphans }` beside the rows: orphans are roots,
  a key twice or a cycle is an error with a sentence, a filter shows matches with their
  ancestors as context, a sort orders siblings. The local engine answers it in the tab and the
  worker, the planner keeps a tree with its filter on one side, and sources say whether they can
  with the new capability `tree` (written only when true). The server refuses a tree query for
  sources without it. Nine conformance cases (T2–T6) pass natively and in the browser.
- **The tree on the server, and the tenant rule** ([#131](https://github.com/casoon/opengrid/issues/131), plan point 122).
  The tree part takes `scope`, a filter that decides which rows the tree consists of; the server
  puts its mandatory row filter there, so another tenant's row is never a match, context or child
  and a node under one becomes an orphan. Every connector answers a tree: the file and rows tiers
  through the engine, SQLite, PostgreSQL and any other through `Connector::tree`, which asks for
  the rows of the scope and lets the engine answer the level. `GET /source` reports `tree` for
  every source. The tree conformance cases (now twelve, three on `scope`) pass against a file,
  the rows tier, SQLite and PostgreSQL through `POST /query`.
- **A tree's level in the binary result form** ([#135](https://github.com/casoon/opengrid/issues/135)).
  Kind `2`: the result, then the tree part (matches, orphans, the child count per row, matches
  as a bitmap). The engine's `execute_columns` — what the worker and the local provider call —
  and the server answer a tree in it; a reader of plain results refuses it instead of losing the
  part. Before, the worker could not answer a tree at all, and the server fell back to JSON.

### Fixed

- **Intl formats work under a strict Content Security Policy** ([#139](https://github.com/casoon/opengrid/issues/139)).
  `set_formats` built its formatters with `new Function`, which throws without `'unsafe-eval'`. They
  come from a static snippet now; no code is built at run time.

## [0.9.0] - 2026-10-01

**Screen-reader pairings tested: none yet** ([issue #5](https://github.com/casoon/opengrid/issues/5)).
**Browsers:** Chromium (the whole e2e suite, 1053 passed) and WebKit (Playwright's, not Safari:
519 passed, 10 skipped). Firefox: **not run**.

The pivot grows: two column dimensions with a named header, and limits set by a measurement of
what a browser draws as a table in about a second.

**What breaks:**
- A pivot over the new budget of 131 072 cells is an error now, though its rows and columns are
  each inside their limits — 2 000 rows × 256 columns was allowed before (E39).
- Rust: `PivotLimits` has a new field, `max_cells`.

**Module sizes** (brotli, `just measure-modules`): the elements 224.0 → 224.8 KiB, the engine
118.8 KiB, both inside their bounds.

### Fixed

- **An answer no longer takes the focus away in `<opengrid-pivot>`** ([#124](https://github.com/casoon/opengrid/issues/124)).
  Every answer redraws the pivot; a reader on a toolbar control, a sort or fold button, or
  typing into the filter field lost the focus and the typed text. The focused control is found
  again after a redraw, and the field keeps its text — until the expression is added.

### Changed

- **The pivot's limits follow a measurement** ([#122](https://github.com/casoon/opengrid/issues/122), E39).
  A browser draws a native table in time proportional to its cells, whatever their shape
  (`just measure-pivot`: 128 000 cells in 0.7 s in Chromium, 1.0 s in WebKit; 512 000 in 3.1 s
  and 4.7 s). So a pivot now has a budget of **131 072 cells** (rows × generated columns,
  `PivotLimits::max_cells`, reported by `GET /source`), the row limit rises from 2 000 to
  **10 000** and the column limit stays 256. **What breaks:** a pivot wider than the budget —
  2 000 rows × 256 columns was allowed — is an error with a sentence now. Rust: `PivotLimits` has
  a new field.

### Added

- **Two column dimensions in `<opengrid-pivot>`** ([#120](https://github.com/casoon/opengrid/issues/120)).
  `columns="ordered_year,status"` gives a header row per dimension, the outer value spanning its
  inner ones, then the measures. With two, the pivot is a complex table: every header cell has an
  `id` and every value cell `headers` naming its row and column headers. The engine's limit
  (`PivotLimits::max_column_dimensions`, reported by `GET /source`) is 2 now; three is an error
  with a sentence. The toolbar offers "+ Column" until there are two; `columnFull` reads "Two
  column fields already". Conformance cases with two column dimensions run on every path.

## [0.8.1] - 2026-09-30

**Screen-reader pairings tested: none yet** ([issue #5](https://github.com/casoon/opengrid/issues/5)).
**Browsers:** Chromium, the whole e2e suite. A fix to the types; nothing breaks.

### Fixed

- **`get_view` no longer widens a grid's view** ([#117](https://github.com/casoon/opengrid/issues/117)).
  0.8.0 made it generic, and where its result flowed into a typed place TypeScript inferred
  `View | PivotView`. It is two overloads now: without a type argument the grid's `View`,
  with one (`get_view<PivotView>(pivot)`) the pivot's.

## [0.8.0] - 2026-09-30

**Screen-reader pairings tested: none yet** ([issue #5](https://github.com/casoon/opengrid/issues/5)).
**Browsers:** Chromium (the whole e2e suite, 1047 passed) and WebKit (Playwright's, not Safari:
516 passed, 10 skipped). Firefox: **not run**.

The pivot on the grid's level: titles and formats, a view and events, sorting, folding, choosing
the fields and filtering — each from the keyboard, each part of the view.

**What breaks:**
- `<opengrid-pivot>`'s row-dimension headers — and its measure headers without a column
  dimension — hold a sort button now, and a group's subtotal header a fold button; the direction
  and fold marks are `aria-hidden` text beside the names. A page that read a header's
  `textContent` reads the mark too; read the button's first `span`, or what a reader hears.
- Rust: `PivotQuery` and `ValidatedPivotQuery` have new fields (`sort`; `orders`, `sort`), so a
  struct literal needs them. The JSON form is unchanged for a pivot without `sort`.

**Module sizes** (brotli, `just measure-modules`): the elements 206.2 → 224.0 KiB, the engine
115.2 → 118.8 KiB; both bounds raised with their reasons in `scripts/module-budget.txt`.

### Added

- **Titles and formats in `<opengrid-pivot>`** ([#104](https://github.com/casoon/opengrid/issues/104)).
  `set_columns` gives a row dimension or a measure its `title`, and `set_formats` formats
  dimension values in the headers and measure cells, by field name or measure alias — as at the
  grid and the table. NULL and the empty string keep their words in a header. Any option but
  `title` is reported in the status line. `get_pivot` still exports raw names and values.
- **A view and events for `<opengrid-pivot>`** ([#106](https://github.com/casoon/opengrid/issues/106)).
  `get_view`/`set_view` read and write `{ rows, columns, values }` — the three attributes as one
  value, set in one query — and `opengrid-view-change` reports every change of them.
  `opengrid-query` now fires after every pivot answer too. `OpengridPivot`'s `view`,
  `defaultView` and `onViewChange` are typed `PivotView` in React, Vue and Svelte;
  `get_view<PivotView>(pivot)` in TypeScript. `ViewChangeDetail` and `Connection` take a type
  parameter whose default is the grid's, so existing code compiles unchanged.
- **Sorting in `<opengrid-pivot>`** ([#108](https://github.com/casoon/opengrid/issues/108)).
  Each level is ordered by its own values or by a measure over the whole row, ascending or
  descending; subtotals stay after their group (new rule P9, with conformance cases on the local
  engine, WebAssembly, PostgreSQL and the export). The pivot query takes `sort:
  [{ field, by?, direction }]` — sent only when there is one — and the element a `sort` attribute
  that is part of its view. Row-dimension headers, and measure headers without a column
  dimension, are sort buttons with `aria-sort`. On PostgreSQL a sorted pivot runs one query per
  level instead of one `GROUPING SETS` statement.
- **Folding groups in `<opengrid-pivot>`** ([#110](https://github.com/casoon/opengrid/issues/110)).
  With two row dimensions or more, a group's subtotal row header is a button with
  `aria-expanded` that folds the group's rows away and opens them again, without a new query.
  The status line says it (`groupCollapsed` / `groupExpanded`); the folded groups are a
  `collapsed` attribute, part of the view. New parts `group-toggle` and `group-mark`.
- **Choosing the fields of `<opengrid-pivot>`** ([#112](https://github.com/casoon/opengrid/issues/112)).
  With the `toolbar` attribute the reader chooses rows, the column and measures: per axis a
  group of chips — move earlier/later, remove — and an add menu ("+ Row", "+ Column",
  "+ Measure") offering what the page offers in the new `fields` and `measures` attributes. No
  dragging; the menu has the grid's keyboard. Each change is one view, one query. New parts
  `field-group`, `add-field`, `field-menu`, `chip-move`, and twelve text keys (`pivotToolbar`,
  `addRow`, `fieldRemove`, …).
- **Filtering `<opengrid-pivot>`** ([#114](https://github.com/casoon/opengrid/issues/114)).
  A `filter` attribute takes the wire's filter JSON and is part of the view; the filter acts on
  the raw rows, before the pivot. With `toolbar` the reader gets a "Filters" group: a field for an
  expression in the grid's language (`country = DE and qty ≥ 3`) and a removable chip per clause,
  plus "Remove all". The types come from a pivot the provider already answers (the pivot has no
  schema of its own). Three new text keys: `pivotFilters`, `pivotFilterLabel`, `pivotFilterHint`.

## [0.7.2] - 2026-09-30

**Screen-reader pairings tested: none yet** ([issue #5](https://github.com/casoon/opengrid/issues/5)).
**Browsers:** Chromium, the whole e2e suite. A fix to the toolbar's column list; nothing breaks.

### Fixed

- **"Columns" stays open while columns are ticked** ([#101](https://github.com/casoon/opengrid/issues/101)).
  Unticking one column closed the list and put the focus into the table header, because each
  tick rebuilds the grid. The list is now a panel under its button, like "+ Filter": it stays
  open across the rebuild with the focus on the ticked checkbox, and closes on `Escape` (focus
  back to the button), a click outside or the button. It no longer opens inline and pushes the
  toolbar aside.

## [0.7.1] - 2026-09-30

**Screen-reader pairings tested: none yet** ([issue #5](https://github.com/casoon/opengrid/issues/5)).
**Browsers:** Chromium, the whole e2e suite. A fix to the filter row of 0.7.0; nothing breaks.

### Fixed

- **An unfiltered column keeps its default comparison after a view** (#96). Applying a view
  wrote the placeholder `is` into every column it did not filter, so a text column showed
  *is* instead of *contains*. It is back on its type's default now, as after a reset.

## [0.7.0] - 2026-09-30

**Screen-reader pairings tested: none yet** — the VoiceOver pass is prepared and not yet run
([issue #5](https://github.com/casoon/opengrid/issues/5)). **Browsers:** Chromium and
WebKit (Playwright's, not Safari), the whole e2e suite each. Firefox: **not run**: Playwright's
Firefox does not start on the release machine.

**What breaks:** the filter row's `filter-operator` is a `<button>` now, not a `<select>` (#96).

**Module sizes** (brotli, `just measure-modules`): the elements 204.1 → 206.2 KiB (the operator
menu), the engine unchanged at 115.2 KiB.

### Changed

- **The filter row is one field per column** ([#96](https://github.com/casoon/opengrid/issues/96)).
  It had two controls per column, a comparison `<select>` and a value field, and at ordinary
  widths both were cut off. Now the value field takes the column's width and the comparison is
  a small button inside it: it shows the comparison as a sign (`∗`, `=`, `≥`, …), names it in
  words (`customer operator: contains`) and opens a menu (`operator-menu`) of what the type
  allows, with the column menu's keys. Typing filters with the type's default — *contains* for
  text, *is* for numbers and dates; a comparison picked while the field has a value filters at
  once. A boolean keeps its *any / yes / no* choice, without a button.
  **What breaks:** `filter-operator` is a `<button>` now, not a `<select>`; a page script that
  set its `value` sets nothing. The new part `operator-menu` is the menu.

## [0.6.0] - 2026-09-29

**Screen-reader pairings tested: none yet** — the VoiceOver pass is prepared and not yet run
([issue #5](https://github.com/casoon/opengrid/issues/5)). **Browsers:** Chromium, the whole
e2e suite. WebKit (Playwright's, not Safari): the whole suite; its one failure, the plain-DOM
stand-in counting a second table, is fixed in this release (#93). Firefox: **not run**:
Playwright's Firefox does not start on the release machine.

**What breaks** (details in the entries below):
- the pivot's `header` part moved from its `<thead>` to each column header cell (#29);
- in the Rust crates, the opengrid types no longer implement `serde` — read and write them
  with `opengrid_json` (#41). The npm package's JavaScript API is unchanged apart from
  additions.

**Module sizes** (brotli, `just measure-modules`): the elements 215.8 → 204.1 KiB, the engine
124.9 → 115.2 KiB — `serde` left both modules (#41), and the engine now answers pivots (#28).

### Added

- **Data without JavaScript** ([#84](https://github.com/casoon/opengrid/issues/84)). A page
  can write its data as a plain `<table>` inside an element. Without script, that's what
  readers and crawlers see; once the element has rendered, its shadow root replaces it, so
  nothing is read twice. When the module can't load, the plain-DOM stand-in now shows the
  page's table (through a `<slot>`) instead of hiding it behind an empty skeleton. The
  skeleton only shows when there is no table of its own.
- **The pivot in the browser** ([#28](https://github.com/casoon/opengrid/issues/28)).
  `createLocalProvider` and `createWorkerProvider` answer `<opengrid-pivot>`: the engine runs
  the pivot's grouping sets over the data the page loaded, with the server's limits
  (`Engine.pivot`, `Engine.pivot_columns`, a `pivot` message in the worker). The element calls
  a provider's new optional `pivot(json)` and falls back to `execute`, so providers of a page's
  own keep working; `createPivotProvider` has `pivot` too. `examples/pivot-demo/browser.html`
  shows it without a server.
- **XLSX export on the server** ([#72](https://github.com/casoon/opengrid/issues/72)).
  `POST /export/{source}?format=xlsx` writes an Excel workbook, and `exportRows(rest, query,
  { format: "xlsx" })` asks for it through `createRestProvider` — with any other provider it is
  a `TypeError`. Values are Excel types where Excel holds them exactly (numbers, dates,
  date-times in UTC, booleans) and text where it cannot (integers past 2⁵³, decimals past 15
  digits, sub-millisecond timestamps), so no value changes; Excel's row and cell limits are
  errors, never a shortened file. New server-side dependency: `rust_xlsxwriter`, behind the
  feature `xlsx` of `opengrid-export`, so the browser modules do not carry it.
- **`<opengrid-table>` and `<opengrid-pivot>` can be styled, and the table takes formats**
  ([#29](https://github.com/casoon/opengrid/issues/29)). Both render into a shadow root, so
  no page rule reached their cells. They now carry parts named like the grid's — `table`,
  `caption`, `header`, `row`, `cell`, the table's `sort-button`, the pivot's `row-header` and
  `total-row` — and `examples/pivot-demo` and `examples/table-demo` style them through
  `::part`. The table shows its values as the grid does: `formats` apply to its cells, and
  `presentation` (`set_columns`) gives a column its `title`, `align`, `mono`, `emphasis` and
  `muted`; the grid's `width`, `aggregate` and `facet` are refused for a table with an alert
  rather than ignored. A number is right-aligned by its type, as in the grid.
  **What breaks:** the pivot's `header` part was on its `<thead>`; it is now on each column
  header cell, like the grid's.

### Changed

- **One JSON codec for browser and server, and no `serde` in the browser**
  ([#41](https://github.com/casoon/opengrid/issues/41)). `opengrid-json` reads and writes
  every JSON form — query, schema, view, texts, errors, the JSON result — on both sides,
  so the two cannot read the same bytes two ways. `serde` and `serde_json` are gone from
  both browser modules. Against 0.5.0, with everything else in this release (`just
  measure-modules`, brotli): the elements 215.8 → 204.1 KiB, the engine 124.9 → 115.2 KiB,
  although the engine now answers pivots too. What is read and refused is what `serde_json` read
  and refused (checked against it as an oracle); what is written is what it wrote, keys
  aside — an object now keeps the order it is written in instead of sorting its keys —
  and one rare case: where a float has two shortest spellings, the one closer to the
  value is written. Both read back to the same number.

  **What breaks** (Rust crates only; the npm package and its JavaScript API are
  unchanged): the opengrid types no longer implement `serde::Serialize`/`Deserialize`.
  Read and write them with `opengrid_json` (`from_str`, `to_string`, `FromJson`, `ToJson`);
  `Value::deserialize_typed` is `Value::from_json_typed`, and a filter literal is an
  `opengrid_json::Json`.

### Fixed

- **`<opengrid-table>` says it is loading** ([#86](https://github.com/casoon/opengrid/issues/86)).
  Until its first answer it was a table with a caption and no rows, which a screen reader
  couldn't tell from an empty one. The waiting table now carries `aria-busy="true"`, and
  the table with its answer doesn't.

## [0.5.0] - 2026-09-28

**Screen-reader pairings tested: none yet** — unchanged since 0.1.0
([issue #5](https://github.com/casoon/opengrid/issues/5)). **Browsers:** Chromium, the whole
e2e suite. WebKit (Playwright's, not Safari): the whole suite, one failure — the layout
misses the look's colour and font until the first restyle
([#81](https://github.com/casoon/opengrid/issues/81), there since 0.3.0). Firefox: **not
run** — Playwright's Firefox did not start on the release machine.

**What breaks:** no frozen name was renamed or removed; what moved is structure a page
stylesheet or script may have leaned on:
- the pager is in `part="footer"` now, not above the header (#75);
- a boolean column's filter-row control is a `<select>` (any / yes / no), no longer a
  checkbox (#60);
- a column is drawn at least 96 px wide with the column menu, 64 px without, and at least
  128 px while the filter row shows (#61, #62);
- the toolbar's buttons sit in an inner row without a part, and an opened column list
  follows the density (#77).

**Module sizes** (brotli, `just measure-modules`): the elements 211.2 → 215.8 KiB, the
engine 122.6 → 124.9 KiB (the resource report's measuring, #70).

### Added

- **A resource report** ([#70](https://github.com/casoon/opengrid/issues/70)). The grid fires
  `opengrid-query` after every answer of its provider — `{ kind, ms, rows, total, bytes,
  form, memory }`: where it ran, the round trip measured in the tab, what came back and in
  which form, and the element module's WASM memory. The local and worker providers answer
  `stats()` — the engine's WASM memory and, per loaded source, rows, columns and bytes held
  (`Engine.stats()`, a worker message `stats`). Measured always, sent nowhere.
- **Column titles** ([#66](https://github.com/casoon/opengrid/issues/66)). `set_columns` takes
  `title` per column — what a reader reads wherever the grid names the column: the header,
  the column list, the filter row's labels, the column menu, the "+ Filter" dialog and
  "+ Group" menu, group rows, chips, facet headings, search suggestions (which show the
  field name beside it, since that is what an expression takes) and every announcement.
  The field name stays the identifier in queries, views, expressions, exports and events.

### Fixed

- **The toolbar on a narrow grid** ([#77](https://github.com/casoon/opengrid/issues/77)).
  On a phone it wrapped into four rows, 178 of a 460 px grid, and left room for four
  rows of data. Under 560 px of grid width, the search field now takes a line of its own
  and the buttons stay in one row that scrolls sideways; a button that takes the focus
  comes fully into view. At a 320 px viewport (reflow, 1.4.10) it wraps as before. The
  buttons now sit in an inner row without a part, so `::part` rules are unaffected;
  an opened column list comes after the density rather than before it.
- **The pager sits in the footer** ([#75](https://github.com/casoon/opengrid/issues/75)).
  It stood between the filter row and the header, in the browser's unstyled buttons. It
  now follows the status in `part="footer"`, below the rows it pages, as compact glyph
  buttons (« ‹ › ») that keep their names — "First page" and so on — as `aria-label`.
  A stylesheet that placed `[part="pager"]` by its old position has to follow.
- **A boolean column in the filter row** ([#60](https://github.com/casoon/opengrid/issues/60)).
  It was a checkbox whose value reads `on` whether ticked or not: the grid showed a chip
  "… is on" with nothing filtered, and the first filter on any other column silently
  brought `= true` along. It is now a choice of three — *any*, *yes*, *no* — with three new
  text keys `filterAny`, `booleanTrue`, `booleanFalse`. The "+ Filter" dialog reads a
  boolean's checkbox by whether it is ticked.
- **A narrow column keeps its name** ([#61](https://github.com/casoon/opengrid/issues/61)).
  With the column menu, a sorted 80 px column showed only "▲ ⋯": the header reserved a
  fixed 2.75em for the sort marks on top of the menu button. It now reserves what stands
  beside the name, the name keeps two characters at least, and a column is drawn at least
  96 px wide with the column menu (64 px without) whatever width it was given.
- **The filter row stands under the columns and scrolls with them** ([#62](https://github.com/casoon/opengrid/issues/62)).
  Its groups sat at fixed 248 px steps and the row scrolled on its own, so at a phone's
  width a field was under the wrong column. Each group is now as wide as its column and
  starts where it starts (measured from the header, again whenever the table changes size),
  rows and filter share one horizontal position, and the table is at least as wide as its
  columns' minimum widths — a column without a width of its own no longer shrinks to a few
  pixels, the grid scrolls sideways instead.

## [0.4.0] - 2026-09-28

**Screen-reader pairings tested: none yet** — unchanged since 0.1.0
([issue #5](https://github.com/casoon/opengrid/issues/5)). **Browsers:** as in 0.1.0.

**Module sizes** (brotli, `just measure-modules`): the engine 335.1 → **122.6 KiB** (no
Arrow, #37); the elements 201.9 → 211.2 KiB (the binary result codec, #38). A page with grid
and engine loads about 334 KiB instead of 537 KiB.

### Added

- **The server as a library, sources as connectors** ([#45](https://github.com/casoon/opengrid/issues/45)).
  A new crate `opengrid-connector` holds the one contract a source implements: `schema`,
  `capabilities` and `execute`, with optional `pivot` and `export` that default to plain
  queries. `opengrid-server` holds its sources as `Arc<dyn Connector>` and has a builder —
  `Server::builder().source(name, connector, policy).token(..).build().await` — so an
  application hands in its own source without changing the server. The server still checks
  the token, the allowed fields and the row filter before a connector sees a query.
  PostgreSQL and the local engine are reference connectors. See
  [Connectors](https://casoon.github.io/opengrid/docs/guides/connectors/).
- **Sources that only hand out rows** ([#46](https://github.com/casoon/opengrid/issues/46)).
  `RowSource` (`schema`, `scan` in pieces) wrapped in `Rows` is a full connector: the engine
  answers every query on the server. `max_scan_rows` (default 1 000 000) bounds the rows one
  answer reads; over it the server answers `413 limit_exceeded`. `DataSourceError` has a new
  variant `LimitExceeded`.
- **Conformance for connector authors** ([#47](https://github.com/casoon/opengrid/issues/47)).
  `opengrid_conformance::check_source(&source)` runs every case against any source and returns
  a `Report` (`assert_ok()` for tests); `suite_dir`, `fixture_schema`, `fixture_csv` say where
  the fixture is. A `Connector` runs through `opengrid_connector::AsSource`.
- **The server protocol, and a runner that proves a server** ([#48](https://github.com/casoon/opengrid/issues/48)).
  [`docs/protocol.md`](https://casoon.github.io/opengrid/docs/protocol/) describes what an opengrid server speaks — endpoints,
  the query object, both result forms, errors, export — and the four duties of a server:
  token, row filter, field allowlist, bounds. `opengrid-conformance --endpoint <url> --token <t>`
  runs the whole suite over HTTP in both result forms against any server, in any language
  (`check_endpoint` in the library).
- **The rows tier streams** ([#50](https://github.com/casoon/opengrid/issues/50)). A rows-only
  source is read piece by piece and the server keeps only what the answer needs: top
  `offset + limit` for a page, partial aggregates per group. 100 million generated rows answer
  a page in 13 s with 75 MiB, a grouping in 16 s with 41 MiB (reading them into one table
  first would take about 4.5 GiB). `max_scan_rows` now bounds the rows or groups an answer
  holds, not the rows read; `Rows::compact_at` tunes how often held rows are cut back.
  `Table::concat` in `opengrid-columns`.
- **SQLite as a reference connector** ([#51](https://github.com/casoon/opengrid/issues/51)).
  `opengrid-connector-sqlite`: filter, sort, group, aggregate and paging answered by SQLite
  itself; a file, no installation (`rusqlite`, SQLite compiled in). All conformance cases
  pass, plus a differential test against the engine where SQLite's habits differ most (NaN in
  sums and extremes, NaN and -0.0 as groups, decimal averages). `examples/server` has a
  `demo-sqlite` preset.
- **Results travel in a binary form** ([#38](https://github.com/casoon/opengrid/issues/38)),
  `application/vnd.opengrid.columns`: the engine's columns written out, decimals exact, no
  text per cell. `Engine.execute_columns` and `Planner.finish_columns` answer it next to
  the JSON methods; the worker hands it over without a copy; `opengrid-server` answers it
  for `POST /query` and `POST /pivot` when `Accept` asks, JSON otherwise (with
  `Vary: Accept`). The elements and `exportRows` read both forms. For 100 000 rows × 10
  columns the engine answers in 18 ms instead of 124 ms and an element reads the answer in
  13 ms instead of 76 ms; compressed, both forms are about the same size.

### Changed

- **No configuration file and no binary in `opengrid-server`** ([#49](https://github.com/casoon/opengrid/issues/49)).
  Configuration is code: the builder (#45). `opengrid-server` no longer depends on a database
  driver, the local engine or `toml`. `LocalConnector` (with `from_csv`) moved to
  `opengrid-connector`; PostgreSQL stays a reference connector in
  `opengrid-datasource-postgres`. `examples/server` is a program around the library with the
  demo's sources (`demo`, `demo-postgres`) and the end-to-end suite's (`e2e`).

  **What breaks:** `opengrid-server <config.toml>` is gone, and with it `Config`,
  `Registry::build` and `opengrid_server::build`. Write the sources as code —
  [Connectors](https://casoon.github.io/opengrid/docs/guides/connectors/) shows how; `examples/server/src/main.rs` has the
  former demo configurations as functions.

- **The built-in providers answer bytes.** `createLocalProvider` and `createWorkerProvider`
  answer the binary form; `createRestProvider` and `createPivotProvider` ask the server
  for it and still take JSON from a server that answers JSON. A provider of your own may
  keep answering JSON.

**What breaks:** a page that calls a built-in provider's `execute` itself and parses the
answer as JSON now gets a `Uint8Array`. Call `Engine.execute` for JSON, or hand the
answer to the element or `exportRows`, which read both.

- **The engine no longer uses Apache Arrow** ([#37](https://github.com/casoon/opengrid/issues/37)).
  It keeps its data in `opengrid-columns` — typed columns of exactly the seven types of
  the query model — and `opengrid-engine` replaces `opengrid-arrow-engine`, in the browser
  and on the server. The engine module (`engine/opengrid_wasm_bg.wasm`) shrinks from
  335 KiB to 118 KiB brotli (1.94 MB → 0.34 MB raw). Every conformance case answers as
  before; an old-against-new differential test over random queries found no difference
  before the old engine was removed. In the browser, grouping and aggregating got about
  twice as fast and a sort window over sorted data too; a single-key sort is about 1.2×
  slower, everything else within ±12 %.

**What breaks** (Rust crates only; the npm package and its JavaScript API are
unchanged): the crate `opengrid-arrow-engine` is now `opengrid-engine`. `load_csv` and
`load_json` return one `Table` instead of `Vec<RecordBatch>`, `JsonOptions` and
`CsvOptions::batch_size` are gone, `LocalDataSource::new` takes the table and cannot
fail, and `execute::QueryResult` carries a `table`. `opengrid-types` has no `arrow`
feature any more.

## [0.3.0] - 2026-09-27

**Screen-reader pairings tested: none yet** — unchanged since 0.1.0
([issue #5](https://github.com/casoon/opengrid/issues/5)). **Browsers:** as in 0.1.0.

### Changed

- **The look of the design prototype is the default** ([#32](https://github.com/casoon/opengrid/issues/32)).
  A grid, table or pivot without page CSS looks like the prototype's *Base*: Geist,
  white surfaces, accent `#3d5fd6`, radius 12px.
- **`theme`** on all three elements picks a built-in look: `base` (default), `paper`,
  `violet`, `orange`, `dark`. `--og-*` properties set by the page still win. The adapters
  take `theme` as a prop. The fonts are named, not loaded.

- **The grid's parts look like the design prototype** ([#33](https://github.com/casoon/opengrid/issues/33)):
  the search field, the switches, the column list and the density (a segmented control) in
  one toolbar row; pill chips, the grouping chip inverted; small uppercase column headers;
  32px filter and facet fields.
- **"+ Filter" and "+ Group"** in the toolbar ([#34](https://github.com/casoon/opengrid/issues/34)),
  the prototype's two quick doors. *+ Filter* opens a non-modal dialog (column, condition,
  value) that writes the filter row's own entry; *+ Group* opens a menu of the groupable
  columns with the column menu's keys and adds a grouping level. New parts `add-filter`,
  `add-grouping`, `filter-dialog`, `grouping-menu`; nine text keys (`addFilter`,
  `addFilterTitle`, `filterColumnLabel`, `filterConditionLabel`, `filterValueLabel`,
  `cancel`, `apply`, `addGrouping`, `groupingFull`).
- **A footer**: the status line moved below the rows — the same live region, so the
  announcements are unchanged, but a screen reader reading through meets the count after the
  table. Beside it, where the queries ran and how many were asked for what is shown
  (`local · wasm · 2 queries`): providers carry an optional **`kind`** (`local`, `worker`,
  `remote`, `hybrid`; the built-in ones set it), and six new text keys (`sourceLocal`,
  `sourceWorker`, `sourceRemote`, `sourceHybrid`, `queriesOne`, `queriesOther`). New parts
  `footer` and `source`.

**What breaks:** the defaults were the system colours (`Canvas`, `CanvasText`,
`LinkText`) and followed the reader's light or dark mode. A page that relied on that sets
`theme="dark"` itself, or its own `--og-*` properties. Under `forced-colors` nothing
changes. A page that styled `::part(status)` as a line above the rows finds it in the
footer now.

## [0.2.0] - 2026-09-27

**Screen-reader pairings tested: none yet** — unchanged since 0.1.0
([issue #5](https://github.com/casoon/opengrid/issues/5)). **Browsers:** as in 0.1.0.

### Changed

- **One package instead of four** ([#27](https://github.com/casoon/opengrid/issues/27)).
  The React, Vue and Svelte components are subpaths of `@casoon/opengrid`:
  `@casoon/opengrid/react`, `@casoon/opengrid/vue`, `@casoon/opengrid/svelte`. `react`,
  `vue` and `svelte` are optional peer dependencies — a page without a framework installs
  none of them.

**What breaks:** `@casoon/opengrid-react`, `@casoon/opengrid-vue` and
`@casoon/opengrid-svelte` are gone (unpublished from npm within 72 hours of 0.1.0).
Replace the import — `from "@casoon/opengrid-react"` becomes
`from "@casoon/opengrid/react"` — and drop the package from `dependencies`. The
components, their props and their events are unchanged.

## [0.1.0] - 2026-09-26

The first release: `@casoon/opengrid`, `@casoon/opengrid-react`,
`@casoon/opengrid-vue`, `@casoon/opengrid-svelte` and the `opengrid-*` crates,
all at `0.1.0`. Nothing breaks — there was nothing before it.

**Screen-reader pairings tested: none yet.** Everything below is built and
tested — keyboard, focus, announcements, axe-core in every state — but no screen
reader has been run over it. The passes follow this release
([issue #5](https://github.com/casoon/opengrid/issues/5)). **Browsers:**
Chromium, Firefox and WebKit through the end-to-end suite (Firefox and WebKit at
a desktop viewport, `just e2e-browsers`); Safari itself, iOS and Edge not
tested.

### Added

- **One query model.** A JSON AST — filter, sort, group, aggregate, paging,
  projection — that a browser sends instead of SQL. Its semantics are pinned by
  a conformance suite of 53 query cases and 5 pivot cases covering NULL
  ordering, binary collation, exact decimals, non-finite floats and microsecond
  timestamps.
- **Three ways to run that model, proven to agree.** In the tab over Apache
  Arrow compiled to WebAssembly; on a server against PostgreSQL as one compiled
  statement; or split between the two, with a planner deciding from what the
  source declares it can do. All three answer every conformance case
  identically.
- **`<opengrid-table>`** — an ordinary semantic `<table>` for display, so
  copying, find-in-page and screen readers behave as they do anywhere else.
- **`<opengrid-grid>`** — the interactive element: keyboard navigation under the
  WAI-ARIA grid pattern, virtualized row recycling that keeps a ~40-row DOM
  window over 100,000 logical rows, a type-aware filter row, multi-column sort,
  row selection, cell editing, columns that move, resize and hide from the
  keyboard alone, and paging as an alternative to virtualization.
- **`<opengrid-pivot>`** — a pivot as a set of grouping sets plus a reshaping,
  which PostgreSQL folds into a single `GROUPING SETS` statement. Limits are
  errors with a sentence, never a silently truncated result.
- **`opengrid-server`** — the gateway: bearer tokens from configuration, a
  mandatory row filter derived from the token's context that a client cannot
  opt out of, an `allowed_fields` allowlist, and explicit CORS origins.
- **Derived columns**, computed from a date part (year, month) without an
  expression language.
- **Cell formatting** through `Intl` in the browser, kept strictly out of the
  query: sorting stays binary, decimals stay exact, dates are computed in UTC.
- **Overridable texts** via `set_texts`, with the language declared on the nodes
  carrying the component's own words and never on the page's data.
- **Theming** through eighteen `--og-*` custom properties and `::part`. The
  defaults are system colours, so an unthemed grid follows light and dark on its
  own; the focus ring, `forced-colors` and `prefers-reduced-motion` cannot be
  switched off. `density` sets row height, padding and font size in one step.
- **Configurable views.** The schema from the source is the truth;
  `set_columns` narrows it — width, alignment, emphasis, the aggregate a column
  shows, how it is offered as a facet — and refuses, in words, what the type
  contradicts. The reader's view (sort, filters, columns, density, grouping,
  facets) is one value: `get_view`, `set_view` and `opengrid-view-change`. A
  saved view is that value with a name on it, so naming and storing views stays
  with the page.
- **Grouping** by up to two columns, still virtualized, as a `treegrid` while
  grouped, with sums, averages, counts, minima, maxima or the range a group
  spans, and a grand total as the last row.
- **Search** that takes free text or a filter written out
  (`country = DE and amount ≥ 10`) as an ARIA combobox, and turns the latter
  into the filter row's own entries rather than a second kind of filter.
- **Facets** — lists, toggle buttons, ranges and periods — each counted
  without its own restriction, with the cost of the counting said.
- **A toolbar** with the active filters as chips, a **column menu** as a second
  way to sort, filter, aggregate, group and hide, a **selection column**, and an
  **empty state** that says why and offers a way out only where one exists.
- **The engine ships in `@casoon/opengrid`**, under `engine/` — `Engine` and
  `Planner`, imported as `@casoon/opengrid/engine/opengrid_wasm.js` to query
  in the tab. `createWorkerProvider()` defaults to it; `moduleUrl` and
  `wasmUrl` still pick another, and a production bundler needs `moduleUrl`
  and `workerUrl` passed (docs/guides/frameworks.md).
- **A frozen public API**, written down in `docs/api.md` and held by a test.
- **TypeScript declarations** (`loader.d.ts`) for everything in
  [docs/api.md](https://casoon.github.io/opengrid/docs/api/), resolved through the package's `exports`. The
  event `detail`s are typed on the element and on the document; a view, a
  column configuration or a text key the API does not take is a compile error.
- **`opengrid-export`** — a query result as CSV (RFC 4180, UTF-8 with a byte
  order mark, a guard against formula injection in text cells) or JSON rows,
  in the wire notation and piece by piece; the same code for the browser and
  the server. With NULL spelled `\N` and the guard off, an export reads back
  into opengrid unchanged — except a text that is `\N` itself, which comes
  back as NULL.
- **`get_query(host)`** hands out the query of the grid's current view —
  the filter row, the facets and the search and-ed together, the sort, the
  shown columns in their order — without a window: what a page exports is
  then what the reader sees, every match of it. Grouped, the group keys lead,
  NULL last said explicitly, and the rows come in the order the grid draws
  them. A grouped grid whose filter does not hold says so in its status line,
  as an ungrouped one does, instead of falling back to the filter row alone.
- **`exportRows(provider, query, options)`** — every match of a query, through
  any provider, fetched in pieces of `chunkSize` (10 000) and handed back as a
  `Blob` of CSV or JSON in the `opengrid-export` notation. The sort is made
  total by appending every selected column not yet in it, so a tie cannot
  repeat or drop a row between two pieces, even over PostgreSQL; within a tie
  the export follows the columns, not the grid. A source whose count changes
  during the export is detected and refused with an error, not exported.
  Progress after each piece, an
  `AbortSignal` that stops the request in flight, and `maxRows` (1 000 000) as
  an error with a sentence, never a truncated file. Providers take the signal
  as an optional third argument, `execute(query, mode, { signal })`; the REST,
  pivot and hybrid providers hand it to `fetch`. The prototype page exports its
  current view with it.
- **`POST /export/{source}`** on `opengrid-server` streams every row of a query
  as CSV or JSON, under the rules of `POST /query` — the token, `allowed_fields`,
  the tenant's `row_filter`, both validations — with its own bound,
  `max_export_rows` (1 000 000), instead of `max_limit`. More rows are a `413`
  before the first byte, counted in the same `REPEATABLE READ` snapshot a
  PostgreSQL cursor then reads; `timeout_ms` bounds the time to the first byte,
  each fetch, and the time a client may take to accept each piece. At most
  `max_concurrent_exports` run at once (half the smallest PostgreSQL pool by
  default; one more is a `503` with the error code `busy`, before any database
  work), and PostgreSQL's own
  `idle_in_transaction_session_timeout` backs both up. The body is a bounded
  channel, so a slow client slows the reading and a client that leaves or
  stalls ends the query; a failure midway — a panic included — breaks the
  connection off rather than ending a short file. `Content-Disposition` names
  the file after the source, `X-Total-Count` carries the row count. A million
  rows from PostgreSQL keep the server under 40 MiB (measured in
  [docs/guides/where-queries-run.mdx](https://casoon.github.io/opengrid/docs/guides/where-queries-run/)).
  `createRestProvider(...).export(query, options)` fetches it as a `Blob`, and
  `exportRows` uses a provider's `export` when there is one — one request
  instead of pieces, the same file. No request of the REST or pivot provider
  follows a redirect, so the token goes nowhere but the configured URL.
- **Errors a page can tell apart without reading the sentence.** A rejection
  of `createRestProvider` (`describe`, `execute`, `export`) and
  `createPivotProvider` carries the server's HTTP `status`, and the `code` and
  `path` of its error form, as fields on the `Error`; `exportRows`' own
  refusals carry a `code` — `too_many_rows`, `source_changed`,
  `module_not_loaded`. The message is what it was, and there is no error class:
  a page switches on `error.code`. The server's codes are the closed list of
  its error form `{ "error": { "code", "message", "path" } }` — part of the
  wire format — and `busy` (`503`, try again later) is kept apart from
  `limit_exceeded` (`413`, narrow the request). Typed as `CodedError` and
  `ErrorCode`, frozen with the rest of the API, and listed with their statuses
  in [docs/api.md → Errors](https://casoon.github.io/opengrid/docs/api/#errors).
- Under the formula guard, the CSV option `null` may not start like a formula
  (`=`, `+`, `-`, `@`, a tab): it is written into every empty cell unguarded.
  `exportRows`, `get_pivot` and the server refuse it with a sentence.
- Against PostgreSQL, a query with aggregates and no grouping reports
  `total_count` 1 — its one row — as the local engine does, instead of the
  number of rows it aggregated.
- **An export guide** ([docs/guides/export.md](https://casoon.github.io/opengrid/docs/guides/export/)): what an export
  holds and why raw values, the browser and the server path, a pivot as shown, the formula
  guard and when to switch it off, NULL in a CSV, reading an export back into opengrid, and
  the errors a page handles. The framework guide shows the export for each adapter.
- **`get_pivot(host, options)`** exports an `<opengrid-pivot>` as it is shown,
  as CSV: the row dimensions as columns, one header line naming each generated
  column by its value and measure (`2025 · total`), the subtotals and the grand
  total as rows with their labels, NULL and the empty group named as in the
  table — in the element's own texts. The element exports the answer it holds
  rather than asking again, so the file is the table on screen. In the crates:
  `opengrid_export::pivot_csv`, and `opengrid_pivot::pivot_from_json`, which
  reads the pivot wire form back and refuses one of the wrong shape.
- **`connect(host, options)`** supplies an element from one object — provider,
  texts, formats, presentation, choices, a controlled view and the three event
  callbacks — in the one order that asks the source once, after the module has
  loaded, and keeps it supplied: `update` writes only what changed, and writing
  back the view the grid just reported costs nothing. The seam for framework
  adapters, usable as it is from Angular, Lit or plain pages.
- **`@casoon/opengrid-react`** — `OpengridGrid`, `OpengridTable` and
  `OpengridPivot` for React 18 and 19: the attributes as props (rendered, so
  they are in the server HTML), everything else through `connect`, the view
  controlled (`view` + `onViewChange`) or not (`defaultView`), the element
  through `ref`, `"use client"` for Server Components. Tested in React 18
  and 19 under StrictMode; rendered on the server with React 19; the packed
  tarball checked in a scratch project (server rendering and types).
- **`@casoon/opengrid-vue`** — the same three components for Vue 3.3 and
  later: `v-model:view`, `@selection-change`, `@cell-change`, the other
  options as props. Under `<KeepAlive>` a grid comes back with its view and
  selection and asks nothing; taken out for good, it is collected. Rendered
  on the server, and its packed tarball checked like the React one.
- **`@casoon/opengrid-svelte`** — the three components for Svelte 5, shipped
  as `.svelte` sources: `bind:view`, `bind:element`, `onselectionchange`,
  `oncellchange`, the other options as props. Rendered on the server through
  Vite's SSR with the Svelte plugin, and its packed tarball checked like the
  others.
- **Elements that come and go.** A grid or table removed from the page is
  garbage-collected, and with it its rows and whatever the page handed only to
  it — the provider, a format function — even when those close over the
  element. A grid that is moved, or taken out and put back later (Vue's
  `<KeepAlive>`, a detached tab panel), keeps its view, selection, active cell
  and scroll position. It asks its source again only for rows it no longer
  holds: when its active cell had been scrolled out of the loaded window, it
  comes back at that cell, so `Tab` still finds the grid.

### Accessibility

- Every feature is keyboard-operable; nothing requires dragging (WCAG 2.5.7),
  and targets meet 2.5.8.
- One polite live region carries every state: loading, N matches, no matches,
  and an error that does **not** replace the grid.
- 880 end-to-end test runs in Chromium — most specs on both a desktop and a
  narrow viewport — and the same suite in Firefox (433) and WebKit (432) before a
  release, with
  axe-core in every state the components can be in — open menus, the facet
  sidebar and all five looks of the design prototype included — and a spec that
  records the status line's *successive* states, so an announcement made twice,
  never, or too early is a failing test.
- The language of every leaf node and every accessible name is checked in the
  real DOM: the component's own words carry its language, the page's column
  names and values never do.
- New texts or a new presentation rebuild the grid without taking the focus:
  the active cell gets it back only if the grid had it, so `set_texts` while a
  page loads — or from the page's own language switch — leaves the focus where
  the reader put it.
- Scroll areas are not tab stops in Firefox, which makes every scroller
  focusable: Tab meets the controls and the grid, never an unnamed box. A key
  pressed on the grid's scroll area after a click into empty space scrolls, and
  does nothing to a cell the reader cannot see.
- A filter or facet control reached by Tab is scrolled fully into view, also in
  the narrow layout.
- In WebKit the filter row's selects are drawn by the grid, so they meet the
  24 px target and follow the theme; under forced colours they fall back to the
  native control.
- **Not yet verified by a screen reader.** The passes follow the first release
  ([issue #5](https://github.com/casoon/opengrid/issues/5)); see `docs/releasing.md`.

### Known limitations

- No calculated fields beyond date parts.
- One column dimension per pivot; at most 256 generated columns and 2,000 rows.
- Paging and virtualization are mutually exclusive, and so are paging and
  grouping.
- At most two levels of grouping; while grouped, rows can be neither selected
  nor edited, because both are reported by position and a position would include
  the group headers.
- `<opengrid-pivot>` requires a server: the browser engine has no pivot export,
  so the element cannot run client-side.
- No CDN build, no documentation site beyond the project page. Adapters exist for
  React, Vue and Svelte; Angular uses a directive over `connect`, run in an
  Angular 22 example; the rest use `connect` directly
  ([docs/guides/frameworks.md](https://casoon.github.io/opengrid/docs/guides/frameworks/)). Hydration is tested
  in all three adapters; Vite's development server only checked by hand; not
  tested: React 18 rendering on the server, SvelteKit, Nuxt, Next.js and Astro
  as real applications. A Vite production build needs `loadOpengrid({ moduleUrl })`.

[Unreleased]: https://github.com/casoon/opengrid/compare/v0.20.2...HEAD
[0.20.2]: https://github.com/casoon/opengrid/compare/v0.20.1...v0.20.2
[0.20.1]: https://github.com/casoon/opengrid/compare/v0.20.0...v0.20.1
[0.20.0]: https://github.com/casoon/opengrid/compare/v0.19.0...v0.20.0
[0.19.0]: https://github.com/casoon/opengrid/compare/v0.18.1...v0.19.0
[0.18.1]: https://github.com/casoon/opengrid/compare/v0.18.0...v0.18.1
[0.18.0]: https://github.com/casoon/opengrid/compare/v0.17.0...v0.18.0
[0.17.0]: https://github.com/casoon/opengrid/compare/v0.16.0...v0.17.0
[0.16.0]: https://github.com/casoon/opengrid/compare/v0.15.0...v0.16.0
[0.15.0]: https://github.com/casoon/opengrid/compare/v0.14.0...v0.15.0
[0.14.0]: https://github.com/casoon/opengrid/compare/v0.13.0...v0.14.0
[0.13.0]: https://github.com/casoon/opengrid/compare/v0.12.0...v0.13.0
[0.13.0-mcp]: https://github.com/casoon/opengrid/releases/tag/opengrid-mcp-v0.13.0
[0.12.0]: https://github.com/casoon/opengrid/compare/v0.11.0...v0.12.0
[0.11.0]: https://github.com/casoon/opengrid/compare/v0.10.0...v0.11.0
[0.10.0]: https://github.com/casoon/opengrid/compare/v0.9.0...v0.10.0
[0.9.0]: https://github.com/casoon/opengrid/compare/v0.8.1...v0.9.0
[0.8.1]: https://github.com/casoon/opengrid/compare/v0.8.0...v0.8.1
[0.8.0]: https://github.com/casoon/opengrid/compare/v0.7.2...v0.8.0
[0.7.2]: https://github.com/casoon/opengrid/compare/v0.7.1...v0.7.2
[0.7.1]: https://github.com/casoon/opengrid/compare/v0.7.0...v0.7.1
[0.7.0]: https://github.com/casoon/opengrid/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/casoon/opengrid/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/casoon/opengrid/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/casoon/opengrid/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/casoon/opengrid/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/casoon/opengrid/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/casoon/opengrid/releases/tag/v0.1.0
