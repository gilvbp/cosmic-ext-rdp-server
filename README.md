# RDP for COSMIC

[![Linux CI](https://github.com/gilvbp/cosmic-ext-rdp-server/actions/workflows/ci.yml/badge.svg)](https://github.com/gilvbp/cosmic-ext-rdp-server/actions/workflows/ci.yml) · [Guia em português para CachyOS e Arch Linux](docs/CachyOS-pt-BR.md)

This community server shares an **existing COSMIC Wayland session** with an RDP client. It uses the ScreenCast portal and PipeWire for video, and the RemoteDesktop portal with EIS for the keyboard and pointer. The installer leaves your compositor, portal and distribution's Settings package in place.

The optional companion adds **System & Accounts → Remote Desktop** to a separate build of [COSMIC Settings 1.12.0](https://github.com/pop-os/cosmic-settings/tree/6d26128d41af5af6167d4cddfd060907f76bf1ae). Use the switch to start or stop the service for the current user. **Configure RDP** opens a libcosmic editor for network, authentication, video, clipboard and audio preferences. Both applications have English and Brazilian Portuguese translations.

## Install for the current account

Start from a working COSMIC session with a user systemd manager. You need Git, stable Rust, Clang, CMake, pkg-config, PipeWire, GStreamer development libraries and plugins, and the COSMIC build dependencies. See the [package list and setup](docs/CachyOS-pt-BR.md) or the [CI installation steps](.github/workflows/ci.yml).

```bash
git clone https://github.com/gilvbp/cosmic-ext-rdp-server.git
cd cosmic-ext-rdp-server
./scripts/install-user.sh --with-settings
~/.local/bin/cosmic-settings-rdp remote-desktop
```

Run without sudo. Omit `--with-settings` for just the server, editor and user unit. The application launcher **RDP Server Settings** opens the appropriate interface. The standalone editor is available at `~/.local/bin/cosmic-ext-rdp-settings`.

The install script builds the RDP binaries in release mode. For the companion, [the build script](scripts/build-settings.sh) fetches a [pinned revision](integration/cosmic-settings/revision), applies [the page integration](integration/cosmic-settings/), embeds translations, and builds a separate instance using the Cargo dev profile. The companion does not forward its command to the distribution's running Settings window.

## First connection

1. In **Security**, enable NLA and set a dedicated RDP username and password. The server authenticates against these settings. It does not sign you into a Linux account.
2. Keep **General** set to `127.0.0.1:3389`. Under **Features**, review clipboard and audio sharing. Choose **Apply** before starting the service.
3. Enable sharing. Select the screen and approve control if prompted. The session must already be running. The portal may remember a previous screen selection.
4. If SSH is already available on the COSMIC host, run the following command on the client, replacing the example login and host.

```bash
ssh -N -L 127.0.0.1:13389:127.0.0.1:3389 user@cosmic-host
```

Connect Remmina, FreeRDP or another RDP client to `127.0.0.1:13389` with the RDP credentials. Keep the tunnel open during use. To stop sharing, turn the switch off or use `systemctl --user stop cosmic-ext-rdp-server.service`.

### Access and configuration

- The installer never starts or enables sharing or modifies firewall rules. A fresh configuration binds to loopback only. **Local connections can use empty credentials until you enable NLA.** Addresses outside loopback require NLA with a username and password. Keep RDP off the public internet.
- The editor saves [TOML settings](data/config.example.toml) in `$XDG_CONFIG_HOME/cosmic-ext-rdp-server/config.toml`, usually `~/.config/cosmic-ext-rdp-server/config.toml`. This private file uses mode 0600 and contains the RDP password in plain text. Never reuse a system password or post the file in an issue.
- A new self-signed TLS certificate is generated on each start or reload unless you supply a certificate and key. Use a trusted certificate for a stable identity. Applying settings while connected may disconnect clients.
- Cancelling screen capture stops live sharing. If only the input portal fails, the server offers view-only mode with clipboard sharing disabled. Explicit `--static-display` uses a synthetic image without live capture, clipboard or audio.
- The experimental broker, Nix modules and historical screenshots are inherited from earlier versions and are outside this installer. This setup does not provide remote login at the greeter or guarantee unattended access.

## Video and diagnostics

The server uses H.264 when the client negotiates EGFX/AVC420. Bitmap updates are available for other clients. This fork honors the selected FPS, bitrate, encoder and x264 preset. NVIDIA's `nvh264enc` receives NV12. The software path uses I420 and `x264enc`.

```bash
./scripts/check-cosmic.sh nvenc
~/.local/bin/cosmic-ext-rdp-server --check-encoder software
journalctl --user -u cosmic-ext-rdp-server.service -b
```

The first command checks Wayland, PipeWire, the user unit, both portal interfaces and a synthetic 1080p encode. Use `software` instead of `nvenc` on machines without NVIDIA. Each encoder check requests the specified backend and exits without starting a listener. A successful encoder check does not establish that the client negotiated H.264. Check the service log for the selected encoder during a live connection.

## Development

```bash
cargo build --locked --workspace
cargo test --locked --workspace
target/debug/cosmic-ext-rdp-server --check-encoder software
./scripts/test-session.sh
./scripts/build-settings.sh --check
```

The session test runs under a private D-Bus session on loopback. Set `TEST_FREERDP=1` with an AVC420-capable FreeRDP 3, Xvfb, xauth and Pillow to check the decoded colors. CI runs this test in a [Debian container](.github/rdp-test.Dockerfile) with external networking disabled. The companion build verifies the CLI command and embedded translation. A real COSMIC session is needed to test screen selection and remote input. An NVIDIA GPU with a working driver is needed to validate NVENC.

## Credits and license

Original work by Olaf K. Freund. This fork builds on [Jigang Kim's fork](https://github.com/jigangkim/cosmic-ext-rdp-server), including its [stock COSMIC input support](https://github.com/jigangkim/cosmic-ext-rdp-server/commit/c766ca29a3ecc7892f7afeb787f56dfa941c987d) and IronRDP compatibility patch. See the [original COSMIC discussion](https://github.com/pop-os/cosmic-comp/issues/584#issuecomment-3881016290) and [earlier project documentation](https://github.com/jigangkim/cosmic-ext-rdp-server/blob/c766ca29a3ecc7892f7afeb787f56dfa941c987d/README.md).

[GPL-3.0-only](LICENSE)
