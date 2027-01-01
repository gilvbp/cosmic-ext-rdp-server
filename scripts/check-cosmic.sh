#!/usr/bin/env bash
# Check capabilities without opening an RDP listener or requesting a screen.
set -eu
case "${1:-nvenc}" in
    nvenc|vaapi|software) encoder=${1:-nvenc} ;;
    *) echo "Usage: $0 [nvenc|vaapi|software]" >&2; exit 2 ;;
esac
server="$HOME/.local/bin/cosmic-ext-rdp-server"
if [[ ! -x "$server" ]]; then
    echo 'Install the per-user server first with scripts/install-user.sh.' >&2
    exit 1
fi
status=0
check() {
    local label=$1
    shift
    if "$@" >/dev/null 2>&1; then
        printf 'OK     %s\n' "$label"
    else
        printf 'CHECK  %s\n' "$label" >&2
        status=1
    fi
}
check 'Wayland session' test -n "${WAYLAND_DISPLAY:-}"
check 'PipeWire' systemctl --user is-active --quiet pipewire.service
check 'RDP unit installed' systemctl --user cat cosmic-ext-rdp-server.service
for portal in ScreenCast RemoteDesktop; do
    check "$portal portal" busctl --user --timeout=5s get-property \
        org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop \
        "org.freedesktop.portal.$portal" version
done
"$server" --check-encoder "$encoder" || status=1
exit "$status"
