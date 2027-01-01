#!/usr/bin/env bash
# Run on a private session bus with synthetic pixels. Never use a real desktop.
set -euo pipefail
if [[ ${1:-} != --inside-test-bus ]]; then
    exec dbus-run-session -- bash "$0" --inside-test-bus "${1:-target/debug/cosmic-ext-rdp-server}"
fi

server=$2
work=$(mktemp -d)
export XDG_CONFIG_HOME=$work
unset WAYLAND_DISPLAY DISPLAY LIBEI_SOCKET
test_password=$(cat /proc/sys/kernel/random/uuid)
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
[auth]
enable = true
username = "rdp-test"
password = "$test_password"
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

# There is no portal on our private bus. A live session must fail closed.
write_config 23389
sed -i 's/static_display = true/static_display = false/' "$work/rdp.toml"
if timeout 10s "$server" --config "$work/rdp.toml" >"$work/capture.log" 2>&1; then
    echo "Unexpected success without a ScreenCast portal" >&2
    exit 1
fi
grep -F 'Screen capture failed or was cancelled' "$work/capture.log" || {
    cat "$work/capture.log" >&2
    exit 1
}
write_config 23389
"$server" --config "$work/rdp.toml" &
pid=$!
ready 23389
write_config 23390
call "$bus.Reload" | grep -q true
ready 23390
if [[ ${TEST_FREERDP:-0} == 1 ]]; then
    # Use a disposable client profile and a fresh virtual display only.
    HOME="$work" xvfb-run -a -s '-screen 0 1920x1080x24' \
        /usr/bin/python3 - "$test_password" <<'PY'
import os
import subprocess
import sys
import time
from PIL import ImageGrab

client = subprocess.Popen([
    "xfreerdp3", "/v:127.0.0.1:23390", "/u:rdp-test", "/p:" + sys.argv[1],
    "/cert:tofu", "/sec:nla", "/gfx:AVC420", "/size:1920x1080", "/f",
], stdin=subprocess.DEVNULL)
try:
    expected = [(255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 255)]
    for _ in range(60):
        if client.poll() is not None:
            raise SystemExit(f"FreeRDP exited early with status {client.returncode}")
        time.sleep(0.25)
        screen = ImageGrab.grab(xdisplay=os.environ["DISPLAY"]).convert("RGB")
        colors = [screen.getpixel((x, y)) for y in (270, 810) for x in (480, 1440)]
        if all(abs(a-b) < 45 for pair in zip(colors, expected) for a, b in zip(*pair)):
            print("FreeRDP decoded all four H.264 color quadrants", colors)
            break
    else:
        raise SystemExit(f"FreeRDP did not render the color bars, got {colors}")
finally:
    client.terminate()
    try:
        client.wait(timeout=3)
    except subprocess.TimeoutExpired:
        client.kill()
        client.wait()
PY
fi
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
