#!/bin/bash
set -euo pipefail
[[ "$PLATFORM_NAME" == iphoneos ]] || exit 0
out="$TARGET_BUILD_DIR/$FRAMEWORKS_FOLDER_PATH"
for framework in "$SRCROOT"/Frameworks/*.xcframework/ios-arm64/*.framework; do
  [[ -d "$framework" ]] || continue
  name=$(basename "$framework")
  mkdir -p "$out"
  ditto "$framework" "$out/$name"
  if [[ -n "${EXPANDED_CODE_SIGN_IDENTITY:-}" ]]; then
    codesign --force --sign "$EXPANDED_CODE_SIGN_IDENTITY" "$out/$name"
  fi
done
