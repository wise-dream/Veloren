# A "player's Linux desktop" without Rust or build tools: X server, Mesa (lavapipe = software
# Vulkan, llvmpipe = software OpenGL), ALSA, udev, and tools to drive and screenshot the UI.
# openbox: a small window manager, so windowed mode has a real frame and borderless fullscreen
# really covers the screen (ui-shots.sh). Fonts are only for the window title bar.
FROM ubuntu:22.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
      xvfb xauth mesa-vulkan-drivers libvulkan1 libgl1-mesa-dri libegl1 libgles2 \
      libasound2 libudev1 libxkbcommon-x11-0 libx11-xcb1 libxcursor1 libxrandr2 libxi6 \
      unzip xdotool imagemagick x11-utils ca-certificates curl vulkan-tools \
      openbox fonts-dejavu-core \
    && rm -rf /var/lib/apt/lists/*
RUN useradd -m player
USER player
WORKDIR /home/player
