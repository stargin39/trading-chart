#!/usr/bin/env sh
set -eu

ROOT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)"
BIN_DIR="${HOME}/.local/bin"
APP_DIR="${HOME}/.local/share/applications"
ICON_DIR="${HOME}/.local/share/icons/hicolor/scalable/apps"

if ! command -v cargo >/dev/null 2>&1; then
    echo "Rust/Cargo is required. Install Rust first." >&2
    exit 1
fi

cd "$ROOT_DIR"
cargo build --release -p rchart-app
install -Dm755 target/release/rustchart "$BIN_DIR/rustchart"
install -Dm644 crates/app/assets/rustchart-icon.svg "$ICON_DIR/rustchart.svg"
install -Dm644 packaging/linux/rustchart.desktop "$APP_DIR/rustchart.desktop"

case ":$PATH:" in
    *":$BIN_DIR:"*) ;;
    *) echo "Add $BIN_DIR to PATH to run rustchart from a terminal." ;;
esac

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
fi

echo "RustChart installed. Launch it from your application menu or run: $BIN_DIR/rustchart"
