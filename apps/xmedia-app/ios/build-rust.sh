#!/bin/bash
set -euo pipefail
cd "$SRCROOT/.."
export PATH="$HOME/.cargo/bin:$PATH"
out="$PROJECT_TEMP_DIR/rust"
mkdir -p "$out"
libs=()
for arch in $ARCHS; do
  case "$PLATFORM_NAME-$arch" in
    iphoneos-arm64) target=aarch64-apple-ios ;;
    iphonesimulator-arm64) target=aarch64-apple-ios-sim ;;
    iphonesimulator-x86_64) target=x86_64-apple-ios ;;
    *) echo "Unsupported iOS architecture $arch" >&2; exit 1 ;;
  esac
  BINDGEN_EXTRA_CLANG_ARGS="-isysroot $SDKROOT" cargo rustc --lib --crate-type staticlib --release --locked --target "$target" --target-dir target
  libs+=("target/$target/release/libxmedia_app_lib.a")
done
xcrun lipo -create "${libs[@]}" -output "$out/libxmedia_app_lib.a"
