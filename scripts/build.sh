#!/bin/sh
# Builds sample apps to give away, without this computer's paths in them.
# scripts/build.sh [app ...]    With no names it builds them all. TARGET=x86_64-pc-windows-gnu builds for Windows.
set -eu

cd "$(dirname "$0")/.."
. scripts/remap.sh
cd examples
[ $# -gt 0 ] || set -- animator contacts disk-space kitchen-sink screenshot svg-editor
made=target/shared/${TARGET:+$TARGET/}release
end=
case ${TARGET:-} in *windows*) end=.exe ;; esac
for app in "$@"; do
    cargo build --locked --release --target-dir target/shared ${TARGET:+--target "$TARGET"} --package "$app"
    ../scripts/check-private.sh "$made/$app$end"
    echo "examples/$made/$app$end"
done
