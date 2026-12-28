#!/bin/sh
# Xcode runs this before it links the application.
set -eu
case "$PLATFORM_NAME" in
    iphonesimulator) target=aarch64-apple-ios-sim ;;
    *) target=aarch64-apple-ios ;;
esac
case "$CONFIGURATION" in
    Release) profile=release ;;
    *) profile=dev ;;
esac
cd "$PROJECT_DIR/.."
# Xcode's own settings would have what Cargo runs on the Mac made for the phone.
env -i HOME="$HOME" PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin" \
    IPHONEOS_DEPLOYMENT_TARGET="$IPHONEOS_DEPLOYMENT_TARGET" \
    cargo rustc --lib --crate-type staticlib --profile "$profile" --target "$target" --target-dir target/phone
[ "$profile" = dev ] && folder=debug || folder=release
mkdir -p "$BUILT_PRODUCTS_DIR"
cp "target/phone/$target/$folder/libkitchen_sink.a" "$BUILT_PRODUCTS_DIR/libguipui_app.a"
