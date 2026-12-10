#!/usr/bin/env bash
# Sets the release version in every place that prints one.
#
# They drifted once already: the npm package said 0.1.0 while the crates and the
# project page said 0.0.0, and the page prints its version in the header, so the
# disagreement was public. One command for every file, no hunting.
#
# Usage: bash scripts/set-version.sh 0.1.0
set -euo pipefail

cd "$(dirname "$0")/.."
version="${1:?usage: set-version.sh <x.y.z>}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]] || {
    echo "not a semver version: $version" >&2
    exit 1
}

# Cargo workspace: the first `version = "..."` under [workspace.package].
perl -0pi -e "s/(\[workspace\.package\]\nversion = \")[^\"]+(\")/\${1}$version\${2}/" Cargo.toml
# The internal crates, which crates.io wants versioned beside their path (#241).
perl -pi -e "s/(path = \"crates\/opengrid-[a-z-]+\", version = \")[^\"]+(\")/\${1}$version\${2}/" Cargo.toml
# A crate that names a sibling by path in its own manifest (`opengrid-serve`, #486).
perl -pi -e "s/(path = \"\.\.\/opengrid-[a-z-]+\", version = \")[^\"]+(\")/\${1}$version\${2}/" crates/*/Cargo.toml
# The README's `[dependencies]` example names the minor ("0.14"), which is what
# a program writes in its Cargo.toml — for a prerelease the whole version, since
# cargo matches a prerelease only when the requirement names one ("1.0" does not
# select 1.0.0-rc.1).
case "$version" in
    *-*) minor="$version" ;;
    *) minor="$(echo "$version" | sed -E 's/^([0-9]+\.[0-9]+).*/\1/')" ;;
esac
perl -pi -e "s/^(opengrid-[a-z-]+ = \")[0-9]+\.[0-9]+(\.[0-9]+-[0-9A-Za-z.-]+)?(\")/\${1}$minor\${3}/" README.md
# The npm package; the framework adapters are its subpaths (#27).
perl -0pi -e "s/(\"version\": \")[^\"]+(\")/\${1}$version\${2}/" packages/opengrid/package.json
# The MCP server (#140) carries the same number.
perl -0pi -e "s/(\"version\": \")[^\"]+(\")/\${1}$version\${2}/" packages/opengrid-mcp/package.json
# The project page's header badge.
perl -0pi -e "s/(version: ')[^']+(')/\${1}$version\${2}/" site/astro.config.mjs

echo "set to $version:"
grep -m1 -A1 '^\[workspace.package\]' Cargo.toml | tail -1
grep -c "path = \"crates/opengrid-.*version = \"$version\"" Cargo.toml | sed "s/$/ internal crate dependencies at $version/"
grep -c "^opengrid-[a-z-]* = \"$minor\"" README.md | sed "s/$/ README dependency lines at $minor/"
grep -m1 '"version"' packages/opengrid/package.json
grep -m1 '"version"' packages/opengrid-mcp/package.json
grep -m1 "version: '" site/astro.config.mjs

# Cargo.lock carries the workspace members' versions too.
cargo metadata --format-version 1 >/dev/null 2>&1 || true
echo
echo "Now: update CHANGELOG.md (move Unreleased under [$version]) and run the"
echo "checklist in docs/releasing.md."
