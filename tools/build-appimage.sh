#!/usr/bin/env bash
set -euo pipefail

# Build the Linux AppImage for pedal-gui.
#
# Usage: tools/build-appimage.sh [path-to-pedal-gui] [output.AppImage]
#
# The AppImage relies on the target system's X11/Wayland and OpenGL
# libraries; those are present on every desktop distribution. This keeps the
# AppImage small while still being a single-file download.

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BINARY="${1:-$ROOT/app/target/release/pedal-gui}"
OUTPUT="${2:-$ROOT/build/appimage/pedal-gui-x86_64.AppImage}"
PACKAGING="$ROOT/app/pedal-gui/packaging"
APPIMAGETOOL_URL="${APPIMAGETOOL_URL:-https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage}"

if [ ! -x "$BINARY" ]; then
    echo "error: pedal-gui binary not found or not executable: $BINARY" >&2
    exit 1
fi

for file in pedal-gui.desktop pedal-gui.png; do
    if [ ! -f "$PACKAGING/$file" ]; then
        echo "error: missing packaging file: $PACKAGING/$file" >&2
        exit 1
    fi
done

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
APPDIR="$WORK/AppDir"

mkdir -p \
    "$APPDIR/usr/bin" \
    "$APPDIR/usr/share/applications" \
    "$APPDIR/usr/share/icons/hicolor/256x256/apps"

cp "$BINARY" "$APPDIR/usr/bin/pedal-gui"
if command -v strip >/dev/null 2>&1; then
    strip --strip-all "$APPDIR/usr/bin/pedal-gui" || true
fi
chmod 0755 "$APPDIR/usr/bin/pedal-gui"

cp "$PACKAGING/pedal-gui.desktop" "$APPDIR/pedal-gui.desktop"
cp "$PACKAGING/pedal-gui.desktop" "$APPDIR/usr/share/applications/pedal-gui.desktop"
cp "$PACKAGING/pedal-gui.png" "$APPDIR/pedal-gui.png"
cp "$PACKAGING/pedal-gui.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/pedal-gui.png"

if [ -n "${PTT_GUI_VERSION:-}" ]; then
    sed -i "/^X-AppImage-Version=/d" "$APPDIR/pedal-gui.desktop" "$APPDIR/usr/share/applications/pedal-gui.desktop"
    printf 'X-AppImage-Version=%s\n' "${PTT_GUI_VERSION#v}" \
        >> "$APPDIR/pedal-gui.desktop"
    printf 'X-AppImage-Version=%s\n' "${PTT_GUI_VERSION#v}" \
        >> "$APPDIR/usr/share/applications/pedal-gui.desktop"
fi

cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/pedal-gui" "$@"
EOF
chmod 0755 "$APPDIR/AppRun"

TOOL="$WORK/appimagetool"
if [ -n "${APPIMAGETOOL:-}" ]; then
    TOOL="$APPIMAGETOOL"
fi
if [ ! -x "$TOOL" ]; then
    echo "Downloading appimagetool..."
    curl -fsSL "$APPIMAGETOOL_URL" -o "$TOOL"
    chmod 0755 "$TOOL"
fi

mkdir -p "$(dirname "$OUTPUT")"
rm -f "$OUTPUT"
echo "Building $OUTPUT..."
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 \
    "$TOOL" --no-appstream "$APPDIR" "$OUTPUT"

echo "Built: $OUTPUT ($(du -h "$OUTPUT" | cut -f1))"
