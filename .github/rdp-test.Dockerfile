# Use a FreeRDP build with FFmpeg and run against a private display and bus.
FROM debian:trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends \
        dbus-daemon dbus-bin libglib2.0-bin libpipewire-0.3-0t64 \
        gstreamer1.0-plugins-base gstreamer1.0-plugins-bad gstreamer1.0-plugins-ugly \
        freerdp3-x11 xvfb xauth python3-pil fonts-dejavu-core \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --create-home tester
USER tester
WORKDIR /home/tester
ENV TEST_FREERDP=1
CMD ["timeout", "60s", "bash", "/test-session.sh", "/rdp-server"]
