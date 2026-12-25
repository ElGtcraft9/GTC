#!/bin/bash
# Prepare Cordial's own executables and plugins for the GTC rootfs. System
# libraries are selected separately by mkrootfs.py from signed Arch packages.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
SOURCE=${GTC_CORDIAL_SRC:-/run/media/gt/ADATA/cordial-main}
DEST=${GTC_CORDIAL_ROOT:-$ROOT/build/cordial-root}

for name in cordial-shell cordial-run cordial-rosemary cordial-session; do
    if [ ! -x "$SOURCE/target/release/$name" ]; then
        echo "Falta $SOURCE/target/release/$name; compila Cordial primero" >&2
        exit 1
    fi
done
mkdir -p "$DEST/usr/bin" "$DEST/usr/share/cordial/plugins" "$DEST/usr/share/licenses/cordial"
for name in cordial-shell cordial-run cordial-rosemary cordial-session; do
    install -m 0755 "$SOURCE/target/release/$name" "$DEST/usr/bin/$name"
    # Strip only debugging information in the appliance copy; keep the source
    # build intact for diagnostics and keep symbols needed by dynamic linking.
    strip --strip-debug "$DEST/usr/bin/$name"
done
ln -sf cordial-shell "$DEST/usr/bin/cordial"
for manifest in "$SOURCE"/plugins/*/plugin.json; do
    [ -f "$manifest" ] || continue
    plugin=$(basename "$(dirname "$manifest")")
    install -d "$DEST/usr/share/cordial/plugins/$plugin"
    install -m 0644 "$manifest" "$(dirname "$manifest")/main.ts" "$DEST/usr/share/cordial/plugins/$plugin/"
done
install -m 0644 "$SOURCE/LICENSE" "$SOURCE/NOTICE" "$SOURCE/THIRD-PARTY-NOTICES.md" "$DEST/usr/share/licenses/cordial/"
echo "Cordial preparado en $DEST; las bibliotecas se añaden al construir el rootfs."
