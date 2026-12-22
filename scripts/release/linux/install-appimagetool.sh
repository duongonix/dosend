#!/usr/bin/env bash
set -euo pipefail
case "$1" in
  x64) arch=x86_64; digest=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
    runtime_digest=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d;;
  arm64) arch=aarch64; digest=f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158
    runtime_digest=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444;;
  *) exit 1;;
esac
tool="$RUNNER_TEMP/appimagetool"
curl -fL --retry 3 "https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-$arch.AppImage" -o "$tool"
echo "$digest  $tool" | sha256sum --check
chmod +x "$tool"
runtime="$RUNNER_TEMP/appimage-runtime"
curl -fL --retry 3 "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-$arch" -o "$runtime"
echo "$runtime_digest  $runtime" | sha256sum --check
echo "NSH_APPIMAGETOOL=$tool" >> "$GITHUB_ENV"
echo "APPIMAGETOOL_RUNTIME_FILE=$runtime" >> "$GITHUB_ENV"
echo "APPIMAGE_EXTRACT_AND_RUN=1" >> "$GITHUB_ENV"
