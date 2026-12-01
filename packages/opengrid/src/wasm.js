/**
 * Booting the WASM module: loading it, registering the elements, the DOM stand-in for
 * when it cannot load, and the collator a sort by a locale fetches. Internal: the package
 * exports `loadOpengrid` from `loader.js`.
 */

import { coded } from "./errors.js";
// The packaged glue (its path is fixed by the package), imported statically: a bundler
// follows the import, and the `new URL("…_bg.wasm", import.meta.url)` inside the
// glue, so the `.wasm` ends up in its output. `moduleUrl` replaces it.
import * as packaged from "../pkg/opengrid_web_components.js";

/** Set once the first `loadOpengrid` call has run. */
let loading;

/**
 * Loads the WASM module and registers the elements.
 *
 * @param {object} [options]
 * @param {URL|string} [options.moduleUrl] wasm-bindgen glue module (`--target web`).
 * @param {string} [options.wasmUrl] explicit `.wasm` URL, if it is not next to the glue.
 * @returns {Promise<{fallback: boolean, module?: object}>} whether the DOM fallback was
 *   installed, and the loaded WASM module so a page can call its exports —
 *   `set_provider` and `set_texts` (call it first: it rebuilds the component).
 */
export function loadOpengrid(options = {}) {
  if (!loading) {
    loading = start(options);
  }
  return loading;
}

async function start({ moduleUrl, wasmUrl } = {}) {
  try {
    const module = moduleUrl ? await import(/* @vite-ignore */ moduleUrl) : packaged;
    // wasm-bindgen `--target web` exports the initialiser as the default.
    await module.default(wasmUrl);
    module.register();
    return { fallback: false, module };
  } catch (error) {
    console.warn("[opengrid] WASM unavailable, falling back to the DOM renderer", error);
    installFallback();
    return { fallback: true };
  }
}

/**
 * Defines the elements in plain DOM, mirroring the Rust skeleton: an open
 * shadow root, a native `<table>` with a `<caption>`, and `label` -> `aria-label`.
 *
 * A page that wrote its data as a table inside the element (issue #84) keeps
 * showing it when the module cannot load, which is when it is needed most: the
 * stand-in then renders only a `<slot>`. Without such content it renders the
 * skeleton, as before. Never both — as the slot's default content the skeleton
 * still counted as a second table in WebKit's accessibility tree.
 *
 * Not exported: `loadOpengrid` installs it when the module fails to load, and a
 * page that reaches for it directly is asking for the broken state on purpose
 * (an export is a promise).
 *
 * @param {string} [name] the element to define.
 */
function installFallback(name = "opengrid-table") {
  if (customElements.get(name)) {
    return;
  }

  class OpengridTableFallback extends HTMLElement {
    static get observedAttributes() {
      return ["label"];
    }

    connectedCallback() {
      if (this.shadowRoot) {
        return;
      }
      const root = this.attachShadow({ mode: "open" });
      if (this.firstElementChild) {
        root.append(document.createElement("slot"));
        return;
      }
      const table = document.createElement("table");
      const caption = document.createElement("caption");
      table.append(caption);
      root.append(table);
      this.#applyLabel();
    }

    attributeChangedCallback() {
      if (this.shadowRoot) {
        this.#applyLabel();
      }
    }

    #applyLabel() {
      const table = this.shadowRoot.querySelector("table");
      if (!table) {
        return;
      }
      const caption = this.shadowRoot.querySelector("caption");
      const label = this.getAttribute("label");
      if (label) {
        table.setAttribute("aria-label", label);
      } else {
        table.removeAttribute("aria-label");
      }
      caption.textContent = label ?? "";
    }
  }

  customElements.define(name, OpengridTableFallback);
}

// The collator of the engine (rule S4a): `collation.js` and the module behind it are fetched
// by the first query that names a locale, and never otherwise — so a page that serves the
// package's files itself and leaves them out loses locale sorts, not the grid. The same test
// is in `worker.js`; the two must agree.
const NAMES_A_LOCALE = /"collation"\s*:\s*"(?!binary")/;
/** The engines and planners that were given their collator. */
const withCollation = new WeakSet();

async function giveCollation(engine) {
  let collation;
  try {
    collation = await import("../collation.js");
  } catch (error) {
    throw coded(
      "module_not_loaded",
      `a sort by a locale needs collation.js, and it did not load (${error?.message ?? error})`,
    );
  }
  await collation.giveCollator(engine);
  withCollation.add(engine);
}

/**
 * Runs `run`, the answer itself — or, for a query that names a locale and an engine that has
 * no collator yet, a promise of it once the collation module is loaded.
 */
export function withCollator(engine, json, run) {
  if (withCollation.has(engine) || !NAMES_A_LOCALE.test(json)) {
    return run();
  }
  return giveCollation(engine).then(run);
}
