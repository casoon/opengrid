// Rows as objects, `{ column: value }` in the wire notation — the shape
// `@casoon/chartlet-mcp` reads (#140, point 11).

/**
 * JSON as `JSON.parse` reads it, except that an integer a JavaScript number
 * cannot hold — an `int64` beyond 2^53 — is its digits, as a string (#706).
 * An engine without the source text of a number (an older browser) rounds it.
 */
export function parseExact(json) {
  return JSON.parse(json, (_key, value, context) =>
    typeof value === "number" && !Number.isSafeInteger(value) && /^-?\d+$/.test(context?.source ?? "")
      ? context.source
      : value,
  );
}

/**
 * A query with such digits written as the numbers they are, for
 * `JSON.stringify`: the wire takes no string for a number.
 */
export function exactQuery(query, fields) {
  const numeric = new Set(
    fields.filter(({ type }) => ["int64", "float64", "list<int64>"].includes(type)).map(({ name }) => name),
  );
  const number = (value) =>
    typeof value === "string" && /^-?(0|[1-9]\d*)$/.test(value) ? JSON.rawJSON(value) : value;
  return withFilter(query, ({ field, value }) =>
    !numeric.has(field) ? value : Array.isArray(value) ? value.map(number) : number(value),
  );
}

/**
 * The query the grid reports with the digits of its view: `get_query` is an
 * object of the page, whose large integers are rounded, and the view's filters
 * are the texts the reader typed.
 */
export function restoreDigits(query, view) {
  const typed = Array.isArray(view?.filters) ? view.filters : [];
  return withFilter(query, ({ field, op, value }) => {
    if (typeof value !== "number" || Number.isSafeInteger(value)) return value;
    const entry = typed.find(
      (one) =>
        one.column === field && one.op === op && /^\s*-?\d+\s*$/.test(one.value) && Number(one.value) === value,
    );
    return entry ? entry.value.trim() : value;
  });
}

/** `query` with every condition's value replaced by what `change` makes of the condition. */
function withFilter(query, change) {
  const walk = (node) => {
    if (Array.isArray(node)) return node.map(walk);
    if (!node || typeof node !== "object") return node;
    if (typeof node.field === "string" && "value" in node) return { ...node, value: change(node) };
    return Object.fromEntries(Object.entries(node).map(([key, child]) => [key, walk(child)]));
  };
  return query.filter ? { ...query, filter: walk(query.filter) } : query;
}

/** The rows of a result in the wire JSON, as objects; an `int64` beyond 2^53 is a string. */
export function rowsOf(resultJson) {
  const result = JSON.parse(resultJson);
  const exact = parseExact(resultJson);
  const rows = [];
  for (let index = 0; index < result.row_count; index += 1) {
    const row = {};
    for (const [at, column] of result.columns.entries()) {
      const integers = column.type === "int64" || column.type === "list<int64>";
      row[column.name] = (integers ? exact.columns[at] : column).values[index];
    }
    rows.push(row);
  }
  return rows;
}

/** Ascending positions as `[offset, limit]` runs — one query per run. */
export function runsOf(positions) {
  const runs = [];
  for (const position of positions) {
    const last = runs.at(-1);
    if (last && last[0] + last[1] === position) {
      last[1] += 1;
    } else {
      runs.push([position, 1]);
    }
  }
  return runs;
}
