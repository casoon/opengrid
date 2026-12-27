/** The provider that runs the engine in a module worker, and the change streams it forwards. Internal. */

import { columnLoader, createQueue, piecesOf, rowsJson, sizeOf, toTransferable } from "../pack.js";

/**
 * A provider that runs the engine inside a module worker.
 *
 * The provider is attached to a host with `set_provider`; the worker itself is
 * started lazily and only once. The returned object matches the local provider
 * shape, so the page code is the same for both paths.
 *
 * @param {object} [options]
 * @param {string} [options.moduleUrl] wasm-bindgen glue of the engine module;
 *   defaults to the packaged one under `engine/`, which `worker.js` imports
 *   itself. A string, not a `URL`: it travels to the worker by `postMessage`.
 * @param {string} [options.wasmUrl] explicit `.wasm` URL, if it is not next to the glue.
 * @param {URL|string} [options.workerUrl] the worker entry; defaults to the package's `worker.js`.
 * @returns {{load: Function, execute: Function, terminate: Function, worker?: Worker}}
 */
export function createWorkerProvider({
  moduleUrl,
  wasmUrl,
  workerUrl,
} = {}) {
  let worker;
  let ready;
  let nextId = 1;
  /** Pending replies by request id: id -> {resolve, reject}. */
  const pending = new Map();

  function onMessage(message) {
    const waiter = pending.get(message.id);
    if (!waiter) {
      return;
    }
    pending.delete(message.id);
    if (message.type === "error") {
      waiter.reject(new Error(message.message));
    } else if (message.type === "loaded") {
      waiter.resolve();
    } else {
      waiter.resolve(message.result);
    }
  }

  function request(message, transfer = []) {
    const id = nextId++;
    return new Promise((resolve, reject) => {
      pending.set(id, { resolve, reject });
      worker.postMessage({ ...message, id }, transfer);
    });
  }

  const watchers = createWatchers();
  const streamInTurn = createQueue();

  // Rows as packs of columns (issue #445): to the worker, which owns the engine.
  let started = Promise.resolve();
  const loadRowsAsColumns = columnLoader({
    all: async (name, schema, rows, pack) => {
      await started;
      return request({ type: "columns", name, schema, rows, pack }, [pack]);
    },
    begin: async (name, schema, rows) => {
      await started;
      return request({ type: "columns_begin", name, schema, rows });
    },
    push: (pack) => request({ type: "columns_chunk", pack }, [pack]),
    end: () => request({ type: "columns_end" }),
    abort: async () => {
      await started;
      return request({ type: "columns_abort" });
    },
  });

  function start() {
    if (!worker) {
      // Written out in full: the `new Worker(new URL(…, import.meta.url), …)` form
      // is what bundlers recognise and bundle.
      worker = workerUrl
        ? new Worker(workerUrl, { type: "module" })
        : new Worker(new URL("../../worker.js", import.meta.url), { type: "module" });
      const own = worker;
      own.onmessage = ({ data }) => onMessage(data);
      ready = request({ type: "init", moduleUrl, wasmUrl });
      // A worker file that is not there or that the page's CSP blocks answers
      // nothing: the event is all there is, and it seldom says more than that.
      own.onerror = (event) => {
        const reason = event.message ? `: ${event.message}` : "";
        stop(own, new Error(`the engine worker did not start${reason}`));
      };
      ready.then(
        () => {
          own.onerror = null;
        },
        (error) => stop(own, error),
      );
    }
    return ready;
  }

  /** Ends `own`, if it is still the worker, and rejects what waits for it: the next call starts a new one. */
  function stop(own, error) {
    if (!own || own !== worker) {
      return;
    }
    own.terminate();
    worker = undefined;
    ready = undefined;
    for (const waiter of pending.values()) {
      waiter.reject(error);
    }
    pending.clear();
  }

  return {
    /** Where the queries run; the grid names it in its footer (issue #33). */
    kind: "worker",
    /** Loads CSV bytes against a schema, starting the worker on first use. */
    async load(name, bytes, schema) {
      await start();
      const buffer = toTransferable(bytes);
      await request({ type: "load", name, bytes: buffer, schema }, [buffer]);
      watchers.loaded(name);
    },

    /**
     * Loads a CSV file piece by piece (issue #427): a `File`/`Blob`, a
     * `ReadableStream` of bytes or an async iterable of them. Only a piece and
     * the columns are in the engine's memory, not the whole file as well. A
     * name already loaded is replaced, all or nothing; a file that cannot be
     * read leaves the old source and rejects with the line.
     */
    async loadStream(name, source, schema, options = {}) {
      await start();
      await streamInTurn(async () => {
        await request({ type: "load_begin", name, schema, size: sizeOf(source) });
        try {
          for await (const buffer of piecesOf(source, options.chunkSize)) {
            await request({ type: "load_chunk", bytes: buffer }, [buffer]);
          }
          await request({ type: "load_end" });
        } catch (error) {
          await request({ type: "load_abort" });
          throw error;
        }
      });
      watchers.loaded(name);
    },

    /**
     * Loads rows the page already holds — an array of objects keyed by field
     * name (or that array as JSON text) — against a schema (issue #182). A
     * name already loaded is replaced, all or nothing.
     */
    async loadRows(name, rows, schema) {
      // The worker starts while the rows are made into columns, which is most of the wait.
      started = start();
      if (!(await loadRowsAsColumns(name, rows, schema))) {
        await started;
        await request({ type: "rows", name, rows: rowsJson(rows), schema });
      }
      watchers.loaded(name);
    },

    /** Called by `set_provider`: the grids to tell when a source is replaced. */
    watch(host) {
      watchers.watch(host);
    },

    /** Runs a query JSON and resolves with the result in the binary form. */
    async execute(queryJson) {
      await start();
      return request({ type: "query", query: queryJson });
    },

    /**
     * Frees the source `name` (issue #459); resolves with whether there was
     * one. The worker's memory does not shrink, but the next load takes the
     * room the table had. A grid on the name answers its next query with an
     * unknown source.
     */
    async unload(name) {
      await start();
      return request({ type: "unload", name });
    },

    /**
     * What the source `name` is (issue #528): `{ name, schema }`, the schema as the
     * source has it, with the `from` of a derived field — a result never says. A
     * grid asks it once per `datasource`. Rejects for a source that is not loaded.
     */
    async describe(name) {
      await start();
      return { name, schema: JSON.parse(await request({ type: "describe", name })) };
    },

    /**
     * What the engine in the worker holds (issue #70): its WASM memory and,
     * per source, rows, columns and bytes.
     */
    async stats() {
      await start();
      return { kind: "worker", ...JSON.parse(await request({ type: "stats" })) };
    },

    /** Runs a pivot JSON and resolves with the pivot in the binary form (issue #28). */
    async pivot(pivotJson) {
      await start();
      return request({ type: "pivot", pivot: pivotJson });
    },

    /** Stops the worker and rejects everything still in flight. */
    terminate() {
      stop(worker, new Error("worker terminated"));
    },

    get worker() {
      return worker;
    },
  };
}

/**
 * The grids on an engine provider's sources (issue #182).
 *
 * `watch(host)` is called by `set_provider`; the host is held weakly, so a
 * removed grid is still collected. Loading a source — under a new
 * name or over a loaded one, which replaces it — tells every watching grid on
 * that name with an `opengrid-source-replaced` event — it re-runs its query and
 * keeps its view.
 */
export function createWatchers() {
  const hosts = new Set();
  return {
    watch(host) {
      for (const ref of hosts) {
        if (ref.deref() === host) {
          return;
        }
      }
      hosts.add(new WeakRef(host));
    },
    /**
     * Tells the grids on `name` that it was loaded. A first load counts too: the
     * engine may hold the source from before this provider (a grid that asked
     * early shows its error until the rows arrive).
     */
    loaded(name) {
      for (const ref of [...hosts]) {
        const host = ref.deref();
        if (!host) {
          hosts.delete(ref);
        } else if (host.getAttribute("datasource") === name) {
          host.dispatchEvent(new CustomEvent("opengrid-source-replaced", { detail: { name } }));
        }
      }
    },
  };
}

/**
 * The grids a REST provider's source is shown in, and the server's stream that
 * says it changed (issue #328): `GET /watch/{source}` with the token — fetch,
 * not `EventSource`, which cannot send a header. The grid is told with a
 * cancelable `opengrid-source-changed` on its element and decides what the
 * reader sees; nothing is queried here. A cut stream is taken up again after
 * the server's `retry` (at most 30 s, longer after each failure); an answer of
 * 4xx ends it, since asking again would not change it.
 */
export function createChangeStream(endpoint, token) {
  const hosts = new Set();
  let controller = null;
  let closed = false;

  const alive = () => {
    for (const ref of [...hosts]) {
      if (!ref.deref()) {
        hosts.delete(ref);
      }
    }
    return [...hosts].map((ref) => ref.deref());
  };

  const tell = (name) => {
    for (const host of alive()) {
      host.dispatchEvent(
        new CustomEvent("opengrid-source-changed", { detail: { name }, cancelable: true }),
      );
    }
  };

  async function run() {
    let wait = 5000;
    let failures = 0;
    while (!closed && alive().length > 0) {
      controller = new AbortController();
      try {
        const response = await fetch(endpoint, {
          headers: { Accept: "text/event-stream", ...(token ? { Authorization: `Bearer ${token}` } : {}) },
          signal: controller.signal,
          redirect: "error",
        });
        if (response.status >= 400 && response.status < 500) {
          return;
        }
        if (!response.ok || !response.body) {
          throw new Error(`status ${response.status}`);
        }
        failures = 0;
        const reader = response.body.pipeThrough(new TextDecoderStream()).getReader();
        let buffer = "";
        for (;;) {
          const { value, done } = await reader.read();
          if (done) {
            break;
          }
          buffer += value;
          let end;
          while ((end = buffer.indexOf("\n\n")) >= 0) {
            const block = buffer.slice(0, end);
            buffer = buffer.slice(end + 2);
            const lines = block.split("\n");
            const retry = lines.find((line) => line.startsWith("retry:"));
            if (retry) {
              wait = Number(retry.slice(6)) || wait;
            }
            if (lines.includes("event: changed")) {
              const data = lines.find((line) => line.startsWith("data:"));
              let name;
              try {
                name = JSON.parse(data.slice(5)).source;
              } catch {
                name = undefined;
              }
              tell(name);
            }
          }
        }
      } catch {
        if (closed) {
          return;
        }
        failures += 1;
      }
      await new Promise((resolve) => setTimeout(resolve, Math.min(30000, wait * 2 ** Math.min(failures, 3))));
    }
    controller = null;
  }

  return {
    watch(host) {
      for (const ref of hosts) {
        if (ref.deref() === host) {
          return;
        }
      }
      hosts.add(new WeakRef(host));
      if (!controller && !closed) {
        controller = new AbortController();
        run();
      }
    },
    close() {
      closed = true;
      controller?.abort();
    },
  };
}
