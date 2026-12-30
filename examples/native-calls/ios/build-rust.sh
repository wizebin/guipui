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
[ "$profile" = dev ] && folder=debug || folder=release
needs="$PWD/target/phone/$target/$folder/guipui_app.links"
mkdir -p "$(dirname "$needs")"
# Xcode's own settings would have what Cargo runs on the Mac made for the phone.
env -i HOME="$HOME" PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin" \
    IPHONEOS_DEPLOYMENT_TARGET="$IPHONEOS_DEPLOYMENT_TARGET" \
    cargo rustc --lib --crate-type staticlib --profile "$profile" --target "$target" --target-dir target/phone \
    -- --print native-static-libs="$needs"
mkdir -p "$BUILT_PRODUCTS_DIR"
# What the Rust uses of the system, which `App.xcconfig` has linked too.
cp "$needs" "$BUILT_PRODUCTS_DIR/guipui_app.links"
cp "target/phone/$target/$folder/libnative_calls.a" "$BUILT_PRODUCTS_DIR/libguipui_app.a"
# Files that go along with it, which `guipui_window::shipped` finds.
if [ -d shipped ]; then
    into="$TARGET_BUILD_DIR/$UNLOCALIZED_RESOURCES_FOLDER_PATH"
    mkdir -p "$into"
    rsync -aL --delete shipped "$into"
fi
