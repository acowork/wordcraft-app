#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
PLATFORM="${PLATFORM:-}"
WITH_WEB_UI="${WITH_WEB_UI:-0}"
WEB_ARCHIVE="${WEB_ARCHIVE:-}"
OUT_DIR="${OUT_DIR:-}"

if [[ -z "$PLATFORM" ]]; then
  case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) PLATFORM=linux-x86_64 ;;
    Linux-aarch64) PLATFORM=linux-aarch64 ;;
    Darwin-arm64|Darwin-aarch64) PLATFORM=macos-aarch64 ;;
    Darwin-x86_64) PLATFORM=macos-x86_64 ;;
    *) echo "set PLATFORM=..."; exit 1 ;;
  esac
fi

if [[ -z "$OUT_DIR" ]]; then
  OUT_DIR="$ROOT/dist/acowork/wordcraft-$PLATFORM"
fi

echo "Building wordcraft-acowork (release)..."
(
  cd "$ROOT"
  cargo build -p wordcraft-acowork --release
)
TARGET_DIR="$(cd "$ROOT" && cargo metadata --format-version 1 --no-deps | python -c "import json,sys; print(json.load(sys.stdin)['target_directory'])")"
BIN_SRC="$TARGET_DIR/release/wordcraft-acowork"
[[ -f "$BIN_SRC" ]] || { echo "missing $BIN_SRC (target_directory=$TARGET_DIR)"; exit 1; }

rm -rf "$OUT_DIR"
mkdir -p "$OUT_DIR/bin" "$OUT_DIR/ui" "$OUT_DIR/assets"
cp "$BIN_SRC" "$OUT_DIR/bin/wordcraft-acowork"
chmod +x "$OUT_DIR/bin/wordcraft-acowork"

ENTRY="bin/wordcraft-acowork"
sed -e "s|platforms = \[[^]]*\]|platforms = [\"$PLATFORM\"]|" \
    -e "s|entry = \"[^\"]*\"|entry = \"$ENTRY\"|" \
    "$ROOT/packaging/acowork/app.toml" > "$OUT_DIR/app.toml"

if [[ -n "$WEB_ARCHIVE" && "$WITH_WEB_UI" == "1" ]]; then
  echo "pass either WITH_WEB_UI=1 or WEB_ARCHIVE, not both" >&2
  exit 1
fi
if [[ -n "$WEB_ARCHIVE" ]]; then
  [[ -f "$WEB_ARCHIVE" ]] || { echo "missing web archive: $WEB_ARCHIVE" >&2; exit 1; }
  echo "Unpacking prebuilt web UI from $WEB_ARCHIVE"
  tmp="$(mktemp -d)"
  unzip -q "$WEB_ARCHIVE" -d "$tmp"
  index="$(find "$tmp" -name index.html -print -quit)"
  [[ -n "$index" ]] || { echo "web archive has no index.html" >&2; exit 1; }
  cp -R "$(dirname "$index")/." "$OUT_DIR/ui/"
  rm -rf "$tmp"
elif [[ "$WITH_WEB_UI" == "1" ]]; then
  echo "Building wordcraft-web via trunk..."
  # The web build embeds its translations and its Chinese interface face from local checkouts; a
  # package built without them has no catalogs at all, and its only CJK face is the Japanese one,
  # which lacks a quarter of the simplified hanzi the interface renders.
  # Plain checks rather than `${VAR:?message}`: the apostrophe in a message word is
  # never closed, and bash then fails to parse the whole script whichever branch runs.
  if [[ -z "${CRAFT_I18N_DIR:-}" ]]; then
    echo "WITH_WEB_UI needs CRAFT_I18N_DIR (a craft-i18n checkout): a package without the catalogs cannot change language" >&2
    exit 1
  fi
  if [[ -z "${CRAFT_FONTS_DIR:-}" ]]; then
    echo "WITH_WEB_UI needs CRAFT_FONTS_DIR (a craft-fonts checkout): the CJK face of the web build comes from it" >&2
    exit 1
  fi
  pinned="$(cat "$ROOT/craft-i18n.rev" 2>/dev/null | tr -d '[:space:]')"
  actual="$(git -C "$CRAFT_I18N_DIR" rev-parse HEAD 2>/dev/null || true)"
  if [[ -n "$actual" && -n "$pinned" && "$actual" != "$pinned" ]]; then
    echo "warning: craft-i18n at ${actual:0:8}, this app pins ${pinned:0:8}; checkout the pinned rev for a reproducible package" >&2
  fi
  export CRAFT_I18N_DIR CRAFT_FONTS_DIR
  # The CJK interface faces, cut to the characters the catalogs actually render: ~0.8 MB instead
  # of the 13 MB Chinese face the web build drops, and the Korean face it never had.
  # See packaging/acowork/subset-ui-font.py.
  font_out="$ROOT/dist/fonts"
  python3 "$(dirname "$0")/subset-ui-font.py" --fonts-dir "$CRAFT_FONTS_DIR" --i18n-dir "$CRAFT_I18N_DIR" --out-dir "$font_out"
  WORDCRAFT_UI_HANS_SUBSET="$font_out/wordcraft-ui-hans.ttf"
  WORDCRAFT_UI_KORE_SUBSET="$font_out/wordcraft-ui-kore.ttf"
  export WORDCRAFT_UI_HANS_SUBSET WORDCRAFT_UI_KORE_SUBSET
  (cd "$ROOT/apps/wordcraft-web" && trunk build --release)
  cp -R "$ROOT/dist/web/." "$OUT_DIR/ui/"
else
  cp -R "$ROOT/packaging/acowork/ui/." "$OUT_DIR/ui/"
fi

if [[ -f "$ROOT/assets/app-icon/hicolor/512x512/apps/ai.storyteller.wordcraft.png" ]]; then
  cp "$ROOT/assets/app-icon/hicolor/512x512/apps/ai.storyteller.wordcraft.png" "$OUT_DIR/assets/icon.png"
elif [[ -f "$ROOT/assets/icon/icon_512.png" ]]; then
  cp "$ROOT/assets/icon/icon_512.png" "$OUT_DIR/assets/icon.png"
elif [[ -f "$ROOT/assets/app-icon/wordcraft-512.png" ]]; then
  cp "$ROOT/assets/app-icon/wordcraft-512.png" "$OUT_DIR/assets/icon.png"
elif [[ -f "$ROOT/assets/app-icon/wordcraft-macos-512.png" ]]; then
  cp "$ROOT/assets/app-icon/wordcraft-macos-512.png" "$OUT_DIR/assets/icon.png"
fi

cp "$ROOT/LICENSE-MIT" "$OUT_DIR/LICENSE-MIT"
cp "$ROOT/LICENSE-APACHE" "$OUT_DIR/LICENSE-APACHE"
cp "$ROOT/packaging/acowork/NOTICE" "$OUT_DIR/NOTICE"
if [[ -f "$ROOT/assets/app-icon/LICENSE.txt" ]]; then
  cp "$ROOT/assets/app-icon/LICENSE.txt" "$OUT_DIR/assets/ICON-LICENSE.txt"
fi

echo "Staged unsigned app tree at $OUT_DIR"
echo "Next: acowork-pack-app --app-dir \"$OUT_DIR\" --output \"$OUT_DIR.app\""
