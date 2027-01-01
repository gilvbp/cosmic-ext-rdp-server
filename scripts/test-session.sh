#!/usr/bin/env bash
# Run on a private session bus with synthetic pixels. Never use a real desktop.
set -euo pipefail
if [[ ${1:-} != --inside-test-bus ]]; then
    exec dbus-run-session -- bash "$0" --inside-test-bus "${1:-target/debug/cosmic-ext-rdp-server}"
fi

server=$2
work=$(mktemp -d)
export XDG_CONFIG_HOME=$work
pid=
cleanup() {
    if [[ -n "$pid" ]]; then
        kill "$pid" 2>/dev/null || true
        wait "$pid" || true
    fi
    rm -rf -- "$work"
}
trap cleanup EXIT

bus=io.github.olafkfreund.CosmicExtRdpServer
call() {
    gdbus call --session --dest "$bus" --object-path /io/github/olafkfreund/CosmicExtRdpServer \
        --timeout 4 --method "$@"
}
write_config() {
    cat > "$work/rdp.toml" <<EOF
bind = "127.0.0.1:$1"
static_display = true
[encode]
encoder = "software"
[audio]
enable = false
[clipboard]
enable = false
EOF
}
ready() {
    local port=$1
    for _ in {1..100}; do
        kill -0 "$pid" || return 1
        if call org.freedesktop.DBus.Properties.Get "$bus" BoundAddress 2>/dev/null | grep -qF "127.0.0.1:$port" &&
           call org.freedesktop.DBus.Properties.Get "$bus" Running | grep -q true &&
           grep -qi ":$(printf '%04X' "$port") 00000000:0000 0A" /proc/net/tcp; then
            return 0
        fi
        sleep 0.1
    done
    echo "Timed out waiting for RDP on loopback port $port" >&2
    return 1
}

write_config 23389
"$server" --config "$work/rdp.toml" &
pid=$!
ready 23389
write_config 23390
call "$bus.Reload" | grep -q true
ready 23390
call "$bus.Stop" | grep -q true
for _ in {1..50}; do
    if ! kill -0 "$pid" 2>/dev/null; then
        wait "$pid"
        pid=
        echo 'RDP start, reload and stop passed.'
        exit 0
    fi
    sleep 0.1
done
echo 'RDP did not stop' >&2
exit 1
