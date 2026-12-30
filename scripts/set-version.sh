#!/bin/sh
# Changes the version of guipui, everywhere it's written down.
# scripts/set-version.sh 0.2.0
set -eu

cd "$(dirname "$0")/.."
version=${1:?say which version, such as 0.2.0}
echo "$version" | grep -Eqx '[0-9]+\.[0-9]+\.[0-9]+' || { echo "$version isn't a version such as 0.2.0"; exit 1; }

change() {
    sed "$1" "$2" > "$2.new"
    cat "$2.new" > "$2"
    rm "$2.new"
}

for manifest in Cargo.toml bevy/Cargo.toml examples/Cargo.toml; do
    change "s/^version = \".*\"\$/version = \"$version\"/" "$manifest"
done
for page in README.md docs/guide.md docs/mac.md docs/mobile.md; do
    change "s/tag = \"v[0-9.]*\"/tag = \"v$version\"/; s/--tag v[0-9.]*/--tag v$version/" "$page"
done
for own in $(git ls-files '*/Guipui.swift' '*/Guipui.kt'); do
    change "s/^\(private .* version = \)\".*\"\$/\1\"$version\"/; s/^\(private const val VERSION = \)\".*\"\$/\1\"$version\"/" "$own"
done
cargo update --workspace
(cd bevy && cargo update --workspace)
(cd examples && cargo update --workspace)
echo "Commit it, then: git tag v$version && git push origin main v$version"
