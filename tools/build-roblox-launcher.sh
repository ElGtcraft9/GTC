#!/bin/bash
# Build an isolated copy; the reference tree and its existing target stay intact.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
SOURCE=${GTC_ROBLOX_LAUNCHER_SRC:-/run/media/gt/ADATA/Roblox-rust-Launcher-main (1)/Roblox-rust-Launcher-main}
WORK="$ROOT/build/roblox-launcher"
mkdir -p "$WORK"
rm -f "$WORK/target/release/.gtc-launcher-ready"
rsync -a --exclude target --exclude .git "$SOURCE/" "$WORK/"
install -m 0644 "$ROOT/roblox-launcher/linux.rs" "$WORK/src/linux.rs"
# The upstream executable is not this Cordial fork. Never replace the fork with
# a Sober release, even if an old user configuration enables auto-update.
python3 - "$WORK/src/app/modos.rs" <<'PY'
from pathlib import Path
import sys
p = Path(sys.argv[1])
text = p.read_text()
needle = '    pub(super) fn buscar_actualizacion(&mut self) {\n'
if text.count(needle) != 1:
    raise SystemExit("RustLauncher updater changed; review the GTC integration")
text = text.replace(needle, needle + '        if std::env::var_os("GTC_ROBLOX_INTEGRATION").is_some() { return; }\n')
p.write_text(text)
PY
cd "$WORK"
# Use the crate's bundled AWS-LC rather than the host's differently located
# system libcrypto, which otherwise resolves to OpenSSL at link time.
export AWS_LC_SYS_USE_SYSTEM=0
cargo build --locked --release
touch "$WORK/target/release/.gtc-launcher-ready"
