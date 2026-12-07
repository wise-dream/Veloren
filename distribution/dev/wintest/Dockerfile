# Windows-like test bench for the .exe: Wine (WineHQ stable) with software Vulkan (lavapipe)
# exposed through winevulkan. No Visual C++ runtime installed on purpose.
FROM ubuntu:22.04
ENV DEBIAN_FRONTEND=noninteractive
RUN dpkg --add-architecture i386 && apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl gnupg xvfb xauth unzip imagemagick xdotool \
      mesa-vulkan-drivers libvulkan1 mesa-vulkan-drivers:i386 libvulkan1:i386 \
 && mkdir -pm755 /etc/apt/keyrings \
 && curl -fsSL https://dl.winehq.org/wine-builds/winehq.key | gpg --dearmor -o /etc/apt/keyrings/winehq.gpg \
 && echo "deb [signed-by=/etc/apt/keyrings/winehq.gpg] https://dl.winehq.org/wine-builds/ubuntu/ jammy main" > /etc/apt/sources.list.d/winehq.list \
 && apt-get update && apt-get install -y --install-recommends winehq-stable \
 && rm -rf /var/lib/apt/lists/*
RUN useradd -m player
USER player
WORKDIR /home/player
ENV WINEDEBUG=-all WINEARCH=win64 WINEDLLOVERRIDES="mscoree,mshtml="
RUN (Xvfb :9 >/dev/null 2>&1 &) ; DISPLAY=:9 timeout 300 wineboot --init; timeout 120 wineserver -w; true
