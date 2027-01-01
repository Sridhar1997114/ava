#!/usr/bin/env bash
set -euo pipefail

# Build AVA v2 for macOS (Apple Silicon arm64 & Intel x86_64):
#   arm64:
#     dist/macos/AVA-v2.0-macOS-Lite.dmg          (~17 MB; downloads Parakeet v3 INT8 on first open)
#     dist/macos/AVA-v2.0-macOS-Offline.dmg       (~690 MB; Parakeet v3 INT8 pre-bundled offline)
#   x86_64 (Intel Macs, e.g. 2017 MacBook Air on macOS 12 Monterey+):
#     dist/macos/AVA-v2.0-macOS-Intel-Lite.dmg    (~8 MB; downloads compact ~60 MB local Whisper EN engine on first open)
#     dist/macos/AVA-v2.0-macOS-Intel-Offline.dmg (~68 MB; compact local Whisper EN engine pre-bundled offline)

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
V3_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
ROOT_DIR="$(cd "$V3_DIR/.." && pwd)"
DIST_DIR="$V3_DIR/dist/macos"
PAR_DIR="$V3_DIR/assets/parakeet-tdt-0.6b-v3-int8"
WHISPER_DIR="$V3_DIR/assets/whisper"
WHISPER_MODEL="ggml-base.en-q5_1.bin"
WHISPER_URL="https://huggingface.co/ggerganov/whisper.cpp/resolve/main/${WHISPER_MODEL}"
ORT_DYLIB="$V3_DIR/assets/ort/libonnxruntime.dylib"
ORT_VERSION="${ORT_VERSION:-1.32.0}"
ARCH="${TARGET_ARCH:-$(uname -m)}"

# Ensure compatibility back to macOS 12 Monterey (2017 MacBook Air, etc.)
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-12.0}"
export CMAKE_OSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET}"
export CMAKE_OSX_ARCHITECTURES="${ARCH}"

mkdir -p "$DIST_DIR" "$V3_DIR/assets/ort" "$WHISPER_DIR"

echo "[1/5] Building ava release binary for macOS (${ARCH}, min macOS ${MACOSX_DEPLOYMENT_TARGET})..."
cd "$V3_DIR"
if [ -n "${CARGO_TARGET:-}" ]; then
  cargo build --release --target "$CARGO_TARGET" --bin ava
  BIN_PATH="$V3_DIR/target/$CARGO_TARGET/release/ava"
else
  cargo build --release --bin ava
  BIN_PATH="$V3_DIR/target/release/ava"
fi
if [ ! -f "$BIN_PATH" ]; then
  echo "ERROR: Missing release binary at $BIN_PATH" >&2
  exit 1
fi
file "$BIN_PATH" || true

HAS_ORT=0
if [ "$ARCH" = "arm64" ]; then
  echo "[2/5] Ensuring libonnxruntime.dylib (Apple Silicon arm64, ORT ${ORT_VERSION})..."
  if [ ! -f "$ORT_DYLIB" ]; then
    ORT_TGZ="onnxruntime-osx-arm64-${ORT_VERSION}.tgz"
    ORT_URL="https://github.com/microsoft/onnxruntime/releases/download/v${ORT_VERSION}/${ORT_TGZ}"
    TMP_TGZ="$(mktemp -t ort.XXXXXX.tgz)"
    if curl -fsSL -o "$TMP_TGZ" "$ORT_URL"; then
      TMP_EXT="$(mktemp -d)"
      tar -xzf "$TMP_TGZ" -C "$TMP_EXT"
      FOUND_DYLIB="$(find "$TMP_EXT" -name "libonnxruntime*.dylib" -type f | head -n 1 || true)"
      if [ -n "$FOUND_DYLIB" ]; then
        cp -L "$FOUND_DYLIB" "$ORT_DYLIB"
      fi
      rm -rf "$TMP_EXT"
    fi
    rm -f "$TMP_TGZ"
  fi
  if [ ! -f "$ORT_DYLIB" ] && [ "$(uname -m)" = "arm64" ] && command -v brew >/dev/null 2>&1; then
    brew install onnxruntime || true
    BREW_PREFIX="$(brew --prefix onnxruntime 2>/dev/null || true)"
    if [ -n "$BREW_PREFIX" ] && [ -f "$BREW_PREFIX/lib/libonnxruntime.dylib" ]; then
      cp -L "$BREW_PREFIX/lib/libonnxruntime.dylib" "$ORT_DYLIB"
    fi
  fi
  if [ ! -f "$ORT_DYLIB" ]; then
    echo "ERROR: libonnxruntime.dylib not found for arm64." >&2
    exit 1
  fi
  HAS_ORT=1
else
  echo "[2/5] Ensuring libonnxruntime.dylib (Intel x86_64, macOS 12+ build of ORT 1.23.2)..."
  if [ ! -f "$ORT_DYLIB" ]; then
    ORT_X64_URL="${ORT_X64_URL:-https://github.com/Sridhar1997114/ava/releases/download/ort-deps/ort-1.23.2-osx-x86_64-macos12.tar.gz}"
    TMP_TGZ="$(mktemp -t ort_x64.XXXXXX.tgz)"
    if curl -fsSL -o "$TMP_TGZ" "$ORT_X64_URL"; then
      TMP_EXT="$(mktemp -d)"
      tar -xzf "$TMP_TGZ" -C "$TMP_EXT"
      FOUND_DYLIB="$(find "$TMP_EXT" -name "libonnxruntime*.dylib" -type f | head -n 1 || true)"
      if [ -n "$FOUND_DYLIB" ]; then
        cp -L "$FOUND_DYLIB" "$ORT_DYLIB"
      fi
      rm -rf "$TMP_EXT"
    fi
    rm -f "$TMP_TGZ"
  fi
  if [ ! -f "$ORT_DYLIB" ]; then
    echo "  ORT_X64_URL unavailable; trying official Microsoft ORT 1.23.2 (osx-x86_64)..."
    TMP_TGZ="$(mktemp -t ort_ms_x64.XXXXXX.tgz)"
    if curl -fsSL -o "$TMP_TGZ" "https://github.com/microsoft/onnxruntime/releases/download/v1.23.2/onnxruntime-osx-x86_64-1.23.2.tgz"; then
      TMP_EXT="$(mktemp -d)"
      tar -xzf "$TMP_TGZ" -C "$TMP_EXT"
      FOUND_DYLIB="$(find "$TMP_EXT" -name "libonnxruntime*.dylib" -type f | head -n 1 || true)"
      if [ -n "$FOUND_DYLIB" ]; then
        cp -L "$FOUND_DYLIB" "$ORT_DYLIB"
      fi
      rm -rf "$TMP_EXT"
    fi
    rm -f "$TMP_TGZ"
  fi
  if [ ! -f "$ORT_DYLIB" ]; then
    echo "  Trying ava-v2.0 release DMG fallback..."
    AVA_PREV_DMG_URL="${AVA_PREV_DMG_URL:-https://github.com/Sridhar1997114/ava/releases/download/ava-v2.0/AVA-v2.0-macOS-Intel-Lite.dmg}"
    TMP_DMG="$(mktemp -t ava_ort_x64.XXXXXX.dmg)"
    if curl -fsSL -o "$TMP_DMG" "$AVA_PREV_DMG_URL"; then
      TMP_MNT="$(mktemp -d)"
      if hdiutil attach "$TMP_DMG" -nobrowse -readonly -mountpoint "$TMP_MNT" >/dev/null 2>&1; then
        if [ -f "$TMP_MNT/AVA.app/Contents/Frameworks/libonnxruntime.dylib" ]; then
          cp -L "$TMP_MNT/AVA.app/Contents/Frameworks/libonnxruntime.dylib" "$ORT_DYLIB"
        fi
        hdiutil detach "$TMP_MNT" >/dev/null 2>&1 || true
      fi
      rm -rf "$TMP_MNT"
    fi
    rm -f "$TMP_DMG"
  fi
  if [ ! -f "$ORT_DYLIB" ]; then
    echo "ERROR: libonnxruntime.dylib not found for Intel x86_64 (build ort-deps release first)." >&2
    exit 1
  fi
  file "$ORT_DYLIB" || true
  lipo -archs "$ORT_DYLIB" | grep -q x86_64
  HAS_ORT=1
fi

echo "[3/5] Generating ava.icns..."
ICONSET_DIR="$(mktemp -d)/ava.iconset"
mkdir -p "$ICONSET_DIR"
LOGO_DIR="$ROOT_DIR/AVA Logo/final"
cp "$LOGO_DIR/ava_32.png" "$ICONSET_DIR/icon_16x16@2x.png"
cp "$LOGO_DIR/ava_32.png" "$ICONSET_DIR/icon_32x32.png"
cp "$LOGO_DIR/ava_64.png" "$ICONSET_DIR/icon_32x32@2x.png"
cp "$LOGO_DIR/ava_128.png" "$ICONSET_DIR/icon_128x128.png"
cp "$LOGO_DIR/ava_256.png" "$ICONSET_DIR/icon_128x128@2x.png"
cp "$LOGO_DIR/ava_256.png" "$ICONSET_DIR/icon_256x256.png"
cp "$LOGO_DIR/ava_512.png" "$ICONSET_DIR/icon_256x256@2x.png"
cp "$LOGO_DIR/ava_512.png" "$ICONSET_DIR/icon_512x512.png"
cp "$LOGO_DIR/ava_1024.png" "$ICONSET_DIR/icon_512x512@2x.png"
sips -z 16 16 "$LOGO_DIR/ava_32.png" --out "$ICONSET_DIR/icon_16x16.png" >/dev/null
ICNS_PATH="$V3_DIR/assets/macos/ava.icns"
iconutil -c icns "$ICONSET_DIR" -o "$ICNS_PATH"
rm -rf "$(dirname "$ICONSET_DIR")"

build_bundle() {
  local MODE="$1" # lite | offline
  local WORK_DIR
  WORK_DIR="$(mktemp -d)"
  local APP_DIR="$WORK_DIR/AVA.app"
  mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources" "$APP_DIR/Contents/Frameworks"

  cp "$V3_DIR/assets/macos/Info.plist" "$APP_DIR/Contents/Info.plist"
  cp "$ICNS_PATH" "$APP_DIR/Contents/Resources/ava.icns"
  cp "$V3_DIR/assets/THIRD_PARTY_LICENSES.txt" "$APP_DIR/Contents/Resources/THIRD_PARTY_LICENSES.txt"
  cp "$BIN_PATH" "$APP_DIR/Contents/MacOS/ava"
  chmod +x "$APP_DIR/Contents/MacOS/ava"

  if [ "$HAS_ORT" = "1" ]; then
    cp -L "$ORT_DYLIB" "$APP_DIR/Contents/Frameworks/libonnxruntime.dylib"
  fi

  if [ "$MODE" = "offline" ]; then
    mkdir -p "$APP_DIR/Contents/Resources/models/parakeet-tdt-0.6b-v3-int8"
    for f in config.json vocab.txt decoder_joint-model.int8.onnx encoder-model.int8.onnx; do
      if [ ! -s "$PAR_DIR/$f" ]; then
        echo "ERROR: Missing Parakeet file $PAR_DIR/$f for offline DMG" >&2
        exit 1
      fi
      cp "$PAR_DIR/$f" "$APP_DIR/Contents/Resources/models/parakeet-tdt-0.6b-v3-int8/$f"
    done
  fi

  if [ -n "${APPLE_CODESIGN_IDENTITY:-}" ]; then
    codesign --force --deep --options runtime --sign "$APPLE_CODESIGN_IDENTITY" "$APP_DIR"
  else
    codesign --force --deep --sign - "$APP_DIR" || true
  fi

  local STAGE_DIR="$WORK_DIR/dmg_stage"
  mkdir -p "$STAGE_DIR"
  cp -R "$APP_DIR" "$STAGE_DIR/"
  ln -s /Applications "$STAGE_DIR/Applications"

  local DMG_NAME
  if [ "$ARCH" = "arm64" ]; then
    if [ "$MODE" = "offline" ]; then
      DMG_NAME="AVA-v2.0-macOS-Offline.dmg"
    else
      DMG_NAME="AVA-v2.0-macOS-Lite.dmg"
    fi
  else
    if [ "$MODE" = "offline" ]; then
      DMG_NAME="AVA-v2.0-macOS-Intel-Offline.dmg"
    else
      DMG_NAME="AVA-v2.0-macOS-Intel-Lite.dmg"
    fi
  fi

  local OUT_DMG="$DIST_DIR/$DMG_NAME"
  rm -f "$OUT_DMG"
  hdiutil create -volname "AVA by AGNAA" -srcfolder "$STAGE_DIR" -ov -format UDZO "$OUT_DMG"
  rm -rf "$WORK_DIR"
  echo "Built: $OUT_DMG ($(du -h "$OUT_DMG" | cut -f1))"
}

echo "[4/5] Building Lite DMG (${ARCH})..."
build_bundle "lite"

if [ "${BUILD_OFFLINE_DMG:-1}" = "1" ]; then
  echo "[5/5] Ensuring voice engine files and building Offline DMG (${ARCH})..."
  mkdir -p "$PAR_DIR"
  BASE_URL="https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx/resolve/main"
  for f in config.json vocab.txt decoder_joint-model.int8.onnx encoder-model.int8.onnx; do
    if [ ! -s "$PAR_DIR/$f" ]; then
      echo "  Downloading $f..."
      curl -fSL -o "$PAR_DIR/$f" "$BASE_URL/$f"
    fi
  done
  build_bundle "offline"
else
  echo "[5/5] Skipping Offline DMG (BUILD_OFFLINE_DMG=0)."
fi
