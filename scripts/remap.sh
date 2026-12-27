# To be sourced from the root of the repo: leaves this computer's own paths out of what's built.
# The last one that fits a path is used.
sysroot=$(rustc --print sysroot)
export CARGO_ENCODED_RUSTFLAGS="$(printf '%s\037' \
    "--remap-path-prefix=$HOME=/home" \
    "--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo" \
    "--remap-path-prefix=$sysroot=/rust")--remap-path-prefix=$PWD=/guipui"
