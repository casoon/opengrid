# Releasing opengrid

What a release of `@casoon/opengrid` — one npm package, with the framework adapters as its
subpaths `/react`, `/vue`, `/svelte` and `/solid` — and of the `opengrid-*` crates on crates.io
consists of, in the order it happens.

Most of this is one command. The steps that are **not** a command are marked 👤 — they
need a person, a real browser and, for the accessibility run, real assistive technology.
A release that skips them is not a release; it is a publish.

## What 0.x promises

The public API is frozen (the element names, their attributes, their events, their
`::part` names, their custom properties, their text keys, the module functions, the
exports of `loader.js`, the REST provider's methods, and the fields and codes of an
error) and `docs/api.md` is its written form. Tests keep the
two honest with each other, and with `loader.d.ts`: a frozen name missing from the
documentation or the declarations fails, and so does a documented
part the element does not write.

While the version is **0.x**:

- **A minor bump (`0.1` → `0.2`) may break the API.** Read the changelog before upgrading.
- **A patch bump (`0.1.0` → `0.1.1`) may not.** It fixes behaviour, never renames anything.
- The npm package and the Rust crates carry the **same version** and are bumped together,
  even when only one of them changed. One number, one release. The adapters are part of the
  package, so an adapter and the element module it was tested with always come out together.

1.0 is the point at which a minor bump stops being allowed to break anything. Its candidate,
`1.0.0-rc.1`, is out; what has to be true before `1.0.0` is tagged is the list in
[issue #669](https://github.com/casoon/opengrid/issues/669).

## Before the release

- [ ] `just check` — fmt, clippy with `-D warnings`, the whole test suite
- [ ] `just wasm-check` — every wasm-capable crate builds for `wasm32-unknown-unknown`
- [ ] `cargo publish --workspace --dry-run --locked` — the crates pack and build from their
      packages ([Rust crates](#rust-crates)); a published crate version cannot be replaced
- [ ] `just e2e` — Playwright and axe-core, including `packaged.spec.js`, which loads the
      **packed** package rather than the repository; it also builds the React, Vue, Svelte and Solid
      examples, runs their specs, and runs `just types`, which checks the declarations, puts
      each packed adapter subpath into a scratch project to render and type-check it there,
      and installs the tarball into a project without any framework
- [ ] `cargo check -p opengrid-web-components --no-default-features --features grid`, and
      the same with `--features pivot` — E25 keeps both as a way out, so both must build
- [ ] `just measure-modules` — passes its budget (`scripts/module-budget.txt`: a module
      over its bound fails the run; a raised bound carries its reason). If a number moved
      noticeably against the last release, say so in the changelog: shipping grid and
      pivot as one module (E25) was decided on those numbers
      (a push to a `release/*` branch runs it in CI: workflow `Budgets`, the table is in the job summary)

### 👤 The parts no command covers

These scale with the version. Demanding the full matrix of a `0.1.0` would mean
demanding a QA lab of a project that has one developer, and the honest outcome of that
is not a careful release — it is no release, or a quiet exception. So the bar is
staged, and what was **not** tested is named in the release notes either way.

#### For any `0.x`

- [ ] **Name the gaps.** Until the screen-reader passes are done
      ([issue #5](https://github.com/casoon/opengrid/issues/5)), the release notes say
      "Not yet verified by a screen reader" — plainly, in the first lines, not in a
      footnote. Once a pass is done, every pairing that was not tested goes in by name:
      "Tested with VoiceOver on Safari; NVDA, JAWS and TalkBack untested" is a useful
      sentence. Silence is not.
- [ ] **Two engines beyond Chromium**: `just e2e-browsers` runs the whole e2e suite in
      Playwright's Firefox and WebKit (once: `pnpm exec playwright install firefox
      webkit`), one desktop-sized project per engine. The same on Linux, by hand:
      `gh workflow run ci.yml -f browsers=true` — the way when an engine does not
      start locally (Playwright's Firefox did not on macOS 27 for 0.11.0). `just e2e`
      and CI on PRs stay Chromium-only. What it does not cover:
      - **No narrow viewport.** The 480px project stays Chromium-only; tests that
        set their own size (400% zoom, the narrow filter row) still run everywhere.
      - **No screenshots.** The baselines are Chromium's; the other engines skip
        `phase-f-baselines.spec.js` and every `toHaveScreenshot`, so how the grid
        *looks* there is only checked by the layout assertions (sizes, overlap,
        reflow) — look at it once in each.
      - **WebKit is not Safari.** Playwright's WebKit is the engine, built by
        Playwright, headless — not Safari's shell, its settings or its release
        cadence, and not iOS. Safari proper is still a by-hand check.
      - **Edge is Chromium** and is covered by the default run as far as the engine
        goes; nothing Edge adds on top is tested.
      - Forcing a garbage collection exists only in Chromium, so the tests that
        prove a removed grid is collected run there alone; and WebKit matches
        `forced-colors` under emulation without forcing a colour, so the forced
        palette is checked in Chromium and Firefox only.
- [ ] **The screenshot baselines.** `tests/e2e/__screenshots__` is committed, once per
      platform. If a visible control changed, regenerate the darwin ones with
      `pnpm run e2e:update` and the Linux ones by running the CI workflow by hand
      (`gh workflow run ci.yml`; its `baselines` job uploads them as an artifact), and
      **look at the diff** of both — a baseline accepted without looking is a test that
      has stopped testing.

#### When the screen-reader passes are done

The passes come after the first release, by decision: how the components look and what
they do come first ([issue #5](https://github.com/casoon/opengrid/issues/5)). When a pass
is done, the next release carries it:

- [ ] **One pairing, in depth.** Every scenario of the protocol in issue #5 on a screen
      reader you actually have — the elements as such, and the configurable views
      (grouping and its change of role, the column menu, the search combobox, facets,
      chips, the language of mixed names). Several depend on `:focus` and cannot be
      driven from the console — every scenario that opens a menu, for one — they need
      a real keyboard.
      On macOS, `node scripts/vo-log.mjs --protocol <protocol file> --grid-version <x.y.z>`
      steps through the scenarios and logs what VoiceOver says (its AppleScript
      `last phrase`, polled) into a Markdown report; the verdict of each scenario is
      still typed by the person, and the helper does not replace the pass. Setup: VoiceOver
      Utility → General → "Allow VoiceOver to be controlled with AppleScript", and the
      terminal allowed under Privacy & Security → Accessibility. `--only S1,S5` picks scenarios.

#### Additionally for `1.0`

The exit criteria are those of [issue #669](https://github.com/casoon/opengrid/issues/669);
the ones that need a person:

- [ ] **One full screen-reader pairing**, as above: no blocking barrier left, and the
      conformance report published. The other pairings — NVDA with Firefox and with Chrome,
      JAWS with Chrome, VoiceOver with Safari on macOS and on iOS, TalkBack with Chrome on
      Android — stay a documented gap: each one not tested is named in the release notes.
- [ ] **Safari and Firefox by hand**, beside `just e2e-browsers`.
- [ ] **Real devices**: scrolling and flinging on a phone
      ([issue #526](https://github.com/casoon/opengrid/issues/526)), editing and the menus on
      a touch device.

#### What is automated, so you do not have to listen for it

`tests/e2e/announcements.spec.js` records the status line's **successive** states and
pins the sequence, which catches the three mechanical failures — a thing said twice, a
thing never said, a thing said too early and swallowed by the next result. It found one
the first time it ran: turning a page announced nothing, because the row count is the
same on every page.

What it cannot do is hear. Whether the live region interrupts or queues, whether the
wording is comprehensible, whether the whole thing is usable rather than merely
conformant — that is what the run is for, and why it is a judgement rather than an
inventory.

## The release

- [ ] `just set-version <version>` — sets the version in every place that prints
      one: the Cargo workspace (and the versions of its internal crate dependencies), the npm package and the project page's header badge.
      They drifted once, and the page shows its version publicly, so this is one
      command rather than three files to remember. Between releases all of them keep the last released version.
- [ ] Move the `Unreleased` section of [CHANGELOG.md](../CHANGELOG.md) under the new
      version with today's date, and say plainly what breaks if this is a minor
      bump — plus which screen-reader pairings were tested and which were not, or,
      before the passes, that none was.
- [ ] `just package` — builds the modules, stages the licences and the readme, packs and
      unpacks the tarball into `target/npm-package/`
- [ ] Read the `package/` directory there and check that it holds what it should, and
      nothing more — the adapters under `react/`, `vue/`, `svelte/` and `solid/` included. CI does
      this on every push (`publish-dry-run`), but read it anyway before the one push that is
      real. This local pack is for **reading**, not for publishing: it was built with this
      machine's `wasm-opt`, and `just package` warns when that is not the binaryen CI pins.
- [ ] Commit the version and the changelog, merge to `main`, and wait for its CI run.
- [ ] `pnpm release` — checks the release commit and sets the tag. It refuses unless
      `main` is clean and at `origin/main`, that commit has a successful CI run, the tag
      does not exist yet and the tarball CI built (the `npm-packages` artifact of its
      `publish-dry-run` job, packed with the pinned toolchain) carries the version; then
      it shows what will happen and asks you to type the version. It then tags the
      commit and pushes the tag. `pnpm release --dry-run` does every check and
      `npm publish --dry-run`, and sets no tag.
- [ ] Approve **Publish to npm** in the run of the Release workflow the tag started
      (environment `npm`). The workflow publishes **the tarballs from the CI run of the
      release commit**, never a rebuild, through npm Trusted Publishing: no token, and the
      packages carry provenance. A prerelease (`1.0.0-rc.1`) goes out under the dist-tag
      `next`, so `npm install @casoon/opengrid` keeps the last release, and its GitHub
      release is marked as a prerelease. The CI artifacts expire after 90 days: a tag set on a commit older than that fails the publish, correctly but surprisingly — release from a recent commit. Interrupted halfway, run the job again: what is on npm is
      skipped.

### `@casoon/opengrid-mcp`

The MCP server ([#140](https://github.com/casoon/opengrid/issues/140)) carries the same
version and comes out with every release: `just set-version` sets it, `publish-dry-run`
packs it beside the grid (`just mcp-elements`, then `just package-mcp`, which installs the
tarball as `npx` would and asks it over stdio), and the release workflow publishes it after
`@casoon/opengrid`. `pnpm release --mcp` tags it alone, under the tag
`opengrid-mcp-vX.Y.Z`, for a version whose `@casoon/opengrid` is on npm already — the way
its first release, 0.13.0, went out. Whether a host renders its view is not covered by a
command; say in the changelog whether one was tried.

### Rust crates

Seventeen crates go to [crates.io](https://crates.io) with every release, at the version of
the npm package: `opengrid-json`, `-types`, `-query`, `-columns`, `-datasource`, `-planner`,
`-engine`, `-pivot`, `-grid`, `-export`, `-connector`, `-connector-sqlite`, `-connector-mysql`,
`-connector-postgres`, `-server`, `-sql` and `-serve`. Not published, by `publish = false`: `opengrid-wasm`
and `opengrid-web-components` (they only make sense inside the npm package),
`opengrid-conformance`, `xtask` and `examples/server`. `cargo publish --workspace` skips those.

- **Versions.** Every internal dependency of a published crate is declared once, with `path`
  and `version`, under `[workspace.dependencies]` in the root `Cargo.toml`; `just set-version`
  moves those numbers with the rest. Dev-dependencies stay `path` only: cargo drops them from
  the package, which is why the unpublished `opengrid-conformance` and `xtask` can stay so.
- **The semver promise.** A crate version cannot be replaced or deleted, only yanked
  (`cargo yank --version X opengrid-<crate>`, which stops new dependents and breaks nobody).
  So the dry run is read before the tag is set, not after. While the version is 0.x, a minor
  bump may break the Rust API as well.
- **Dry run.** `cargo publish --workspace --dry-run --locked` packs every crate and builds it
  from its package, in dependency order, against the packages before it. CI runs it on every
  push (`check`). Read a failure as: "missing field" is metadata in the crate's `Cargo.toml`;
  "can't find crate" or an unresolved import is a file that is not in the package (look at
  `cargo package -p <crate> --list`); a version error is a `path` dependency without
  `version`.
- **The release.** The `publish-crates` job of the Release workflow runs on every `v*` tag
  (not on `opengrid-mcp-v*`), beside `publish-npm`. It needs a successful CI run of the
  commit, waits for approval in the environment `crates-io` and gets a token that lives for
  the run from crates.io Trusted Publishing (`rust-lang/crates-io-auth-action`), so no token
  is stored. It publishes the crates not yet on crates.io at the tag's version, in
  dependency order; interrupted halfway, run the job again. Approve **Publish to crates.io**
  next to the npm one.

#### Once, before the first release with crates

These are the owner's steps; the workflow cannot do them.

1. **GitHub:** create the environment `crates-io` (Settings → Environments) with a required
   reviewer, like `npm`.
2. **Names:** the first fourteen `opengrid-*` names were free on crates.io on 2026-11-09 and
   `opengrid-sql` and `opengrid-serve` on 2026-11-18, `opengrid-connector-mysql` on 2026-11-19 (the API answered 404 for each). Names are taken by the first publish, so check again just before.
3. **The first publish needs a token.** crates.io lets you register a Trusted Publisher only
   for a crate that exists; as far as could be checked (the RFC and third-party reports, not
   the crates.io documentation itself), there is no "pending" trusted publisher for a new
   crate as there is on PyPI — look at a crate's Settings on crates.io once, in case that
   changed. So the first version goes out by hand, once: create a granular API token on
   crates.io (scopes `publish-new` and `publish-update`, crate pattern `opengrid-*`, expiry
   one day), then from the tagged release commit on a clean `main`:
   `CARGO_REGISTRY_TOKEN=… cargo publish --workspace --locked`. Revoke the token afterwards;
   do not approve `publish-crates` for that tag (it would fail without a Trusted Publisher,
   or skip, since every crate is on crates.io by then). crates.io limits how fast *new*
   crates can be created (a burst, then one every few minutes); fourteen at once may hit
   it. `cargo publish` then stops with the error; wait, and publish the rest with
   `cargo publish --locked -p <crate> -p <crate> …` (an existing version is an error, so
   name only the missing ones), or ask the crates.io team for a higher limit beforehand.
4. **Then, for each of the seventeen crates:** crates.io → the crate → Settings → Trusted
   Publishing → add: repository owner `casoon`, repository `opengrid`, workflow
   `release.yml`, environment `crates-io`. From the next release on the workflow does it.
   Optionally tick "Require trusted publishing" on each crate afterwards.

Checking the workflow itself before the real release is not possible without a release: it
runs on tags only, like `publish-npm`. What is checked beforehand is everything it runs
except the token and the upload — the dry run above and the selection of the crates
(`cargo metadata --no-deps --format-version 1 | jq -r '.packages[] | select(.publish != [])
| .name'` lists the seventeen).

## After

- [ ] Install the published package into an empty project and load a page from it — and
      into a project of one framework, importing its subpath. The packaged tests prove the tarballs
      are complete; only an install proves the registry has them.

## Not part of a release

A CDN build. It does not exist, and inventing one during a release is how a release goes
wrong.
