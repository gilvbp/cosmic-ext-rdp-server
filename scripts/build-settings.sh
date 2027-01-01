#!/usr/bin/env bash
# Build a companion binary in isolation. No changes to the distro checkout.
set -euo pipefail
root=$(cd -- "$(dirname -- "$0")/.." && pwd)
assets="$root/integration/cosmic-settings"
rev=$(cat "$assets/revision")
[[ "$rev" =~ ^[0-9a-f]{40}$ ]] || exit 2
case "${1:---build}" in
    --check) action=check ;;
    --build) action=build ;;
    *) echo "Usage: $0 [--check|--build]" >&2; exit 2 ;;
esac
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
git -C "$tmp" init --quiet
git -C "$tmp" fetch --quiet --depth=1 https://github.com/pop-os/cosmic-settings.git "$rev"
git -C "$tmp" checkout --quiet --detach "$rev"
git -C "$tmp" apply --check "$assets/system-page.patch"
git -C "$tmp" apply "$assets/system-page.patch"
install -m644 "$assets/remote_desktop.rs" "$tmp/cosmic-settings/src/pages/system/remote_desktop.rs"
# A separate instance keeps CLI requests from being forwarded to stock Settings.
export CARGO_TARGET_DIR="$root/target/settings"
export RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-stable}"
export CARGO_PROFILE_DEV_OPT_LEVEL="${CARGO_PROFILE_DEV_OPT_LEVEL:-0}"
export CARGO_PROFILE_DEV_DEBUG="${CARGO_PROFILE_DEV_DEBUG:-0}"
cd "$tmp"
# Embed Fluent files even in the dev profile. The source tree is temporary.
cargo "$action" --locked --package cosmic-settings --no-default-features \
    --features 'a11y,avif,linux,wgpu,systemd,openrc,rust-embed/debug-embed' --profile dev
if [[ "$action" == build ]]; then
    grep -aqF 'Compartilhar a sessão atual' "$CARGO_TARGET_DIR/debug/cosmic-settings"
    LC_ALL=pt_BR.UTF-8 "$CARGO_TARGET_DIR/debug/cosmic-settings" remote-desktop --help
fi
