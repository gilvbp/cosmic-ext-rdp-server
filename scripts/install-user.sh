#!/usr/bin/env bash
# Install in the current account only. Starting the service is a separate choice.
set -euo pipefail
root=$(cd -- "$(dirname -- "$0")/.." && pwd)
cd "$root"
case "${1:-}" in
    --with-settings) integration=true ;;
    '') integration=false ;;
    *) echo "Usage: $0 [--with-settings]" >&2; exit 2 ;;
esac
if (( EUID == 0 )); then echo 'Run as your desktop user, without sudo.' >&2; exit 1; fi
export CARGO_TARGET_DIR="$root/target"
export CARGO_PROFILE_DEV_DEBUG="${CARGO_PROFILE_DEV_DEBUG:-0}"
export CARGO_PROFILE_DEV_OPT_LEVEL="${CARGO_PROFILE_DEV_OPT_LEVEL:-0}"
export CARGO_INCREMENTAL="${CARGO_INCREMENTAL:-0}"
cargo build --release --locked -p cosmic-ext-rdp-server -p cosmic-ext-rdp-settings
if "$integration"; then scripts/build-settings.sh; fi
bin="$HOME/.local/bin"
units="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
mkdir -p "$bin" "$apps" "$units"
install -m755 target/release/cosmic-ext-rdp-{server,settings} "$bin/"
install -m644 data/cosmic-ext-rdp-server.service "$units/"
# A graphical launcher may not inherit ~/.local/bin in PATH.
launcher() {
    local dest=$1 exec_path=$2 args=$3
    local exe="${exec_path//%/%%}"
    exe="${exe//\\/\\\\\\\\}"
    exe="${exe//\"/\\\\\"}"
    exe="${exe//\$/\\\\\$}"
    exe="${exe//\`/\\\\\`}"
    while IFS= read -r line; do
        if [[ "$line" == Exec=* ]]; then
            printf 'Exec="%s"%s\n' "$exe" "$args"
        else
            printf '%s\n' "$line"
        fi
    done <data/io.github.olafkfreund.CosmicExtRdpSettings.desktop >"$dest"
}
app="$apps/io.github.olafkfreund.CosmicExtRdpSettings.desktop"
if "$integration"; then
    install -m755 target/settings/debug/cosmic-settings "$bin/cosmic-settings-rdp"
    launcher "$app" "$bin/cosmic-settings-rdp" ' remote-desktop'
else
    launcher "$app" "$bin/cosmic-ext-rdp-settings" ''
fi
systemctl --user daemon-reload
echo "RDP installed for the current account. Open RDP Server Settings from the app library."
echo "No service was started or enabled. Existing config and firewall rules were left alone."
