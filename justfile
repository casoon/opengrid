# opengrid — Task-Runner (plan/spezifikation/14-entscheidungen.md E11)

set shell := ["bash", "-uc"]

# Panic locations are baked into a release binary as **absolute** paths, so an
# unremapped `.wasm` carries the build machine's home directory — the
# developer's username handed to everyone who installs the package, and useless
# to them. Measured before this existed: 27 such paths in the shipped module,
# 16 from the toolchain and 11 from the registry.
#
# `--remap-path-prefix` is the stable way; Cargo's `profile.trim-paths` is not
# stabilized in the pinned toolchain (checked 2026-09-20, Cargo 1.98). The
# prefixes are read from the environment, so this works on any machine.
# tests/e2e/packaged.spec.js fails if a path ever leaks again.
export REMAP := "--remap-path-prefix=" + env_var("HOME") + "/.cargo=/cargo --remap-path-prefix=" + env_var("HOME") + "/.rustup=/rustup --remap-path-prefix=" + justfile_directory() + "=/opengrid"

# Alles, was jede Session prüfen muss (plan/spezifikation/12-qualitaet.md §CI).
check:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets --all-features -- -D warnings
    cargo test --workspace --all-features

# Die Crates, die für wasm32-unknown-unknown gebaut werden.
WASM_CRATES := "-p opengrid-types -p opengrid-query -p opengrid-columns -p opengrid-engine -p opengrid-datasource -p opengrid-wasm -p opengrid-web-components -p opengrid-grid -p opengrid-export -p opengrid-xlsx -p opengrid-collation"

# Build aller wasm-fähigen Crates für wasm32-unknown-unknown.
wasm-check:
    cargo build --target wasm32-unknown-unknown {{WASM_CRATES}}
    # Clippy auch für das, was es nur auf wasm32 gibt: `just check` lintet nur das
    # Host-Target, und der DOM-Code der Elemente wird dort gar nicht gebaut (#346).
    cargo clippy --target wasm32-unknown-unknown {{WASM_CRATES}} -- -D warnings

# Quellcode formatieren.
fmt:
    cargo fmt --all

# Conformance-Suite und Demo-Query im echten Browser (E4): `wasm-bindgen-test-runner`
# treibt headless Chrome über `chromedriver`. Chrome ist Pflicht, also wird der
# Treiber explizit gewählt — sonst nimmt der Runner den vorinstallierten Safari
# (Risiko R7).
wasm-test:
    CHROMEDRIVER=chromedriver cargo test --target wasm32-unknown-unknown -p opengrid-wasm --test conformance_in_browser
    CHROMEDRIVER=chromedriver cargo test --target wasm32-unknown-unknown -p opengrid-web-components --test element

# Das XLSX-Modul (#332), das `exportRows(…, { format: "xlsx" })` bei Bedarf lädt:
# dieselbe Kette wie `wasm-build`. scripts/pack-npm.sh baut es nach
# packages/opengrid/xlsx/, das npm-Paket liefert es mit.
wasm-build-xlsx out="packages/opengrid/xlsx":
    RUSTFLAGS="$REMAP" cargo build --release --target wasm32-unknown-unknown -p opengrid-xlsx
    wasm-bindgen --target web --out-dir {{out}} --out-name opengrid_xlsx "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/opengrid_xlsx.wasm"
    wasm-opt -Oz --low-memory-unused -o {{out}}/opengrid_xlsx_bg.wasm {{out}}/opengrid_xlsx_bg.wasm

# Das Kollationsmodul (#391), das die Provider laden, wenn eine Query zum ersten
# Mal nach einer Locale sortiert: ICU4X mit seinen Daten, dieselbe Kette wie
# `wasm-build`. scripts/pack-npm.sh baut es nach packages/opengrid/collation/.
wasm-build-collation out="packages/opengrid/collation":
    RUSTFLAGS="$REMAP" cargo build --release --target wasm32-unknown-unknown -p opengrid-collation
    wasm-bindgen --target web --out-dir {{out}} --out-name opengrid_collation "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/opengrid_collation.wasm"
    wasm-opt -Oz --low-memory-unused -o {{out}}/opengrid_collation_bg.wasm {{out}}/opengrid_collation_bg.wasm

# WASM-Modul für die Demo bauen (plan/spezifikation/14-entscheidungen.md E4):
# cargo release -> wasm-bindgen --target web -> wasm-opt -Oz.
# Die Crate pinnt `wasm-bindgen` auf dieselbe Version wie diese CLI; eine
# abweichende CLI bricht mit einem Versionsfehler ab (Risiko R7).
# `${CARGO_TARGET_DIR:-target}` respektiert ein gesetztes Zielverzeichnis.
# `out` ist das Zielverzeichnis; scripts/pack-npm.sh baut dasselbe Modul nach
# packages/opengrid/engine/, das npm-Paket liefert es mit.
wasm-build out="examples/engine-demo/pkg":
    RUSTFLAGS="$REMAP" cargo build --release --target wasm32-unknown-unknown -p opengrid-wasm
    wasm-bindgen --target web --out-dir {{out}} --out-name opengrid_wasm "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/opengrid_wasm.wasm"
    wasm-opt -Oz --low-memory-unused -o {{out}}/opengrid_wasm_bg.wasm {{out}}/opengrid_wasm_bg.wasm

# Demo lokal ausliefern. Server-Wurzel ist das Repo, weil die Demo den
# Conformance-Datensatz lädt (crates/opengrid-conformance/data/).
serve-demo:
    python3 -m http.server 8080

# Browser-Modul der Custom Elements; loader.js erwartet es unter packages/opengrid/pkg/.
# Getrennt vom Engine-Demo-Modul (die Modultrennung `grid.wasm` macht Punkt 40).
wasm-build-components:
    RUSTFLAGS="$REMAP" cargo build --release --target wasm32-unknown-unknown -p opengrid-web-components
    wasm-bindgen --target web --out-dir packages/opengrid/pkg --out-name opengrid_web_components "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/opengrid_web_components.wasm"
    wasm-opt -Oz --low-memory-unused -o packages/opengrid/pkg/opengrid_web_components_bg.wasm packages/opengrid/pkg/opengrid_web_components_bg.wasm

# Die Elemente als JavaScript für MCP-Apps-Hosts (#140, E40): deren CSP erlaubt
# kein WebAssembly, also wird das Modul mit wasm2js übersetzt. wasm2js kennt nur
# die WASM-Grundfunktionen; die vorkompilierte std nutzt reference-types, darum
# nightly mit `-Zbuild-std` (gepinnt, E4). Ausgabe: packages/opengrid-mcp/build/.
NIGHTLY := "nightly-2026-06-02"
WASM2JS_FEATURES := "-C target-feature=-reference-types,-multivalue,-bulk-memory,-nontrapping-fptoint,-sign-ext"

mcp-elements:
    RUSTFLAGS="$REMAP {{WASM2JS_FEATURES}}" CARGO_TARGET_DIR=target/wasm2js cargo +{{NIGHTLY}} build -Zbuild-std=std,panic_abort --release --target wasm32-unknown-unknown -p opengrid-web-components
    wasm-bindgen --target bundler --out-dir packages/opengrid-mcp/build/elements --out-name opengrid_web_components target/wasm2js/wasm32-unknown-unknown/release/opengrid_web_components.wasm
    wasm-opt -Oz -o packages/opengrid-mcp/build/elements/opengrid_web_components_bg.wasm packages/opengrid-mcp/build/elements/opengrid_web_components_bg.wasm
    wasm2js -O2 -o packages/opengrid-mcp/build/elements/opengrid_web_components_bg.wasm.js packages/opengrid-mcp/build/elements/opengrid_web_components_bg.wasm
    node packages/opengrid-mcp/scripts/patch-glue.mjs packages/opengrid-mcp/build/elements
    pnpm --filter @casoon/opengrid-mcp run build

# Packt `@casoon/opengrid-mcp` wie ein Release nach target/npm-package/ und
# installiert das Tarball wie `npx`: Start über stdio, Tools, eine Quelle, die
# View (#140). Braucht `just mcp-elements` vorher.
package-mcp:
    bash scripts/pack-mcp.sh
    bash scripts/check-mcp-install.sh

# Die Tools des MCP-Servers (#140) über einen echten MCP-Client. Braucht das
# Engine-Modul unter packages/opengrid/engine (`just package`).
mcp-test:
    pnpm --filter @casoon/opengrid-mcp test

# Packt `@casoon/opengrid` wie ein Release und entpackt es nach
# target/npm-package/package (Punkt 40, E25). Baut das Element-Modul und das
# Engine-Modul (unter engine/) mit.
# tests/e2e/packaged.spec.js lädt genau daraus — nicht aus dem Repository.
package:
    bash scripts/pack-npm.sh

# Typen der öffentlichen API (Punkt 75): tests/types/api.ts gegen das Repository
# und gegen das gepackte Paket — dort über dessen `exports`, wie bei einem Nutzer.
# Dazu die Framework-Adapter (Punkte 77–79, #27, #510): ihre Typen im Beispiel, und die
# Unterpfade des gepackten Pakets in einem Wegwerf-Projekt, serverseitig gerendert
# und typgeprüft — und eine Installation ohne jedes Framework (optionale Peers).
# Braucht `just package` vorher; `just e2e` ruft es auf.
types:
    pnpm exec tsc -p tests/types
    bash scripts/typecheck-package.sh
    pnpm exec tsc -p examples/react
    pnpm exec tsc -p examples/vue
    pnpm exec tsc -p examples/svelte
    pnpm exec tsc -p examples/solid
    bash scripts/check-adapter-package.sh react
    bash scripts/check-adapter-package.sh vue
    bash scripts/check-adapter-package.sh svelte
    bash scripts/check-adapter-package.sh solid
    bash scripts/check-lowest-peers.sh react
    bash scripts/check-lowest-peers.sh vue
    bash scripts/check-lowest-peers.sh svelte
    bash scripts/check-lowest-peers.sh solid
    bash scripts/check-core-install.sh

# Größen der Elementmodule (beide Elemente, nur Grid, nur Pivot) und des Engine-Moduls — roh, gzip,
# brotli (Punkt 40) — und das Budget (Issue #69): `peakmark check` scheitert, wenn ein ausgeliefertes
# Modul über seine Grenze in peakmark.toml wächst; peakmark.baseline.json hält die zuletzt angenommenen Werte.
measure-modules:
    bash scripts/measure-modules.sh

# Woraus das Engine-Modul besteht, nach Crate (twiggy) — Issue #37, E34.
measure-engine:
    bash scripts/measure-engine.sh

# Alles, was die Playwright-Suite braucht, ohne sie zu starten: die Module, die
# MCP-Elemente, der Beispiel-Server und die Beispiele. `e2e`, `e2e-browsers` und
# der Baselines-Job der CI bauen darüber dasselbe — jeder für sich gepflegt, sind
# sie auseinandergelaufen (#343).
e2e-prepare: wasm-build-components wasm-build package mcp-elements
    # Die Dateien, aus denen /first-look/ der Projektseite lädt (site-assets.spec.js).
    node site/scripts/demo-assets.mjs
    # Die Hybrid-Specs (Punkt 28) fahren gegen einen echten opengrid-server, den
    # Playwright startet. Hier gebaut, damit dort nur noch gestartet wird — ein
    # Kaltbau innerhalb des webServer-Timeouts wäre ein Glücksspiel.
    cargo build -p opengrid-example-server
    pnpm install --frozen-lockfile
    pnpm --filter "./examples/*" build

# End-to-End- und A11y-Tests (Playwright + axe-core, plan/spezifikation/12-qualitaet.md §CI).
# Baut das Element-Modul und das Engine-Modul (die Fixture fährt die echte Engine),
# packt das npm-Paket (packaged.spec.js prüft das gepackte, nicht das Repository),
# installiert die gepinnte JS-Toolchain und fährt tests/e2e/.
e2e: e2e-prepare mcp-test
    just types
    pnpm exec playwright test --config tests/e2e/playwright.config.js

# Wie groß ein Pivot als native Tabelle flüssig gezeichnet wird (Punkt 108):
# Zeit bis zum ersten Bild, Neuzeichnen nach dem Sortieren, DOM-Größe — in
# Chromium und WebKit. Messwerte, kein Test; die Grenzen stehen in E39.
measure-pivot: wasm-build-components
    node scripts/measure-pivot.mjs

# Das Messwerkzeug bench/ (#421): dieselben Zeilen, dieselben Fragen, jedes Grid auf seiner eigenen
# Seite, im Browser gemessen — opengrid über Versionen und zum Vergleich andere MIT-Grids.
# Eigenes Paket mit eigenem Lockfile, nicht Teil eines Releases. Ergebnisse bleiben lokal
# (bench/results/, nicht eingecheckt). Beispiel: `just bench-grids --rows 100000 --runs 9 --throttle 4`
bench-grids *args:
    cd bench && pnpm install --frozen-lockfile && pnpm bench {{args}}

# Wie `bench-self`, aber mit dem Paket aus diesem Checkout statt der Version in bench/package.json
# (baut die Module vorher). Mit `--baseline bench/baselines/<Datei>.json` gegen gespeicherte Werte.
bench-local *args: bench-local-build
    cd bench && pnpm install --frozen-lockfile && BENCH_LOCAL=1 pnpm bench:self {{args}}

# Die Module, die `bench-local` misst; allein, damit bench.yml sie ohne CPU-Grenze baut.
bench-local-build: wasm-build-components
    just wasm-build packages/opengrid/engine
    just wasm-build-collation packages/opengrid/collation
    just wasm-build-xlsx packages/opengrid/xlsx

# Nur opengrid, ohne andere Grids; mit `--baseline results/<früher>.json` gegen eine frühere Version
# derselben Maschine (siehe bench/README.md).
bench-self *args:
    cd bench && pnpm install --frozen-lockfile && pnpm bench:self {{args}}

# Scroll-Frame, Filter und Strg+A des Grids über 100 000 Zeilen (#235): Zeit,
# DOM-Schreibzugriffe, Allokation — in Chromium und WebKit. Messwerte, kein Test.
measure-grid: wasm-build wasm-build-components
    node scripts/measure-grid.mjs

# Dieselbe Suite in Firefox und WebKit (Release-Checkliste, docs/releasing.md).
# Opt-in: `just e2e` und CI bleiben bei Chromium. Ohne Screenshot-Baselines —
# die gehören Chromium. Die Browser einmal holen:
# `pnpm exec playwright install firefox webkit`.
e2e-browsers: e2e-prepare
    OPENGRID_E2E_BROWSERS=1 pnpm exec playwright test --config tests/e2e/playwright.config.js --project firefox --project webkit

# Setzt die Release-Version an allen drei Stellen, die eine drucken: Cargo-
# Workspace, npm-Paket und der Kopf der Projektseite (Punkt 40). Sie sind
# einmal auseinandergelaufen, und die Seite zeigt ihre Version öffentlich.
# Beispiel: `just set-version 0.1.0`
set-version version:
    bash scripts/set-version.sh {{version}}

# Native criterion-Benchmarks der Engine (plan/spezifikation/12-qualitaet.md §Benchmarks).
bench-native:
    cargo bench -p opengrid-engine

# Dieselben Operationen im WASM-Build, headless Chrome wie `wasm-test` (E4).
bench-wasm:
    CHROMEDRIVER=chromedriver cargo bench --target wasm32-unknown-unknown -p opengrid-wasm --bench engine

# Beide Benchmark-Suiten nacheinander.
bench: bench-native bench-wasm
