#!/bin/sh
# Builds sample apps for Linux in Docker, for this computer's own kind of processor.
# scripts/build-linux.sh [app ...]    With no names it builds them all, into examples/target/linux/release.
set -eu

cd "$(dirname "$0")/.."

# An old Ubuntu, because a program runs only on a glibc as new as the one it was built with.
docker build --tag guipui-linux - <<'DOCKERFILE'
FROM ubuntu:22.04
RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential ca-certificates curl pkg-config libasound2-dev libudev-dev libx11-dev libxkbcommon-dev \
    libwayland-dev libxcursor-dev libxrandr-dev libxi-dev
ENV CARGO_HOME=/cargo RUSTUP_HOME=/rustup PATH=/cargo/bin:$PATH
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
DOCKERFILE

if [ $# -eq 0 ]; then
    set -- animator contacts disk-space kitchen-sink screenshot svg-editor
fi
for app in "$@"; do
    set -- "$@" --package "$app"
    shift
done

# More jobs than this can use up the memory Docker is given.
docker run --rm \
    --volume "$PWD:/guipui" \
    --volume guipui-linux-registry:/cargo/registry \
    --workdir /guipui/examples \
    --env CARGO_TARGET_DIR=/guipui/examples/target/linux \
    --env CARGO_BUILD_JOBS="${JOBS:-8}" \
    guipui-linux cargo build --locked --release "$@"

while [ $# -gt 0 ]; do
    scripts/check-private.sh "examples/target/linux/release/$2"
    shift 2
done
