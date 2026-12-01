/**
 * Reading a schema from rows, and what a schema suggests for the columns. Internal: the
 * package exports `inferSchema` and `suggestColumns` from `loader.js`.
 */

import { coded } from "./errors.js";

// ---------------------------------------------------------------------------------------------
// From plain rows to a table (issue #460)
//
// The engine never guesses a type; the package may, for a page that has `[{…}, {…}]` and no
// schema. What it guesses is an ordinary schema JSON, handed back to the caller, so the guess is
// visible, can be saved, and can be passed to `loadRows` unchanged.
// ---------------------------------------------------------------------------------------------

const DATE_TEXT = /^(\d{4})-(\d{2})-(\d{2})$/;

/** A `YYYY-MM-DD` that is a day of the calendar: `2026-02-30` is text, not a date. */
function isDateText(text) {
  const parts = DATE_TEXT.exec(text);
  if (!parts) {
    return false;
  }
  const [year, month, day] = [Number(parts[1]), Number(parts[2]) - 1, Number(parts[3])];
  const date = new Date(0);
  date.setUTCFullYear(year, month, day);
  return date.getUTCFullYear() === year && date.getUTCMonth() === month && date.getUTCDate() === day;
}

/** What a value is, in the words of a refusal. */
function shapeOf(value) {
  if (Array.isArray(value)) {
    return "a list";
  }
  return { bigint: "a bigint", object: "an object" }[typeof value] ?? `a ${typeof value}`;
}

function refuseField(row, name, why) {
  throw coded("cannot_infer", `inferSchema: row ${row}, field ${name}: ${why}; give a schema`);
}

/**
 * The schema JSON of `rows`, read from every row: a boolean is `bool`; a number `int64` when every
 * value of the field is an integer, else `float64`; a string `date` when every value is a
 * `YYYY-MM-DD` day, else `utf8`; a field that is `null` or missing in a row is nullable. The
 * fields are in the order they first appear.
 *
 * It refuses — an `Error` with `code: "cannot_infer"`, naming row and field — what it cannot type without
 * guessing: values of two kinds in one field, an integer beyond 2^53, a number that is not finite,
 * a bigint, an object or a list, a field with no value in any row. A field with fractions becomes
 * `float64` and is named in a warning: money wants a `decimal` in a schema of its own.
 *
 * @param {Record<string, unknown>[]} rows
 * @returns {string} the schema JSON `loadRows` takes.
 */
export function inferSchema(rows) {
  if (!Array.isArray(rows) || rows.length === 0) {
    throw coded("cannot_infer", "inferSchema: no rows to read the types from; give a schema");
  }
  /** Per field, in order: the kind of its values, where it was seen first, and what it held. */
  const fields = new Map();
  rows.forEach((row, index) => {
    if (row === null || typeof row !== "object" || Object.getPrototypeOf(row) !== Object.prototype) {
      throw coded("cannot_infer", `inferSchema: row ${index} is ${row === null ? "null" : shapeOf(row)}, not an object of fields`);
    }
    for (const [name, value] of Object.entries(row)) {
      let field = fields.get(name);
      if (!field) {
        field = { kind: null, row: index, values: 0, fraction: false, dates: true };
        fields.set(name, field);
      }
      if (value === null || value === undefined) {
        continue;
      }
      let kind;
      if (typeof value === "boolean") {
        kind = "bool";
      } else if (typeof value === "number") {
        if (!Number.isFinite(value)) {
          refuseField(index, name, `${value} is not a finite number`);
        }
        if (Number.isInteger(value) && !Number.isSafeInteger(value)) {
          refuseField(index, name, `${value} is beyond 2^53 and not exact in JavaScript`);
        }
        kind = "number";
        field.fraction ||= !Number.isInteger(value);
      } else if (typeof value === "string") {
        kind = "string";
        field.dates &&= isDateText(value);
      } else {
        refuseField(index, name, `${shapeOf(value)} cannot be typed`);
      }
      if (field.kind === null) {
        field.kind = kind;
        field.row = index;
      } else if (field.kind !== kind) {
        refuseField(index, name, `a ${kind} where row ${field.row} has a ${field.kind}`);
      }
      field.values += 1;
    }
  });
  const schema = [];
  for (const [name, field] of fields) {
    if (field.kind === null) {
      throw coded("cannot_infer", `inferSchema: field ${name} is null or missing in every row; give a schema`);
    }
    const type = {
      bool: "bool",
      number: field.fraction ? "float64" : "int64",
      string: field.dates ? "date" : "utf8",
    }[field.kind];
    if (field.fraction) {
      console.warn(
        `[opengrid] inferSchema: field ${name} has fractions and becomes float64. ` +
          "For money, give it a decimal in a schema: " +
          `{ "name": "${name}", "type": { "decimal": { "precision": 12, "scale": 2 } } }`,
      );
    }
    schema.push({ name, type, nullable: field.values < rows.length });
  }
  return JSON.stringify({ fields: schema });
}

/** Up to this many distinct values a column is offered as a list facet. */
const FACET_LIST_MAX = 12;

/**
 * What the schema suggests for how the columns look, as the two objects a page hands to
 * `set_columns` and `set_formats` — a plain function, so the page can log the result, change it and
 * pass it on; the grid guesses nothing of its own. The rules, field by field:
 *
 * - the `rowKey` field: read-only, monospaced, muted and narrow; nothing else;
 * - an integer or a decimal: aligned at the end and summed in groups; a float: aligned at the end;
 * - a date: a `date` format, in the locale of the page;
 * - a text or an integer with at most 12 distinct values — `distinct` says how many each field has,
 *   the function never counts — a `list` facet.
 *
 * A field no rule fits is left out. It throws a plain `Error` for what is wrong with the call: a
 * schema that is not the JSON text of `{ fields }`, a `rowKey` or a `distinct` name the schema does
 * not have, a count that is not a whole number.
 *
 * @param {string} schema the schema JSON, as `inferSchema` writes it and `loadRows` takes it.
 * @param {{ rowKey?: string, distinct?: Record<string, number> }} [options]
 * @returns {{ columns: Record<string, object>, formats: Record<string, object> }}
 */
export function suggestColumns(schema, options = {}) {
  let fields;
  try {
    fields = JSON.parse(schema)?.fields;
  } catch {
    fields = undefined;
  }
  if (!Array.isArray(fields)) {
    throw new Error("suggestColumns: the schema is not the JSON text of { fields: [...] }");
  }
  const { rowKey, distinct = {} } = options;
  const names = new Set(fields.map((field) => field?.name));
  if (rowKey !== undefined && !names.has(rowKey)) {
    throw new Error(`suggestColumns: rowKey ${rowKey} is not a field of the schema`);
  }
  for (const [name, count] of Object.entries(distinct)) {
    if (!names.has(name)) {
      throw new Error(`suggestColumns: distinct names ${name}, which is not a field of the schema`);
    }
    if (!Number.isInteger(count) || count < 0) {
      throw new Error(`suggestColumns: distinct ${name} is ${count}, not a count of values`);
    }
  }
  const columns = {};
  const formats = {};
  for (const { name, type } of fields) {
    const few = distinct[name] <= FACET_LIST_MAX; // false where no count was handed in
    if (name === rowKey) {
      columns[name] = { readonly: true, mono: true, muted: true, width: 96 };
    } else if (type === "int64" || type?.decimal) {
      columns[name] = { align: "end", aggregate: "sum", ...(few && type === "int64" ? { facet: "list" } : {}) };
    } else if (type === "float64") {
      columns[name] = { align: "end" };
    } else if (type === "date") {
      formats[name] = { kind: "date" };
    } else if (type === "utf8" && few) {
      columns[name] = { facet: "list" };
    }
  }
  return { columns, formats };
}
