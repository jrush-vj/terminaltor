#!/bin/sh
# Installs terminaltor into ~/.local/bin: a prebuilt binary if there is one for this machine, else a build from source.
set -eu

REPO=jrush-vj/terminaltor
DIR="${TERMINALTOR_BIN_DIR:-$HOME/.local/bin}"

[ "$(uname -s)" = Linux ] || { echo "terminaltor only runs on Linux" >&2; exit 1; }
ARCH="$(uname -m)"
FILE="terminaltor-$ARCH-linux"
URL="https://github.com/$REPO/releases/latest/download"

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$DIR"

if curl -fsSL "$URL/$FILE" -o "$TMP/$FILE" && curl -fsSL "$URL/$FILE.sha256" -o "$TMP/$FILE.sha256"; then
    (cd "$TMP" && sha256sum -c "$FILE.sha256" >/dev/null) || { echo "checksum mismatch, not installing" >&2; exit 1; }
    install -m 755 "$TMP/$FILE" "$DIR/terminaltor"
elif command -v cargo >/dev/null 2>&1; then
    echo "no prebuilt binary for $ARCH, building from source (this needs clang)"
    cargo install --locked --git "https://github.com/$REPO" --root "$TMP/root"
    install -m 755 "$TMP/root/bin/terminaltor" "$DIR/terminaltor"
else
    echo "no prebuilt binary for $ARCH: install Rust (https://rustup.rs) and run this again" >&2
    exit 1
fi

echo "installed: $DIR/terminaltor"
case ":$PATH:" in
    *":$DIR:"*) echo "run it with: terminaltor" ;;
    *) echo "run it with: $DIR/terminaltor   (or add $DIR to your PATH)" ;;
esac
id -nG | grep -qw video || echo "if no card is found, add yourself to the video group: sudo usermod -aG video \"\$USER\" (then log in again)"
