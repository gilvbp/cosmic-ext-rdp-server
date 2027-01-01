app-title = COSMIC RDP Server Settings

# Navigation
nav-general = General
nav-security = Security
nav-display = Display
nav-features = Features

# General page
general-server-toggle = Enable RDP Server
general-bind-address = Bind Address
general-port = Port
general-static-display = Static Display (test mode)
general-status = Server Status
general-status-running = Running
general-status-stopped = Stopped
general-listening = Listening on
general-apply = Apply
general-reset = Reset

# Security page
security-tls = TLS Certificate
security-cert-path = Certificate Path (PEM)
security-key-path = Private Key Path (PEM)
security-self-signed = Leave blank to generate a self-signed certificate
security-nla = NLA Authentication
security-nla-enable = Require Network Level Authentication
security-username = Username
security-password = Password
security-domain = Domain (optional)

# Display page
display-fps = Frames Per Second
display-buffer = Buffer Capacity
display-multi-monitor = Multi-Monitor Capture
display-encoder = Encoder Backend
display-encoder-auto = Auto
display-encoder-vaapi = VAAPI
display-encoder-nvenc = NVENC
display-encoder-software = Software
display-preset = x264 preset
display-bitrate = Bitrate (Mbps)

# Features page
features-clipboard = Clipboard Sharing
features-clipboard-enable = Share clipboard with remote client
features-audio = Audio Forwarding
features-audio-enable = Forward desktop audio to remote client
features-sample-rate = Sample Rate
features-channels = Channels
features-channels-mono = Mono
features-channels-stereo = Stereo

general-start-hint = Apply changes before starting. The switch uses the saved settings for this session.
display-swap-colors = Swap red and blue channels
security-storage = Use a separate RDP password. It is stored in plain text in your private configuration file.
invalid-address = Enter a valid IPv4 or IPv6 address.
invalid-port = Enter a port from 1 to 65535.
invalid-fps = Enter a frame rate from 1 to 240.
invalid-buffer = Enter a buffer capacity from 1 to 64.
invalid-bitrate = Enter a bitrate from 0.1 to 100 Mbps.
require-nla = Enable NLA in Security before sharing beyond localhost.
require-credentials = Enter an RDP username and password in Security.
service-error = Check the RDP service with journalctl --user -u cosmic-ext-rdp-server.
reload-error = Configuration saved. The server could not reload it. Restart the service.
