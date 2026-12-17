#!/bin/sh
# Linux and macOS. Keep the server in the foreground so Ctrl+C reaches it.
set -eu
cd "$(dirname "$0")"
port=${1:-3001}
case "$port" in
    *[!0-9]*|0*) echo "Usage: $0 [port 1-65535]" >&2; exit 2 ;;
esac
if ! [ "$port" -le 65535 ]; then
    echo "Port must be between 1 and 65535" >&2
    exit 2
fi
export HUB_PROJECT_ROOT="${HUB_PROJECT_ROOT:-$PWD}"
export HUB_SKILLS_ROOT="${HUB_SKILLS_ROOT:-$PWD/skills}"
cargo build --locked --bins
exec "${CARGO_TARGET_DIR:-target}/debug/hub" service "$port"
