// Integers beyond 2^53 stay exact on their way through JavaScript, and the
// changes of a session are made one after the other (#706).
import { test } from "node:test";
import assert from "node:assert/strict";
import { createServer as createHttpServer } from "node:http";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { openClient } from "./serve.mjs";

const EVEN = "9007199254740992";
const ODD = "9007199254740993";
// What JavaScript makes of ODD: the row beside it.
const ROUNDED = Number(ODD);

/** A client on two rows whose ids differ past 2^53, and an open session. */
async function opened(t) {
  const directory = mkdtempSync(join(tmpdir(), "opengrid-mcp-"));
  t.after(() => rmSync(directory, { recursive: true }));
  const csv = join(directory, "ids.csv");
  const schema = join(directory, "ids.schema.json");
  writeFileSync(csv, `id,share,code\n${EVEN},1.5,${EVEN}\n${ODD},100000000000000000000,${ODD}\n`);
  writeFileSync(
    schema,
    JSON.stringify({
      fields: [
        { name: "id", type: "int64", nullable: false },
        { name: "share", type: "float64", nullable: false },
        { name: "code", type: "utf8", nullable: false },
      ],
    }),
  );
  const client = await openClient({ sources: { ids: { csv, schema } } });
  const call = async (name, args) => {
    const result = await client.callTool({ name, arguments: args });
    assert.notEqual(result.isError, true, JSON.stringify(result));
    return result;
  };
  const { sessionId } = (await call("opengrid_open", { source: "ids" })).structuredContent;
  return { call, sessionId };
}

test("a filter on a large integer finds its row, and the selection answers its digits", async (t) => {
  const { call, sessionId } = await opened(t);
  const view = { filters: [{ column: "id", op: "eq", value: ODD }] };
  assert.equal((await call("opengrid_set_view", { sessionId, view })).structuredContent.total, 1);

  await call("opengrid_sync", { sessionId, revision: 2, change: { selected: [0] } });
  const { rows } = (await call("opengrid_selection", { sessionId })).structuredContent;
  // A float of the same size stays a number, and a text a text.
  assert.deepEqual(rows, [{ id: ODD, share: 1e20, code: ODD }]);
});

test("the grid's own query keeps the digits", async (t) => {
  const { call, sessionId } = await opened(t);
  const filter = (field, value) => ({ field, op: "eq", value });
  const ask = async (condition) => {
    const query = { source: "ids", select: ["code"], filter: { and: [condition] } };
    return JSON.parse((await call("opengrid_query", { sessionId, query })).content[0].text).columns[0].values;
  };
  assert.deepEqual(await ask(filter("id", ODD)), [ODD]);
  assert.deepEqual(await ask(filter("share", "100000000000000000000")), [ODD]);
  assert.deepEqual(await ask(filter("code", ODD)), [ODD], "digits in a text column stay a text");

  // `get_query` is an object of the page: its integer is rounded, the view's text is not.
  const change = {
    view: { filters: [{ column: "id", op: "eq", value: ODD }] },
    query: {
      source: "ids",
      select: ["id"],
      filter: { and: [filter("id", ROUNDED)] },
      sort: [{ field: "id", direction: "asc" }],
    },
    selected: [0],
  };
  await call("opengrid_sync", { sessionId, revision: 1, change });
  assert.deepEqual((await call("opengrid_selection", { sessionId })).structuredContent.rows, [{ id: ODD }]);
});

/** A stand-in server that holds the counts of `id = 1` until they are let go. */
async function slowSource(t) {
  let arrived;
  const held = { release: undefined, arrived: new Promise((done) => (arrived = done)) };
  const gate = new Promise((done) => (held.release = done));
  const server = createHttpServer(async (request, response) => {
    response.setHeader("Content-Type", "application/json");
    if (request.method === "GET") {
      response.end(JSON.stringify({ schema: { fields: [{ name: "id", type: "int64", nullable: false }] } }));
      return;
    }
    let body = "";
    for await (const piece of request) body += piece;
    if (/"value":1\b/.test(body)) {
      arrived();
      await gate;
    }
    response.end(JSON.stringify({ columns: [], row_count: 0, total_count: 7 }));
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  t.after(() => server.close());
  const client = await openClient({
    sources: { remote: { server: { url: `http://127.0.0.1:${server.address().port}` } } },
  });
  const call = async (name, args) => (await client.callTool({ name, arguments: args })).structuredContent;
  const { sessionId } = await call("opengrid_open", { source: "remote" });
  return { call, sessionId, held };
}

/** The reader's filter `id = value`, as the grid reports it. */
const readerFilter = (value) => ({
  view: { filters: [{ column: "id", op: "eq", value: String(value) }] },
  query: { source: "remote", select: ["id"], filter: { field: "id", op: "eq", value } },
});

test("a view the model sets during a slow count is not overwritten", async (t) => {
  const { call, sessionId, held } = await slowSource(t);
  const reader = call("opengrid_sync", { sessionId, revision: 1, change: readerFilter(1) });
  await held.arrived;
  const view = { sort: [{ field: "id", direction: "desc" }] };
  const model = call("opengrid_set_view", { sessionId, view });
  // Long enough for a model's view that does not wait to be applied first.
  await Promise.race([model, delay(100)]);
  held.release();
  await Promise.all([reader, model]);
  assert.deepEqual((await call("opengrid_describe", { sessionId })).view, view);
});

test("of two changes of the reader the later one stays", async (t) => {
  const { call, sessionId, held } = await slowSource(t);
  const first = call("opengrid_sync", { sessionId, revision: 1, change: readerFilter(1) });
  await held.arrived;
  const second = call("opengrid_sync", { sessionId, revision: 1, change: readerFilter(2) });
  await Promise.race([second, delay(100)]);
  held.release();
  await Promise.all([first, second]);
  assert.deepEqual((await call("opengrid_describe", { sessionId })).view, readerFilter(2).view);
});

test("a selection is read under the query it was made on", async (t) => {
  const { call, sessionId } = await opened(t);
  const query = { source: "ids", select: ["id"], sort: [{ field: "id", direction: "desc" }] };
  await call("opengrid_sync", { sessionId, revision: 1, change: { selected: [0], query } });
  assert.deepEqual((await call("opengrid_selection", { sessionId })).structuredContent.rows, [{ id: ODD }]);
});
